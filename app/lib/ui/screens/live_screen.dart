// SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
// SPDX-License-Identifier: AGPL-3.0-only

import '../utils/app_sheet.dart';
import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/live_layout.dart';
import '../../services/actor_repository.dart';
import '../../services/call_ice_config.dart';
import '../../services/call_media_policy.dart';
import '../../services/live_connect_watch.dart';
import '../../services/live_replay_service.dart';
import '../../services/relay_capabilities.dart';
import '../../services/screen_share_service.dart';
import '../../state/app_state.dart';
import '../widgets/call/call_person.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/double_tap_heart.dart';
import '../widgets/live/live_ended_panel.dart';
import '../widgets/live/live_overlay.dart';
import '../widgets/live/media_stats.dart';
import '../widgets/over_media.dart';
import 'profile_screen.dart';
import '../theme/ui_tokens.dart';

/// Asks for the title and the audience, then opens the broadcast.
Future<void> showGoLiveSheet(BuildContext context, AppState appState) async {
  final title = TextEditingController();
  var followersOnly = true;
  var screen = false;
  final go = await showAppSheet<bool>(
    context: context,
    isScrollControlled: true,
    showDragHandle: true,
    builder: (context) => StatefulBuilder(
      builder: (context, setSheetState) => Padding(
        padding: EdgeInsets.fromLTRB(
            16, 0, 16, 16 + MediaQuery.viewInsetsOf(context).bottom),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(context.l10n.liveGoLive,
                style: Theme.of(context).textTheme.titleLarge),
            const SizedBox(height: 12),
            TextField(
              controller: title,
              maxLength: 120,
              textCapitalization: TextCapitalization.sentences,
              decoration: InputDecoration(
                hintText: context.l10n.liveTitleHint,
              ),
            ),
            SegmentedButton<bool>(
              segments: [
                ButtonSegment(
                  value: false,
                  icon: const Icon(Icons.videocam_rounded),
                  label: Text(context.l10n.liveSourceCamera),
                ),
                ButtonSegment(
                  value: true,
                  icon: const Icon(Icons.screen_share_rounded),
                  label: Text(context.l10n.liveSourceScreen),
                ),
              ],
              selected: {screen},
              onSelectionChanged: (v) => setSheetState(() => screen = v.first),
            ),
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              value: followersOnly,
              title: Text(context.l10n.liveFollowersOnly),
              onChanged: (v) => setSheetState(() => followersOnly = v),
            ),
            const SizedBox(height: 8),
            FilledButton.icon(
              style: FilledButton.styleFrom(
                backgroundColor: liveRed,
                foregroundColor: Colors.white,
                minimumSize: const Size.fromHeight(48),
              ),
              icon: const Icon(Icons.sensors_rounded),
              label: Text(context.l10n.liveStart),
              onPressed: () => Navigator.of(context).pop(true),
            ),
          ],
        ),
      ),
    ),
  );
  final text = title.text.trim();
  title.dispose();
  if (go != true || !context.mounted) return;
  await Navigator.of(context).push(MaterialPageRoute<void>(
    fullscreenDialog: true,
    builder: (_) => LiveScreen(
      appState: appState,
      title: text,
      public: !followersOnly,
      screen: screen,
    ),
  ));
}

/// Red of the LIVE badge and ring.
const liveRed = Color(0xFFE5245C);

/// A live broadcast: the broadcaster's camera (when [hostActor] is null) or
/// the stream of [hostActor], with the floating chat, reactions that drift
/// up, the audience and the network stats.
class LiveScreen extends StatefulWidget {
  const LiveScreen({
    super.key,
    required this.appState,
    this.hostActor,
    this.liveId,
    this.title = '',
    this.public = false,
    this.screen = false,
  });

  final AppState appState;

  /// Broadcaster to watch; null to broadcast from this device.
  final String? hostActor;
  final String? liveId;
  final String title;
  final bool public;

  /// Broadcast a screen with the camera as a draggable bubble.
  final bool screen;

  bool get broadcasting => hostActor == null;

  @override
  State<LiveScreen> createState() => _LiveScreenState();
}

class _LiveScreenState extends State<LiveScreen> with BusyScreen {
  final _chat = LiveChatController();
  final _reactions = FloatingReactionsController();
  final _input = TextEditingController();
  final _renderer = RTCVideoRenderer();
  final _pipRenderer = RTCVideoRenderer();
  MediaStream? _screenStream;
  late LiveLayout _layout =
      LiveLayout.start(screen: widget.broadcasting && widget.screen);
  Timer? _layoutSave;
  late final _statsCollector =
      WebRtcStatsCollector(sending: widget.broadcasting);
  final Map<String, String> _names = {};

  /// Ids of chat lines this device sent, each shown at once in [_sendChat]. The
  /// core keeps the line in its log and returns it on the next poll; the echo
  /// is matched here by id and dropped, so the line is not shown twice. The
  /// list is capped and an id is removed once its echo is seen.
  final List<String> _sentChatIds = [];

  CoreApi? _api;
  RTCPeerConnection? _pc;
  MediaStream? _localStream;
  Timer? _pollTimer;
  bool _polling = false;
  int _cursor = 0;
  int _unknownPolls = 0;
  String _hostAvatar = '';
  String _hostName = '';
  String? _appliedOffer;
  String _liveId = '';
  int _viewers = 0;
  List<String> _viewerList = const [];
  String? _ended;
  String? _error;
  bool _connected = false;
  bool _statsVisible = false;
  bool _closing = false;
  bool _rendererReady = false;

  /// Candidates that arrived before the offer was applied: libwebrtc refuses
  /// them until then.
  final List<RTCIceCandidate> _pendingCandidates = [];
  bool _offerApplied = false;
  Future<List<Map<String, dynamic>>>? _iceServersReady;
  final _connectWatch = LiveConnectWatch();

  /// The recording the core kept of this live, offered for the story.
  LiveReplaySummary? _replay;

  /// The broadcaster ended the live and chooses what to do with the replay.
  bool _endPanel = false;
  bool _broadcastStopped = false;
  bool _publishing = false;
  bool _published = false;
  int _publishDone = 0;
  int _publishTotal = 0;
  String? _replayError;

  @override
  void initState() {
    super.initState();
    final cfg = widget.appState.config;
    if (cfg != null) _api = CoreApi(config: cfg);
    unawaited(_begin());
    unawaited(_loadHost());
  }

  Future<void> _loadHost() async {
    final host = widget.hostActor;
    if (host == null) return;
    final profile = await ActorRepository.instance.getActor(host);
    if (!mounted || profile == null) return;
    setState(() {
      _hostAvatar = profile.iconUrl;
      _hostName = profile.displayName;
    });
  }

  Future<void> _begin() async {
    await _renderer.initialize();
    await _pipRenderer.initialize();
    _rendererReady = true;
    final api = _api;
    if (api == null) return;
    try {
      if (widget.broadcasting) {
        await _startBroadcast(api);
      } else {
        _liveId = widget.liveId ?? '';
        // Asked now, so that the offer does not wait for the relay.
        _iceServersReady = _iceServers();
        _connectWatch.started(DateTime.now());
        await api.watchLive(hostActor: widget.hostActor!, liveId: _liveId);
      }
      if (!mounted) return;
      unawaited(_pollLoop());
    } catch (e) {
      if (!mounted) return;
      final reason = e is StateError ? e.message : e.toString();
      setState(() => _error = widget.broadcasting
          ? context.l10n.liveStartFailed(reason)
          : context.l10n.liveWatchFailed(reason));
    }
  }

  Future<void> _startBroadcast(CoreApi api) async {
    final mobile = Platform.isAndroid || Platform.isIOS;
    final cameraError = context.l10n.liveCameraError;
    final screenError = context.l10n.liveScreenError;
    final MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        'audio': CallMediaPolicy.audioConstraints(desktop: !mobile),
        'video': CallMediaPolicy.videoConstraints(),
      });
    } catch (_) {
      throw StateError(cameraError);
    }
    if (!mounted) {
      await _stopStream(stream);
      return;
    }
    _localStream = stream;
    MediaStream? screen;
    if (widget.screen) {
      try {
        // Android needs the mediaProjection foreground service first,
        // otherwise creating the projection kills the process.
        if (!await ScreenShareService.prepare()) {
          throw StateError(screenError);
        }
        screen = await navigator.mediaDevices
            .getDisplayMedia({'video': true, 'audio': false});
      } catch (_) {
        await ScreenShareService.stop();
        throw StateError(screenError);
      }
      if (!mounted) {
        await _stopStream(screen);
        return;
      }
      _screenStream = screen;
      _renderer.srcObject = screen;
      _pipRenderer.srcObject = stream;
    } else {
      _renderer.srcObject = stream;
    }
    setState(() {});

    final started = await api.startLive(
        title: widget.title, public: widget.public, screen: widget.screen);
    _liveId = started.liveId;
    final pc = await _peer();
    // Order matters: the core offers audio, the main video and then the
    // camera bubble, and libwebrtc pairs tracks with sections in order.
    for (final track in stream.getAudioTracks()) {
      final sender = await pc.addTrack(track, stream);
      await CallMediaPolicy.tuneSender(sender, video: false, group: false);
    }
    if (screen != null) {
      for (final track in screen.getVideoTracks().take(1)) {
        final sender = await pc.addTrack(track, screen);
        await CallMediaPolicy.tuneSender(sender,
            video: true, group: false, screenShare: true);
      }
    }
    for (final track in stream.getVideoTracks().take(1)) {
      final sender = await pc.addTrack(track, stream);
      // The bubble is small: the group profile keeps its bitrate low.
      await CallMediaPolicy.tuneSender(sender,
          video: true, group: screen != null);
    }
    await _applyOffer(started.offer);
    // Followers learn about the live from the announcement; a failure here
    // still leaves the live reachable by its link.
    unawaited(api
        .announceLive(
            liveId: _liveId, title: widget.title, public: widget.public)
        .catchError((Object e) => debugPrint('live announcement failed: $e')));
  }

  Future<List<Map<String, dynamic>>> _iceServers() async {
    final cfg = widget.appState.config;
    if (cfg == null) return const [];
    final servers = [
      ...buildCallIceServers(
        cfg.webrtcIceUrls,
        username: cfg.webrtcIceUsername,
        credential: cfg.webrtcIceCredential,
        relayHost: callRelayHost(cfg.relayWs, cfg.publicBaseUrl),
      )
    ];
    try {
      final known = servers.map((s) => s['urls']?.toString()).toSet();
      // Late is worse than without: the next attempt finds it in the cache.
      final pool = await RelayCapabilities.turnPool(cfg)
          .timeout(const Duration(seconds: 2));
      for (final server in pool) {
        if (known.add(server['urls']?.toString())) servers.add(server);
      }
    } catch (_) {
      // The community TURN pool is optional.
    }
    return servers;
  }

  Future<RTCPeerConnection> _peer() async {
    final existing = _pc;
    if (existing != null) return existing;
    final pc = await createPeerConnection({
      'iceServers': await (_iceServersReady ?? _iceServers()),
      'sdpSemantics': 'unified-plan',
    });
    _pc = pc;
    pc.onIceCandidate = (candidate) {
      if (candidate.candidate == null || !identical(pc, _pc)) return;
      unawaited(_api?.addLiveCandidate({
        'candidate': candidate.candidate,
        'sdpMid': candidate.sdpMid,
        'sdpMLineIndex': candidate.sdpMLineIndex,
      }).catchError((_) {}));
    };
    pc.onConnectionState = (state) {
      if (!identical(pc, _pc)) return;
      final connected =
          state == RTCPeerConnectionState.RTCPeerConnectionStateConnected;
      if (connected) _connectWatch.connected();
      if (state == RTCPeerConnectionState.RTCPeerConnectionStateFailed) {
        _connectWatch.failed();
      }
      if (mounted && connected != _connected) {
        setState(() => _connected = connected);
      }
    };
    if (!widget.broadcasting) {
      pc.onTrack = (event) async {
        if (event.track.kind != 'video') return;
        // The main video and the camera bubble share one remote stream: give
        // each its own stream so each renderer shows the right track.
        final remote = await createLocalMediaStream('live-remote');
        await remote.addTrack(event.track);
        final pip = (event.track.id ?? '').contains(livePipMarker);
        if (!mounted || !_rendererReady) return;
        setState(() {
          if (pip) {
            _pipRenderer.srcObject = remote;
          } else {
            _renderer.srcObject = remote;
          }
        });
      };
    }
    return pc;
  }

  Future<void> _closePeer() async {
    final pc = _pc;
    _pc = null;
    _offerApplied = false;
    if (pc != null) await pc.close().catchError((_) {});
  }

  /// Joins the live again after a connection that failed or never came up.
  Future<void> _rejoin(CoreApi api) async {
    _connectWatch.started(DateTime.now());
    await _closePeer();
    if (!mounted || _closing) return;
    if (_connected) setState(() => _connected = false);
    _pendingCandidates.clear();
    _iceServersReady = _iceServers();
    await api.watchLive(hostActor: widget.hostActor!, liveId: _liveId);
  }

  Future<void> _applyOffer(String offer) async {
    _appliedOffer = offer;
    // The broadcaster never renegotiates a viewer: another offer belongs to a
    // new connection.
    if (!widget.broadcasting) await _closePeer();
    final pc = await _peer();
    await pc.setRemoteDescription(RTCSessionDescription(offer, 'offer'));
    _offerApplied = true;
    for (final candidate in _pendingCandidates) {
      await pc.addCandidate(candidate).catchError((_) {});
    }
    _pendingCandidates.clear();
    final answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    final sdp = answer.sdp ?? '';
    // Tell the core which video is the camera bubble.
    await _api?.answerLive(
        widget.broadcasting && widget.screen ? markPipSection(sdp) : sdp);
  }

  /// Polls every second, and faster while a viewer waits for the picture.
  Future<void> _pollLoop() async {
    await _poll();
    if (!mounted || _closing || _endPanel || _ended != null) return;
    final waiting = !widget.broadcasting && !_connected;
    _pollTimer = Timer(Duration(milliseconds: waiting ? 250 : 1000),
        () => unawaited(_pollLoop()));
  }

  Future<void> _poll() async {
    final api = _api;
    if (api == null || _polling || _closing || !mounted) return;
    _polling = true;
    try {
      if (!widget.broadcasting && _connectWatch.retryDue(DateTime.now())) {
        await _rejoin(api);
      }
      final state = await api.pollLive(cursor: _cursor);
      if (!mounted || _closing) return;
      if (state.liveId.isNotEmpty &&
          _liveId.isNotEmpty &&
          state.liveId != _liveId) {
        return;
      }
      for (final c in state.candidates) {
        final value = c['candidate']?.toString() ?? '';
        final index = (c['sdpMLineIndex'] as num?)?.toInt() ??
            (c['sdp_mline_index'] as num?)?.toInt();
        // libwebrtc aborts on a candidate without an m-line index.
        if (value.isEmpty || index == null) continue;
        final mid = c['sdpMid']?.toString() ?? c['sdp_mid']?.toString();
        final candidate = RTCIceCandidate(value, mid, index);
        final pc = _pc;
        if (pc == null || !_offerApplied) {
          _pendingCandidates.add(candidate);
        } else {
          await pc.addCandidate(candidate).catchError((_) {});
        }
      }
      final offer = state.offer;
      if (!widget.broadcasting && offer != null && offer != _appliedOffer) {
        await _applyOffer(offer);
      }
      _cursor = state.cursor;
      for (final e in state.events) {
        _onEvent(e);
      }
      // A core that restarted no longer knows this live.
      _unknownPolls = state.role.isEmpty ? _unknownPolls + 1 : 0;
      final ended = widget.broadcasting
          ? null
          : state.role == 'viewer'
              ? state.ended
              : _unknownPolls >= 5
                  ? 'host_lost'
                  : null;
      final layout = state.layout;
      setState(() {
        // The broadcaster's own bubble follows its fingers, not the echo.
        if (!widget.broadcasting && layout != null) _layout = layout;
        _viewers = state.viewers;
        _viewerList = state.viewerList;
        if (widget.broadcasting) _connected = _connected || state.connected;
        _ended = ended;
      });
      if (ended != null) _stopWatching();
    } catch (_) {
      // The next poll retries transient failures.
    } finally {
      _polling = false;
    }
  }

  void _onEvent(LiveEvent e) {
    final name = _name(e.actor);
    switch (e.kind) {
      case 'chat':
        // Our own line was shown at once in _sendChat; the poll reads it back
        // from the core log, so drop that echo by its id. Matching by id, not
        // by text or author, keeps two identical comments — from two people,
        // or from the same person on another device — both on screen.
        if (_sentChatIds.remove(e.id)) return;
        _chat.add(LiveChatLine(author: name, text: e.text ?? ''));
      case 'reaction':
        _reactions.add(e.text ?? '❤️');
      case 'join':
        _chat.add(LiveChatLine(author: name, text: context.l10n.liveJoined));
    }
  }

  String get _selfActor {
    final cfg = widget.appState.config;
    if (cfg == null) return '';
    return '${cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';
  }

  /// Short name for an actor; the display handle arrives asynchronously.
  String _name(String actor) {
    final known = _names[actor];
    if (known != null) return known;
    final uri = Uri.tryParse(actor);
    final fallback = (uri?.pathSegments.isNotEmpty ?? false)
        ? uri!.pathSegments.last
        : actor;
    _names[actor] = fallback;
    unawaited(ActorRepository.instance.getActor(actor).then((profile) {
      final name = profile?.preferredUsername ?? '';
      if (name.isNotEmpty) _names[actor] = name;
    }).catchError((_) {}));
    return fallback;
  }

  Future<void> _sendChat() async {
    final text = _input.text.trim();
    if (text.isEmpty || _ended != null) return;
    _input.clear();
    // Shown at once; the echo the core returns on the next poll is dropped in
    // _onEvent by the id remembered here.
    _chat.add(LiveChatLine(author: _name(_selfActor), text: text, self: true));
    try {
      final id = await _api?.sendLive(text);
      if (id != null && id.isNotEmpty) {
        _sentChatIds.add(id);
        // The host never gets its own line back, so ids can pile up: keep only
        // the most recent few.
        if (_sentChatIds.length > 64) _sentChatIds.removeAt(0);
      }
    } catch (_) {}
  }

  Future<void> _react(String emoji) async {
    if (_ended != null) return;
    _reactions.add(emoji);

    try {
      await _api?.sendLive(emoji, reaction: true);
    } catch (_) {}
  }

  Future<void> _switchCamera() async {
    final tracks = _localStream?.getVideoTracks() ?? const [];
    if (tracks.isEmpty) return;
    try {
      await Helper.switchCamera(tracks.first);
    } catch (_) {}
  }

  Future<void> _close() async {
    if (_closing) return;
    if (widget.broadcasting && _liveId.isNotEmpty && _ended == null) {
      final ok = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          content: Text(context.l10n.liveEndConfirm),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(MaterialLocalizations.of(context).cancelButtonLabel),
            ),
            FilledButton(
              style: FilledButton.styleFrom(backgroundColor: liveRed),
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(context.l10n.liveEnd),
            ),
          ],
        ),
      );
      if (ok != true || !mounted) return;
      await _endWithReplay();
      return;
    }
    if (!mounted || ModalRoute.of(context)?.isCurrent == false) return;
    // PopScope still holds the canPop value of the last build, so maybePop
    // would be refused again and the host could never leave. Pop directly:
    // dispose() stops the broadcast.
    setState(() => _closing = true);
    Navigator.of(context).pop();
  }

  /// Stops the broadcast for everyone, once. Completes when the core has
  /// stopped it (and closed its recording).
  Future<void> _stopBroadcast() async {
    if (_broadcastStopped || !widget.broadcasting) return;
    _broadcastStopped = true;
    final api = _api;
    if (api == null) return;
    try {
      // The core also removes the announcement and tells the other devices.
      await api.stopLive();
    } catch (_) {}
  }

  /// Ends the live but stays on screen to offer its recording for the story.
  Future<void> _endWithReplay() async {
    _pollTimer?.cancel();
    setState(() {
      _endPanel = true;
      _ended = 'ended';
    });
    final pc = _pc;
    _pc = null;
    if (pc != null) unawaited(pc.close().catchError((_) {}));
    // Camera and screen capture end with the live.
    _renderer.srcObject = null;
    _pipRenderer.srcObject = null;
    final stream = _localStream;
    _localStream = null;
    if (stream != null) unawaited(_stopStream(stream));
    final screen = _screenStream;
    _screenStream = null;
    if (screen != null) {
      unawaited(_stopStream(screen));
      unawaited(ScreenShareService.stop());
    }
    await _stopBroadcast();
    LiveReplaySummary? replay;
    final api = _api;
    if (api != null) {
      try {
        replay = await LiveReplayService.fetch(api);
      } catch (_) {
        // An older core keeps no recording: just leave.
      }
    }
    if (!mounted) return;
    if (replay == null || replay.liveId != _liveId) {
      _leave();
      return;
    }
    setState(() => _replay = replay);
  }

  Future<void> _shareReplay() async {
    final replay = _replay;
    final api = _api;
    if (replay == null || api == null || _publishing) return;
    setState(() {
      _publishing = true;
      _replayError = null;
    });
    try {
      await LiveReplayService.publish(api, replay, onProgress: (done, total) {
        if (!mounted) return;
        setState(() {
          _publishDone = done;
          _publishTotal = total;
        });
      });
      if (!mounted) return;
      setState(() => _published = true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _replayError = context.l10n
          .liveReplayFailed(e is StateError ? e.message : e.toString()));
    } finally {
      if (mounted) setState(() => _publishing = false);
    }
  }

  void _leave() {
    // A second tap while the screen fades out would close the page below.
    if (ModalRoute.of(context)?.isCurrent == false) return;
    if (_publishing) {
      // The upload goes on in the background.
      _closing = true;
      Navigator.of(context).pop();
      return;
    }
    setState(() => _closing = true);
    Navigator.of(context).pop();
  }

  void _updateLayout(LiveLayout next, {bool save = true}) {
    if (next == _layout) return;
    setState(() => _layout = next);
    if (save) _saveLayout();
  }

  /// Sends the layout to the core; viewers get it with the next heartbeat.
  void _saveLayout() {
    // Dragging changes the layout every frame: viewers get the final spot.
    _layoutSave?.cancel();
    _layoutSave = Timer(const Duration(milliseconds: 250), () {
      final api = _api;
      if (api == null || _closing) return;
      unawaited(api.setLiveLayout(_layout).catchError((_) {}));
    });
  }

  Future<void> _stopStream(MediaStream stream) async {
    for (final track in stream.getTracks()) {
      await track.stop();
    }
    await stream.dispose();
  }

  @override
  void dispose() {
    _closing = true;
    _pollTimer?.cancel();
    final api = _api;
    if (api != null) {
      if (widget.broadcasting) {
        unawaited(_stopBroadcast());
      } else {
        unawaited(api.leaveLive().catchError((_) {}));
      }
    }
    // A recording nobody chose to share does not stay on the device.
    if (api != null && _replay != null && !_publishing && !_published) {
      unawaited(api.discardLiveReplay().catchError((Object _) {}));
    }
    final pc = _pc;
    if (pc != null) unawaited(pc.close().catchError((_) {}));
    final stream = _localStream;
    if (stream != null) unawaited(_stopStream(stream));
    final screen = _screenStream;
    if (screen != null) {
      unawaited(_stopStream(screen));
      unawaited(ScreenShareService.stop());
    }
    _layoutSave?.cancel();
    _renderer.srcObject = null;
    unawaited(_renderer.dispose());
    _pipRenderer.srcObject = null;
    unawaited(_pipRenderer.dispose());
    _chat.dispose();
    _reactions.dispose();
    _input.dispose();
    super.dispose();
  }

  /// Why a viewer sees no live any more; null while it goes on.
  Widget? _viewerEndPanel(BuildContext context) {
    final ended = _ended;
    final error = _error;
    if (widget.broadcasting || (ended == null && error == null)) return null;
    final l10n = context.l10n;
    final host = widget.hostActor!;
    final (title, message) = switch (ended) {
      null => (l10n.liveUnavailable, error!),
      'full' => (l10n.liveUnavailable, l10n.liveFull),
      'forbidden' => (l10n.liveUnavailable, l10n.liveForbidden),
      'host_lost' => (l10n.liveEndedViewer, l10n.liveHostLost),
      _ => (
          l10n.liveEndedViewer,
          l10n.liveEndedBy(_hostName.isEmpty ? _name(host) : _hostName)
        ),
    };
    return LiveEndedPanel(
      title: title,
      message: message,
      avatarUrl: _hostAvatar,
      onClose: _leave,
      onOpenProfile: () => Navigator.of(context).pushReplacement(
        MaterialPageRoute<void>(
          builder: (_) =>
              ProfileScreen(appState: widget.appState, actorUrl: host),
        ),
      ),
    );
  }

  /// The picture and the sound stop with the live, not when the viewer leaves.
  void _stopWatching() {
    _pollTimer?.cancel();
    final pc = _pc;
    _pc = null;
    if (_rendererReady) {
      _renderer.srcObject = null;
      _pipRenderer.srcObject = null;
    }
    if (pc != null) unawaited(pc.close().catchError((_) {}));
    FocusManager.instance.primaryFocus?.unfocus();
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final viewerEnd = _viewerEndPanel(context);
    if (viewerEnd != null) {
      return Scaffold(backgroundColor: Colors.black, body: viewerEnd);
    }
    final viewers = [
      for (final actor in _viewerList)
        LiveViewer(actor: actor, name: _name(actor)),
    ];
    return PopScope(
      canPop: _closing || !widget.broadcasting || _liveId.isEmpty || _endPanel,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) unawaited(_close());
      },
      child: Scaffold(
        backgroundColor: Colors.black,
        resizeToAvoidBottomInset: true,
        body: Stack(
          fit: StackFit.expand,
          children: [
            if (_rendererReady)
              RTCVideoView(
                _renderer,
                // A screen is shown whole and never mirrored.
                mirror: widget.broadcasting && !_layout.screen,
                objectFit: _layout.screen
                    ? RTCVideoViewObjectFit.RTCVideoViewObjectFitContain
                    : RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
              ),
            if (_rendererReady && _layout.showsPip)
              LivePipBubble(
                renderer: _pipRenderer,
                layout: _layout,
                mirror: widget.broadcasting,
                onMoved: widget.broadcasting
                    ? (next) => _updateLayout(next, save: false)
                    : null,
                onMoveEnd: widget.broadcasting ? _saveLayout : null,
              ),
            if (_waiting && widget.broadcasting && _renderer.srcObject != null)
              const Center(
                child: CircularProgressIndicator(color: Colors.white),
              )
            else if (_waiting)
              DecoratedBox(
                decoration: callBackdrop,
                child: Center(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      CallAvatar(
                        name: _personName,
                        imageUrl: _personAvatar,
                        size: 112,
                        ringing: true,
                      ),
                      const SizedBox(height: 24),
                      Text(l10n.liveConnecting,
                          style: const TextStyle(
                              color: Colors.white,
                              fontSize: UiTokens.textTitle)),
                    ],
                  ),
                ),
              ),
            // Two taps on the picture send a heart.
            if (!widget.broadcasting && _connected && _ended == null)
              DoubleTapHeart(
                onLike: () => _react(liveReactionEmoji.first),
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => FocusManager.instance.primaryFocus?.unfocus(),
                  child: const SizedBox.expand(),
                ),
              ),
            // Two short scrims keep the white overlay readable without
            // dimming the video: one under the top bar, one under the chat.
            const Positioned(
              top: 0,
              left: 0,
              right: 0,
              height: 110,
              child: IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      begin: Alignment.topCenter,
                      end: Alignment.bottomCenter,
                      colors: [Color(0x73000000), Color(0x00000000)],
                    ),
                  ),
                ),
              ),
            ),
            const Positioned(
              bottom: 0,
              left: 0,
              right: 0,
              height: 220,
              child: IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      begin: Alignment.topCenter,
                      end: Alignment.bottomCenter,
                      colors: [Color(0x00000000), Color(0x8C000000)],
                    ),
                  ),
                ),
              ),
            ),
            Positioned(
              right: 8,
              bottom: 90,
              width: 90,
              height: 320,
              child: FloatingReactions(controller: _reactions),
            ),
            SafeArea(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  _topBar(context, viewers),
                  if (!_endPanel)
                    Expanded(
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          if (_statsVisible)
                            Flexible(
                              child: Padding(
                                padding: const EdgeInsets.all(8),
                                child: MediaStatsPanel(
                                  read: () => _statsCollector
                                      .collect([if (_pc != null) _pc!]),
                                ),
                              ),
                            ),
                          const Spacer(),
                          Padding(
                            padding: const EdgeInsets.fromLTRB(0, 8, 4, 0),
                            child:
                                SingleChildScrollView(child: _sideBar(context)),
                          ),
                        ],
                      ),
                    )
                  else
                    const Spacer(),
                  if (_endPanel)
                    _replayPanel(context)
                  else if (_error != null)
                    _notice(_error!),
                  if (!_endPanel)
                    Padding(
                      padding: const EdgeInsets.fromLTRB(12, 0, 110, 8),
                      child: LiveChatOverlay(controller: _chat),
                    ),
                  if (_ended == null && _error == null) _composer(context),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// Nothing goes on air yet.
  bool get _waiting => !_connected && _error == null && _ended == null;

  /// Who broadcasts.
  String get _personName {
    final host = widget.hostActor;
    if (host != null) return _hostName.isEmpty ? _name(host) : _hostName;
    final cfg = widget.appState.config;
    final name = cfg?.displayName.trim() ?? '';
    return name.isEmpty ? cfg?.username ?? '' : name;
  }

  String get _personAvatar =>
      widget.broadcasting ? widget.appState.config?.iconUrl ?? '' : _hostAvatar;

  Widget _topBar(BuildContext context, List<LiveViewer> viewers) {
    final l10n = context.l10n;
    final title = widget.title.trim();
    return OverMedia(
      child: Padding(
        padding: const EdgeInsets.fromLTRB(12, 8, 4, 0),
        child: Row(
          children: [
            ChatAvatar(name: _personName, imageUrl: _personAvatar, size: 40),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    _personName,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                        color: Colors.white,
                        fontSize: UiTokens.textBody,
                        fontWeight: FontWeight.w700),
                  ),
                  if (title.isNotEmpty)
                    Text(
                      title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: const TextStyle(
                          color: Colors.white, fontSize: UiTokens.textMeta),
                    ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 5),
              decoration: BoxDecoration(
                color: liveRed,
                borderRadius: BorderRadius.circular(UiTokens.radiusSm),
              ),
              child: Text(l10n.liveBadge,
                  style: const TextStyle(
                      color: Colors.white,
                      fontSize: UiTokens.textCaption,
                      height: 1.1,
                      fontWeight: FontWeight.w800,
                      shadows: [],
                      letterSpacing: 0.6)),
            ),
            const SizedBox(width: 6),
            LiveViewersPill(
              viewers: viewers,
              count: widget.broadcasting ? null : _viewers,
            ),
            IconButton(
              tooltip: widget.broadcasting
                  ? l10n.liveEnd
                  : MaterialLocalizations.of(context).closeButtonTooltip,
              color: Colors.white,
              onPressed: _close,
              icon: const Icon(Icons.close_rounded, size: 28),
            ),
          ],
        ),
      ),
    );
  }

  /// Less used commands, one under the other on the side.
  Widget _sideBar(BuildContext context) {
    final l10n = context.l10n;
    final round = _layout.shape == LivePipShape.circle;
    Widget button(IconData icon, String tooltip, VoidCallback onPressed) =>
        IconButton(
          tooltip: tooltip,
          color: Colors.white,
          onPressed: onPressed,
          icon: Icon(icon, size: 26),
        );
    return OverMedia(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (widget.broadcasting)
            button(Icons.cameraswitch_outlined, l10n.liveSwitchCamera,
                _switchCamera),
          if (widget.broadcasting && _layout.screen) ...[
            button(
                _layout.visible
                    ? Icons.videocam_outlined
                    : Icons.videocam_off_outlined,
                l10n.livePipShowHide,
                () =>
                    _updateLayout(_layout.copyWith(visible: !_layout.visible))),
            button(
                round ? Icons.crop_square_rounded : Icons.circle_outlined,
                round ? l10n.livePipSquare : l10n.livePipRound,
                () => _updateLayout(_layout.copyWith(
                    shape: round ? LivePipShape.square : LivePipShape.circle))),
          ],
          button(
              _statsVisible ? Icons.insights_rounded : Icons.insights_outlined,
              l10n.statsTitle,
              () => setState(() => _statsVisible = !_statsVisible)),
        ],
      ),
    );
  }

  /// After the end: share the recording to the story, or let it go.
  Widget _replayPanel(BuildContext context) {
    final l10n = context.l10n;
    final replay = _replay;
    final bytes = replay?.bytes;
    final minutes =
        math.max(1, ((replay?.duration.inSeconds ?? 0) / 60).ceil());
    final megabytes =
        bytes == null ? 0 : math.max(1, (bytes / (1024 * 1024)).round());
    final ready = bytes != null;
    final empty = ready && bytes == 0;
    Widget body;
    if (_published) {
      body = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(Icons.check_circle_rounded, color: Colors.white, size: 44),
          const SizedBox(height: 10),
          Text(l10n.liveReplaySaved,
              textAlign: TextAlign.center,
              style: const TextStyle(
                  color: Colors.white, fontSize: UiTokens.textTitle)),
          const SizedBox(height: 16),
          FilledButton(
            style: FilledButton.styleFrom(
              backgroundColor: Colors.white,
              foregroundColor: Colors.black,
              minimumSize: const Size.fromHeight(48),
            ),
            onPressed: _leave,
            child: Text(l10n.liveReplayDone),
          ),
        ],
      );
    } else if (_publishing) {
      final total = math.max(1, _publishTotal);
      body = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(l10n.liveReplayUploading(_publishDone, _publishTotal),
              textAlign: TextAlign.center,
              style: const TextStyle(
                  color: Colors.white, fontSize: UiTokens.textBody)),
          const SizedBox(height: 14),
          ClipRRect(
            borderRadius: BorderRadius.circular(4),
            child: LinearProgressIndicator(
              value: _publishTotal == 0 ? null : _publishDone / total,
              minHeight: 6,
              color: Colors.white,
              backgroundColor: Colors.white24,
            ),
          ),
          const SizedBox(height: 14),
          TextButton(
            style: TextButton.styleFrom(foregroundColor: Colors.white70),
            onPressed: _leave,
            child: Text(MaterialLocalizations.of(context).closeButtonLabel),
          ),
        ],
      );
    } else {
      body = Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (!ready)
            const Center(
              child: Padding(
                padding: EdgeInsets.all(8),
                child: CircularProgressIndicator(color: Colors.white),
              ),
            )
          else if (empty)
            Text(l10n.liveReplayNoRecording,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white70))
          else ...[
            Text(l10n.liveReplayInfo(minutes, megabytes),
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white70, height: 1.35)),
            if (replay?.truncated ?? false) ...[
              const SizedBox(height: 6),
              Text(l10n.liveReplayLimit(LiveReplayService.maxLength.inMinutes),
                  textAlign: TextAlign.center,
                  style: const TextStyle(
                      color: Colors.white54, fontSize: UiTokens.textCaption)),
            ],
          ],
          if (_replayError != null) ...[
            const SizedBox(height: 10),
            Text(_replayError!,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Color(0xFFFF8A8A))),
          ],
          const SizedBox(height: 18),
          if (ready && !empty)
            FilledButton.icon(
              style: FilledButton.styleFrom(
                backgroundColor: Colors.white,
                foregroundColor: Colors.black,
                minimumSize: const Size.fromHeight(48),
              ),
              onPressed: _shareReplay,
              icon: const Icon(Icons.add_circle_outline_rounded),
              label: Text(l10n.liveReplayShare),
            ),
          const SizedBox(height: 6),
          TextButton(
            style: TextButton.styleFrom(
              foregroundColor: Colors.white,
              minimumSize: const Size.fromHeight(44),
            ),
            onPressed: ready ? _leave : null,
            child: Text(empty ? l10n.liveReplayDone : l10n.liveReplayDiscard),
          ),
        ],
      );
    }
    return Padding(
      padding: const EdgeInsets.all(16),
      child: Container(
        padding: const EdgeInsets.fromLTRB(20, 20, 20, 12),
        decoration: BoxDecoration(
          color: const Color(0xE6121212),
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          border: Border.all(color: Colors.white12),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(l10n.liveEndedTitle,
                textAlign: TextAlign.center,
                style: const TextStyle(
                    color: Colors.white,
                    fontSize: UiTokens.textHeading,
                    fontWeight: FontWeight.w700)),
            const SizedBox(height: 12),
            body,
          ],
        ),
      ),
    );
  }

  Widget _notice(String text) => Padding(
        padding: const EdgeInsets.all(16),
        child: Container(
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            color: Colors.black.withAlpha(170),
            borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          ),
          child: Text(text,
              textAlign: TextAlign.center,
              style: const TextStyle(
                  color: Colors.white, fontSize: UiTokens.textBody)),
        ),
      );

  Widget _composer(BuildContext context) {
    final l10n = context.l10n;
    final border = OutlineInputBorder(
      borderRadius: BorderRadius.circular(UiTokens.radiusCard),
      borderSide: const BorderSide(color: Colors.white38),
    );
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 0, 8, 8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: LiveReactionBar(onReact: _react),
          ),
          Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _input,
                  maxLength: 280,
                  textInputAction: TextInputAction.send,
                  textCapitalization: TextCapitalization.sentences,
                  onSubmitted: (_) => _sendChat(),
                  style: const TextStyle(color: Colors.white),
                  decoration: InputDecoration(
                    counterText: '',
                    isDense: true,
                    hintText: l10n.liveChatHint,
                    hintStyle: const TextStyle(color: Colors.white70),
                    filled: true,
                    fillColor: Colors.black.withAlpha(90),
                    contentPadding: const EdgeInsets.symmetric(
                        horizontal: 18, vertical: 14),
                    border: border,
                    enabledBorder: border,
                    focusedBorder: border.copyWith(
                        borderSide: const BorderSide(color: Colors.white)),
                  ),
                ),
              ),
              // The button appears when there is something to send.
              ValueListenableBuilder(
                valueListenable: _input,
                builder: (context, value, _) => value.text.trim().isEmpty
                    ? const SizedBox(width: 4)
                    : IconButton(
                        tooltip: l10n.liveSend,
                        color: Colors.white,
                        onPressed: _sendChat,
                        icon: const Icon(Icons.send_rounded),
                      ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// The camera bubble of a screen live. The broadcaster drags it anywhere;
/// viewers see it where the broadcaster left it, round or square.
class LivePipBubble extends StatefulWidget {
  const LivePipBubble({
    super.key,
    required this.renderer,
    required this.layout,
    this.mirror = false,
    this.onMoved,
    this.onMoveEnd,
  });

  final RTCVideoRenderer renderer;
  final LiveLayout layout;
  final bool mirror;

  /// Null for viewers: only the broadcaster moves the bubble.
  final ValueChanged<LiveLayout>? onMoved;
  final VoidCallback? onMoveEnd;

  @override
  State<LivePipBubble> createState() => _LivePipBubbleState();
}

class _LivePipBubbleState extends State<LivePipBubble> {
  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(builder: (context, box) {
      final layout = widget.layout;
      final side = (box.maxWidth * layout.size).clamp(72.0, 320.0).toDouble();
      final freeX = (box.maxWidth - side).clamp(1.0, double.infinity);
      final freeY = (box.maxHeight - side).clamp(1.0, double.infinity);
      final round = layout.shape == LivePipShape.circle;
      final video = RTCVideoView(
        widget.renderer,
        mirror: widget.mirror,
        objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
      );
      final bubble = Container(
        width: side,
        height: side,
        decoration: BoxDecoration(
          shape: round ? BoxShape.circle : BoxShape.rectangle,
          borderRadius:
              round ? null : BorderRadius.circular(UiTokens.radiusCardSm),
          border: Border.all(color: Colors.white, width: 2),
          boxShadow: const [
            BoxShadow(color: Color(0x66000000), blurRadius: 12),
          ],
        ),
        child: round
            ? ClipOval(child: video)
            : ClipRRect(
                borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
                child: video),
      );
      final onMoved = widget.onMoved;
      return Stack(children: [
        Positioned(
          left: layout.x * freeX,
          top: layout.y * freeY,
          child: onMoved == null
              ? IgnorePointer(child: bubble)
              : Tooltip(
                  message: context.l10n.livePipHint,
                  child: GestureDetector(
                    onPanUpdate: (d) => onMoved(widget.layout.copyWith(
                      x: (widget.layout.x * freeX + d.delta.dx) / freeX,
                      y: (widget.layout.y * freeY + d.delta.dy) / freeY,
                    )),
                    onPanEnd: (_) => widget.onMoveEnd?.call(),
                    child: bubble,
                  ),
                ),
        ),
      ]);
    });
  }
}
