/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart'
    show defaultTargetPlatform, TargetPlatform;
import 'package:material_ui/material_ui.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_models.dart';
import '../../services/core_event_stream.dart';
import '../../services/audio_devices.dart';
import '../../services/call_activity_marker.dart';
import '../../services/call_ice_config.dart';
import '../../services/call_media_policy.dart';
import '../../services/relay_capabilities.dart';
import '../../services/screen_share_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/live/media_stats.dart';

/// WebRTC audio/video: ICE tries direct paths and configured TURN operators.
/// Chat carries encrypted signaling; group calls use a mesh of peer connections.
class CallScreen extends StatefulWidget {
  const CallScreen({
    super.key,
    required this.appState,
    required this.threadId,
    required this.title,
    required this.mediaType,
    this.isGroup = false,
    this.incoming = false,
    this.callId,
    this.remoteActor,
    this.conference = false,
    this.conferenceRoomId,
    this.conferenceHostActor,
  });

  final AppState appState;
  final String threadId;
  final String title;
  final String mediaType; // 'audio' or 'video'
  final bool isGroup;
  final bool incoming;
  final String? callId;
  final String? remoteActor;

  /// Forces conference mode even when the setting is off (guest invite path).
  final bool conference;
  final String? conferenceRoomId;
  final String? conferenceHostActor;

  /// Number of call screens currently mounted. The shell uses it to keep
  /// transient banners (announcements, new messages) off the call controls.
  static int active = 0;

  @override
  State<CallScreen> createState() => _CallScreenState();
}

class _CallScreenState extends State<CallScreen> with BusyScreen {
  late final String _callId;
  final Map<String, RTCPeerConnection> _pcs = {};
  final Map<String, RTCVideoRenderer> _remoteRenderers = {};
  final Map<String, List<RTCIceCandidate>> _pendingIce = {};
  final Set<String> _participants = {};
  final Set<String> _connected = {};
  final Set<String> _rosterDone = {};
  MediaStream? _localStream;
  MediaStream? _screenStream;
  RTCVideoRenderer? _localRenderer;
  final Map<String, RTCRtpSender> _videoSenders = {};
  final Map<String, RTCRtpSender> _audioSenders = {};
  // Screen-sharing senders are reserved before the first offer so sharing
  // reuses stable transceivers instead of appending new m-lines: libwebrtc
  // rejects a re-offer whose m-line order changed (see _createPc).
  final Map<String, RTCRtpSender> _screenVideoSenders = {};
  final Map<String, RTCRtpSender> _screenAudioSenders = {};
  MediaStreamTrack? _cameraTrack;
  MediaStreamTrack? _micTrack;
  bool _micOn = true;
  bool _cameraOn = true;
  bool _frontCamera = true;
  bool _screenSharing = false;
  bool _screenShareBusy = false;
  String? _screenShareOutputBackup;
  bool _screenShareOutputChanged = false;
  bool _ended = false;
  bool _connecting = true;
  String? _error;
  int _lastSignalMs = 0;
  int _lastSignalId = 0;
  Timer? _signalTimer;
  Timer? _activityTimer;
  Timer? _retrySignal;
  Map<String, dynamic>? _retryData;
  int _retryCount = 0;
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _durationTimer;
  Timer? _mediaStatsTimer;
  bool _statsVisible = false;
  final WebRtcStatsCollector _statsCollector =
      WebRtcStatsCollector(sending: false);
  bool _collectingMediaStats = false;
  DateTime? _startedAt;
  bool _fetching = false;
  final Map<String, int> _iceRestarts = {};
  Timer? _connectWatchdog;
  // Conference (SFU) mode: the core hosts the forwarding node and this client
  // connects to it with a single peer connection instead of building a mesh.
  RTCPeerConnection? _conferencePc;
  RTCRtpSender? _conferenceVideoSender;
  Timer? _conferencePollTimer;
  String _conferenceRole = '';
  String? _conferenceAppliedOffer;
  bool _conferenceConnected = false;
  bool _conferencePolling = false;
  final Map<String, String> _conferenceTrackActors = {};

  /// Two fresh ICE generations usually repair a path that broke after the
  /// first candidate exchange; further attempts only delay the error message.
  static const int _maxIceRestarts = 2;

  String get _selfActor {
    final cfg = widget.appState.config;
    if (cfg == null) return '';
    return '${cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';
  }

  @override
  void initState() {
    super.initState();
    CallScreen.active++;
    widget.appState.holdCore();
    unawaited(CallActivityMarker.start());
    // A banner already on screen would cover the call controls.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) ScaffoldMessenger.of(context).hideCurrentSnackBar();
    });
    _callId = widget.callId?.trim().isNotEmpty == true
        ? widget.callId!.trim()
        : 'call-${DateTime.now().microsecondsSinceEpoch}-${Random().nextInt(9999)}';
    _lastSignalMs = DateTime.now().millisecondsSinceEpoch;
    // The account's other devices show that it is in a call here.
    _reportActivity(true);
    _activityTimer = Timer.periodic(
        const Duration(seconds: 20), (_) => _reportActivity(true));
    _start();
  }

  void _reportActivity(bool active) {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    unawaited(CoreApi(config: cfg)
        .reportCall(id: _callId, title: widget.title, active: active)
        .catchError((Object _) {}));
  }

  @override
  void dispose() {
    _ended = true;
    CallScreen.active = (CallScreen.active - 1).clamp(0, 1 << 30);
    widget.appState.releaseCore();
    unawaited(CallActivityMarker.stop());
    _activityTimer?.cancel();
    _reportActivity(false);
    _signalTimer?.cancel();
    _retrySignal?.cancel();
    _streamSub?.cancel();
    _durationTimer?.cancel();
    _mediaStatsTimer?.cancel();
    _connectWatchdog?.cancel();
    _conferencePollTimer?.cancel();
    final conferencePc = _conferencePc;
    _conferencePc = null;
    _conferenceVideoSender = null;
    if (conferencePc != null) unawaited(_disposeConferencePeer(conferencePc));
    for (final r in _remoteRenderers.values) {
      r.dispose();
    }
    _localRenderer?.dispose();
    for (final pc in _pcs.values) {
      pc.close();
    }
    final stream = _localStream;
    for (final track in [
      ...?_localStream?.getTracks(),
      ...?_screenStream?.getTracks(),
    ]) {
      unawaited(track.stop());
    }
    if (stream != null) unawaited(stream.dispose());
    _localStream = null;
    _screenStream = null;
    unawaited(ScreenShareService.stop());
    unawaited(Helper.setSpeakerphoneOn(false));
    super.dispose();
  }

  Future<void> _disposeConferencePeer(RTCPeerConnection pc) async {
    try {
      await pc.close().timeout(const Duration(seconds: 3));
    } catch (error) {
      debugPrint('Conference peer close failed: $error');
    } finally {
      // Release native resources even if transport shutdown fails or times out.
      try {
        await pc.dispose();
      } catch (error) {
        debugPrint('Conference peer dispose failed: $error');
      }
    }
  }

  /// Starts or joins a conference through the core SFU: the local client gets
  /// one peer connection to the forwarding host instead of one per participant.
  Future<void> _startConference() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    try {
      if (widget.incoming) {
        _conferenceRole = 'guest';
        debugPrint('[conf] guest join room=${widget.conferenceRoomId}');
        await api.joinConference(
          threadId: widget.threadId,
          roomId: widget.conferenceRoomId ?? '',
          hostActor: widget.conferenceHostActor ?? widget.remoteActor ?? '',
        );
        debugPrint('[conf] guest joined');
      } else {
        final started = await api.startConference(threadId: widget.threadId);
        _conferenceRole = 'host';
        await _applyConferenceOffer(started.offer);
      }
      debugPrint('[conf] role=$_conferenceRole polling');
      if (_ended || !mounted) return;
      _conferencePollTimer = Timer.periodic(
        const Duration(seconds: 2),
        (_) => unawaited(_pollConference()),
      );
      await _pollConference();
      if (mounted) setState(() {});
    } catch (e) {
      debugPrint('[conf] start failed: $e');
      if (mounted && !_ended) setState(() => _error = e.toString());
    }
  }

  Future<RTCPeerConnection> _conferencePeer() async {
    final existing = _conferencePc;
    if (existing != null) return existing;
    final servers = await _iceServers();
    if (_ended || !mounted) throw StateError('call ended during ICE setup');
    final pc = await createPeerConnection({
      'iceServers': servers,
      'sdpSemantics': 'unified-plan',
    });
    _conferencePc = pc;
    final stream = _localStream;
    if (stream != null) {
      for (final track in stream.getTracks()) {
        final sender = await pc.addTrack(track, stream);
        if (track.kind == 'video') _conferenceVideoSender = sender;
        // One upload per participant: the conference keeps the full 720p/1.5
        // Mbps profile instead of the per-peer downscale used by the mesh.
        await CallMediaPolicy.tuneSender(sender,
            video: track.kind == 'video', group: false);
      }
    }
    pc.onIceCandidate = (candidate) {
      if (candidate.candidate == null) return;
      final cfg = widget.appState.config;
      if (cfg == null) return;
      unawaited(CoreApi(config: cfg).addConferenceCandidate(
        candidate: {
          'candidate': candidate.candidate,
          // The Rust SFU deserializes RTCIceCandidateInit, which expects
          // sdpMLineIndex; keep the snake_case keys for the call path too.
          'sdp_mid': candidate.sdpMid,
          'sdpMid': candidate.sdpMid,
          'sdp_mline_index': candidate.sdpMLineIndex,
          'sdpMLineIndex': candidate.sdpMLineIndex,
        },
        threadId: widget.threadId,
      ).catchError((_) {}));
    };
    pc.onTrack = (event) async {
      final trackId = event.track.id ?? '';
      var actor = _conferenceTrackActors[trackId];
      if (actor == null) {
        // The SFU names the forwarded stream `conference-<actor>`; the plugin
        // may hand the receiving side an opaque track id, so the stream id is
        // the reliable source of the participant behind the tile.
        final streamId =
            event.streams.isNotEmpty ? event.streams.first.id : null;
        if (streamId != null && streamId.startsWith('conference-')) {
          actor = streamId.substring('conference-'.length);
        }
        actor ??= _conferenceActorForTrack(trackId) ?? 'sfu-$trackId';
        _conferenceTrackActors[trackId] = actor;
      }
      if (event.track.kind != 'video') return;
      MediaStream remote;
      if (event.streams.isNotEmpty) {
        remote = event.streams.first;
      } else {
        remote = await createLocalMediaStream('remote-$actor');
        await remote.addTrack(event.track);
      }
      _participants.add(actor);
      await _ensureRenderer(actor, remote);
      if (mounted) setState(() {});
    };
    pc.onConnectionState = (state) {
      _conferenceConnected =
          state == RTCPeerConnectionState.RTCPeerConnectionStateConnected;
      if (_conferenceConnected) {
        _connecting = false;
        _error = null;
        if (mounted) setState(() {});
      }
    };
    return pc;
  }

  /// The SFU names each forwarded track `<source actor>-Video`/`-Audio`, so the
  /// grid can label every remote tile with the participant it belongs to.
  String? _conferenceActorForTrack(String trackId) {
    for (final suffix in const ['-Video', '-Audio']) {
      if (trackId.endsWith(suffix)) {
        return trackId.substring(0, trackId.length - suffix.length);
      }
    }
    return null;
  }

  Future<void> _applyConferenceOffer(String offer) async {
    if (offer.isEmpty || _conferenceAppliedOffer == offer) return;
    _conferenceAppliedOffer = offer;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    // A new offer after the host changed (election) must not be applied to a
    // peer connection that is still tied to the dead host.
    if (_conferencePc != null && !_conferenceConnected) {
      final dead = _conferencePc;
      _conferencePc = null;
      _conferenceVideoSender = null;
      _conferenceTrackActors.clear();
      if (dead != null) {
        unawaited(_disposeConferencePeer(dead));
      }
    }
    final pc = await _conferencePeer();
    await pc.setRemoteDescription(RTCSessionDescription(offer, 'offer'));
    final answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    final local = await _settledLocalDescription(pc, answer);
    await CoreApi(config: cfg).answerConference(
      sdp: local.sdp ?? answer.sdp ?? '',
      threadId: widget.threadId,
    );
    if (mounted) setState(() => _connecting = true);
  }

  /// Polls the core for the host offer, the roster and the ICE candidates the
  /// local client must add.
  Future<void> _pollConference() async {
    final cfg = widget.appState.config;
    if (cfg == null || _ended || !mounted || _conferencePolling) return;
    _conferencePolling = true;
    try {
      final poll = await CoreApi(config: cfg).pollConference();
      if (_ended || !mounted) return;
      final pc = await _conferencePeer();
      for (final candidate in poll.candidates) {
        final value = candidate['candidate']?.toString() ?? '';
        final mid =
            candidate['sdp_mid']?.toString() ?? candidate['sdpMid']?.toString();
        final index = (candidate['sdp_mline_index'] as num?)?.toInt() ??
            (candidate['sdpMLineIndex'] as num?)?.toInt();
        // Adding a candidate without an m-line index aborts libwebrtc on
        // Android, so drop it instead of crashing the call.
        if (value.isEmpty || index == null) continue;
        try {
          await pc.addCandidate(RTCIceCandidate(value, mid, index));
        } catch (_) {}
      }
      final state = poll.state;
      if (!state.active) {
        // The host closed the room: a guest must not stay on a dead call.
        unawaited(_end(notify: false));
        return;
      }
      if (state.role.isNotEmpty && state.role != _conferenceRole) {
        final old = _conferencePc;
        _conferencePc = null;
        _conferenceVideoSender = null;
        _conferenceAppliedOffer = null;
        _conferenceTrackActors.clear();
        _conferenceConnected = false;
        if (old != null) unawaited(_disposeConferencePeer(old));
        _conferenceRole = state.role;
        if (mounted) setState(() {});
      }
      final offer = state.offer;
      if (offer != null && _conferenceAppliedOffer != offer) {
        await _applyConferenceOffer(offer);
      }
      var changed = false;
      for (final actor in state.participants) {
        final trimmed = actor.trim();
        if (trimmed.isEmpty || trimmed == _selfActor) continue;
        if (_participants.add(trimmed)) changed = true;
      }
      if (changed && mounted) setState(() {});
    } catch (_) {
      // A later poll retries transient signalling failures.
    } finally {
      _conferencePolling = false;
    }
  }

  Future<void> _start() async {
    try {
      final renderer = RTCVideoRenderer();
      await renderer.initialize();
      if (_ended || !mounted) {
        await renderer.dispose();
        return;
      }
      _localRenderer = renderer;
      // The desktop audio settings persist the operator's chosen microphone
      // and speaker. Selecting them before capture makes the call use the
      // devices the user tested instead of the system defaults.
      final desktop = defaultTargetPlatform == TargetPlatform.linux ||
          defaultTargetPlatform == TargetPlatform.windows ||
          defaultTargetPlatform == TargetPlatform.macOS;
      final prefs = widget.appState.prefs;
      final inputId = prefs.audioInputDeviceId;
      final outputId = prefs.audioOutputDeviceId;
      String? effectiveInput;
      if (desktop) {
        try {
          // An empty preference means the system default. Resolve it explicitly
          // because the native bridge keeps the device selected by an earlier
          // call or by the audio settings screen.
          final effectiveOutput = outputId.isNotEmpty
              ? outputId
              : await AudioDevices.defaultOutputId();
          if (effectiveOutput != null) {
            await Helper.selectAudioOutput(effectiveOutput);
          }
        } catch (_) {
          // A removed device falls back to the system default.
        }
        try {
          effectiveInput = inputId.isNotEmpty
              ? inputId
              : await AudioDevices.defaultInputId();
          if (effectiveInput != null) {
            await Helper.selectAudioInput(effectiveInput);
          }
        } catch (_) {
          // A removed device falls back to the system default.
        }
      }
      // Mono 48 kHz Opus with echo cancellation and noise suppression: the
      // speech bitrate stays low without any perceptible quality loss.
      final audioConstraints = CallMediaPolicy.audioConstraints(
        desktop: desktop,
        inputDeviceId: effectiveInput,
      );
      final stream = await navigator.mediaDevices.getUserMedia({
        'audio': audioConstraints,
        'video': widget.mediaType == 'video'
            ? CallMediaPolicy.videoConstraints()
            : false,
      });
      if (_ended || !mounted) {
        for (final track in stream.getTracks()) {
          await track.stop();
        }
        await stream.dispose();
        return;
      }
      _localStream = stream;
      _micTrack = _localStream!.getAudioTracks().isNotEmpty
          ? _localStream!.getAudioTracks().first
          : null;
      _cameraTrack = _localStream!.getVideoTracks().isNotEmpty
          ? _localStream!.getVideoTracks().first
          : null;
      if (_localRenderer != null && widget.mediaType == 'video') {
        _localRenderer!.srcObject = _localStream;
      }
      debugPrint(
          '[conf] start conference=${widget.conference} mode=$_conferenceMode incoming=${widget.incoming}');
      if (_conferenceMode) {
        await _startConference();
      } else if (widget.incoming && widget.remoteActor != null) {
        _participants.add(widget.remoteActor!);
        await _signal('accept');
        // A lost accept leaves both peers waiting forever: keep re-announcing
        // it until the caller's offer arrives.
        _startSignalRetry('accept');
      } else {
        final inviteData = {
          'media': widget.mediaType,
          'title': widget.title,
        };
        await _signal('invite', data: inviteData);
        // Re-send the invite while ringing. The receiver deduplicates identical
        // invites, but a copy that was dropped as stale is stored on retry.
        _startSignalRetry('invite', data: inviteData);
      }
      if (_ended || !mounted) return;
      _durationTimer = Timer.periodic(const Duration(seconds: 1), (_) {
        if (mounted) setState(() {});
      });
      // Signals are pushed by the core SSE stream below; this timer is only a
      // safety net for a dropped event, not the primary delivery path.
      _scheduleSignalPoll();
      _streamSub = CoreEventStream(config: widget.appState.config!)
          .stream(kind: 'chat')
          .listen((ev) {
        if (ev.kind != 'chat') return;
        if ((ev.activityId ?? '') != widget.threadId) return;
        if (ev.activityType == 'call') _fetchSignals();
      }, onError: (_) {}, onDone: () {});
      _fetchSignals();
      if (mounted) setState(() => _connecting = true);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  /// Polling cadence used only when an SSE event is missed.
  ///
  /// Ringing and setup need a short interval because the user is waiting; once
  /// media is connected the call state changes rarely, so a slower cadence
  /// avoids waking the isolate every few hundred milliseconds.
  void _scheduleSignalPoll() {
    _signalTimer?.cancel();
    if (_ended || !mounted) return;
    final delay = _connected.isEmpty
        ? const Duration(seconds: 2)
        : const Duration(seconds: 5);
    _signalTimer = Timer(delay, () {
      if (_ended || !mounted) return;
      unawaited(_fetchSignals());
      _scheduleSignalPoll();
    });
  }

  void _startSignalRetry(String action, {Map<String, dynamic>? data}) {
    _retrySignal?.cancel();
    _retryData = data;
    _retryCount = 0;
    _retrySignal = Timer.periodic(const Duration(seconds: 3), (_) async {
      if (_ended || !mounted) {
        _retrySignal?.cancel();
        return;
      }
      _retryCount++;
      // 20 attempts cover a full minute of ringing without flooding the peer.
      if (_retryCount > 20) {
        _retrySignal?.cancel();
        // Nobody answered within a minute: leave so the peer can stop ringing.
        unawaited(_end());
        return;
      }
      await _signal(action, data: _retryData);
    });
  }

  void _cancelSignalRetry() {
    _retrySignal?.cancel();
    _retrySignal = null;
    _retryData = null;
    _retryCount = 0;
  }

  Future<void> _signal(
    String action, {
    String? to,
    Map<String, dynamic>? data,
  }) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      await CoreApi(config: cfg).sendChatCallSignal(
        threadId: widget.threadId,
        callId: _callId,
        action: action,
        to: to,
        data: data,
      );
      // A later retry can repair a transient delivery failure.
      if (mounted && !_ended && _error != null) setState(() => _error = null);
    } catch (e) {
      if (mounted && !_ended) setState(() => _error = e.toString());
    }
  }

  Future<void> _fetchSignals() async {
    final cfg = widget.appState.config;
    if (cfg == null || _fetching || _ended) return;
    _fetching = true;
    try {
      final items = await CoreApi(config: cfg).fetchChatCallSignals(
        threadId: widget.threadId,
        afterMs: _lastSignalMs,
        afterId: _lastSignalId,
      );
      for (final s in items) {
        // Advance the cursor for every signal, not only this call's: the
        // thread may carry other calls, and a stale cursor replays them.
        if (s.id > _lastSignalId) _lastSignalId = s.id;
        if (s.createdAtMs > _lastSignalMs) _lastSignalMs = s.createdAtMs;
        if (s.callId != _callId) continue;
        await _handleSignal(s);
      }
    } catch (_) {
    } finally {
      _fetching = false;
    }
  }

  Future<void> _handleSignal(ChatCallSignal s) async {
    final from = s.fromActor.trim();
    if (from.isEmpty || from == _selfActor) return;
    switch (s.action) {
      case 'invite':
        break;
      case 'accept':
        _cancelSignalRetry();
        final newlyAccepted = _participants.add(from);
        if (!widget.incoming && newlyAccepted) {
          // The caller creates the first offer. A two-person roster is empty,
          // so waiting for roster processing leaves both peers idle forever.
          await _createOffer(from);
          final roster = _participants.where((a) => a != from).toList();
          await _signal('roster', to: from, data: {
            'participants': roster,
            'media': widget.mediaType,
          });
        }
        break;
      case 'roster':
        _cancelSignalRetry();
        final raw = s.data['participants'];
        final list = raw is List
            ? raw.map((e) => e.toString()).where((e) => e.isNotEmpty).toList()
            : <String>[];
        for (final actor in list) {
          if (actor == _selfActor || _rosterDone.contains(actor)) continue;
          _rosterDone.add(actor);
          _participants.add(actor);
          await _createOffer(actor);
        }
        break;
      case 'offer':
        _cancelSignalRetry();
        await _handleOffer(s, from);
        break;
      case 'answer':
        final pc = _pcs[from];
        final sdp = s.data['sdp']?.toString();
        if (pc != null && sdp != null) {
          await pc.setRemoteDescription(
            RTCSessionDescription(sdp, s.data['type']?.toString() ?? 'answer'),
          );
          await _flushIce(from);
          if (mounted) setState(() {});
        }
        break;
      case 'ice':
        final pc = _pcs[from];
        final cand = s.data['candidate']?.toString();
        if (cand == null) return;
        final ice = RTCIceCandidate(
          cand,
          s.data['sdp_mid']?.toString(),
          (s.data['sdp_mline_index'] as num?)?.toInt(),
        );
        if (pc == null || await pc.getRemoteDescription() == null) {
          _pendingIce.putIfAbsent(from, () => []).add(ice);
        } else {
          await pc.addCandidate(ice);
        }
        break;
      case 'decline':
        _cancelSignalRetry();
        _participants.remove(from);
        _connected.remove(from);
        await _closePeer(from);
        _scheduleSignalPoll();
        if (mounted) setState(() {});
        if (!widget.isGroup && _participants.isEmpty) _end(notify: false);
        break;
      case 'leave':
        _cancelSignalRetry();
        _participants.remove(from);
        _connected.remove(from);
        await _closePeer(from);
        _scheduleSignalPoll();
        if (mounted) setState(() {});
        if (_participants.isEmpty) _end(notify: false);
        break;
      case 'screen':
        if (mounted) setState(() {});
        break;
    }
  }

  Future<List<Map<String, dynamic>>>? _communityIce;

  /// True when this call uses the SFU instead of a full mesh.
  /// Conference mode is decided by the caller: only the device that starts a
  /// group call may promote it to an SFU room, while a callee follows the
  /// invite (a mesh group call must not be turned into a conference by a flag
  /// that happens to be enabled on the receiving device).
  bool get _conferenceMode =>
      widget.conference ||
      (!widget.incoming &&
          widget.isGroup &&
          (widget.appState.config?.conferenceEnable ?? false));

  /// ICE servers for a call peer connection, including the relay TURN pool.
  Future<List<Map<String, dynamic>>> _iceServers() async {
    final cfg = widget.appState.config;
    final iceUrls = cfg?.webrtcIceUrls ?? const <String>[];
    // The relay host also serves coturn. Passing it makes configured TURN
    // credentials effective even when the user never typed a turn: URL.
    final relayHost =
        cfg == null ? null : callRelayHost(cfg.relayWs, cfg.publicBaseUrl);
    final servers = [
      ...buildCallIceServers(
        iceUrls,
        username: cfg?.webrtcIceUsername,
        credential: cfg?.webrtcIceCredential,
        relayHost: relayHost,
      )
    ];
    if (cfg != null) {
      _communityIce ??= RelayCapabilities.turnPool(cfg);
      final pool = await _communityIce!;
      final known = servers
          .map((server) => server['urls']?.toString() ?? '')
          .where((url) => url.isNotEmpty)
          .toSet();
      for (final server in pool) {
        final url = server['urls']?.toString() ?? '';
        if (url.isEmpty || known.contains(url)) continue;
        servers.add(server);
        known.add(url);
      }
    }
    return servers;
  }

  Future<RTCPeerConnection> _peer(String actor) async {
    final existing = _pcs[actor];
    if (existing != null) return existing;
    final servers = await _iceServers();
    if (_ended || !mounted) throw StateError('call ended during ICE setup');
    final pc = await createPeerConnection({
      'iceServers': servers,
      'sdpSemantics': 'unified-plan',
    });
    if (_ended || !mounted) {
      await pc.close();
      throw StateError('call ended during connection setup');
    }
    _pcs[actor] = pc;
    _mediaStatsTimer ??= Timer.periodic(const Duration(seconds: 5), (_) {
      _logMediaStats();
    });
    _armConnectWatchdog();
    pc.onIceCandidate = (candidate) {
      if (candidate.candidate == null) return;
      _signal('ice', to: actor, data: {
        'candidate': candidate.candidate,
        'sdp_mid': candidate.sdpMid,
        'sdp_mline_index': candidate.sdpMLineIndex,
      });
    };
    pc.onTrack = (event) async {
      if (event.track.kind != 'video') return;
      // A track attached later with replaceTrack on a reserved transceiver can
      // arrive without a MediaStream; wrap it so the remote view still works.
      MediaStream stream;
      if (event.streams.isNotEmpty) {
        stream = event.streams.first;
      } else {
        stream = await createLocalMediaStream('remote-$actor');
        await stream.addTrack(event.track);
      }
      await _ensureRenderer(actor, stream);
    };
    pc.onConnectionState = (state) {
      if (state == RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
        _connected.add(actor);
        _connecting = false;
        _error = null;
        _iceRestarts.remove(actor);
        _connectWatchdog?.cancel();
        _startedAt ??= DateTime.now();
        _mediaStatsTimer ??= Timer.periodic(const Duration(seconds: 5), (_) {
          _logMediaStats();
        });
      } else if (state == RTCPeerConnectionState.RTCPeerConnectionStateFailed) {
        _connected.remove(actor);
        _connecting = false;
        // A failed candidate pair can be repaired by a fresh ICE generation;
        // only surface the network error after the automatic retries.
        unawaited(_restartIce(actor));
      } else if (state == RTCPeerConnectionState.RTCPeerConnectionStateClosed) {
        _connected.remove(actor);
        _connecting = false;
      }
      // A connected call can slow the safety-net poll down.
      _scheduleSignalPoll();
      if (mounted) setState(() {});
    };
    if (_localStream != null) {
      for (final track in _localStream!.getTracks()) {
        final sender = await pc.addTrack(track, _localStream!);
        if (track.kind == 'video') {
          _videoSenders[actor] = sender;
          await CallMediaPolicy.tuneSender(sender,
              video: true, group: widget.isGroup);
        }
        if (track.kind == 'audio') {
          _audioSenders[actor] = sender;
          await CallMediaPolicy.tuneSender(sender,
              video: false, group: widget.isGroup);
        }
      }
      // Opus first on the audio transceiver, before the first offer.
      await CallMediaPolicy.preferAudioCodec(pc);
    }
    // Reserve the screen-sharing m-lines now, before the first offer. Adding
    // tracks after negotiation appends new m-lines, and libwebrtc rejects the
    // re-offer when their order does not match the previous offer/answer.
    // Sharing later only swaps tracks on these senders, so the media sections
    // stay identical and no renegotiation is needed. Both peers reserve them,
    // so the offer and the answer carry the same sections in the same order.
    // A bridge without transceiver support keeps the addTrack fallback below.
    if (_cameraTrack == null) {
      try {
        final videoTx = await pc.addTransceiver(
          kind: RTCRtpMediaType.RTCRtpMediaTypeVideo,
          init: RTCRtpTransceiverInit(
            direction: TransceiverDirection.SendRecv,
          ),
        );
        _screenVideoSenders[actor] = videoTx.sender;
      } catch (e) {
        debugPrint('[call] no reserved video transceiver: $e');
      }
    }
    try {
      final audioTx = await pc.addTransceiver(
        kind: RTCRtpMediaType.RTCRtpMediaTypeAudio,
        init: RTCRtpTransceiverInit(
          direction: TransceiverDirection.SendRecv,
        ),
      );
      _screenAudioSenders[actor] = audioTx.sender;
    } catch (e) {
      debugPrint('[call] no reserved audio transceiver: $e');
    }
    return pc;
  }

  void _armConnectWatchdog() {
    _connectWatchdog?.cancel();
    _connectWatchdog = Timer(const Duration(seconds: 25), () {
      if (_ended || !mounted) return;
      final pending =
          _pcs.keys.where((actor) => !_connected.contains(actor)).toList();
      if (pending.isEmpty) return;
      var retried = false;
      for (final actor in pending) {
        final attempts = _iceRestarts[actor] ?? 0;
        if (attempts < _maxIceRestarts) {
          unawaited(_restartIce(actor));
          retried = true;
        }
      }
      if (!retried) setState(() => _error = context.l10n.networkErrorTitle);
    });
  }

  final Set<String> _restarting = {};

  /// Starts a fresh ICE generation for one peer.
  ///
  /// Media that never flows after signaling completed is almost always a
  /// failed candidate pair (symmetric NAT, VPN, UDP blocked). A new offer with
  /// fresh credentials and relayed candidates repairs it without a new call.
  Future<void> _restartIce(String actor) async {
    if (_ended || !mounted || _restarting.contains(actor)) return;
    final attempts = _iceRestarts[actor] ?? 0;
    if (attempts >= _maxIceRestarts) {
      if (mounted) setState(() => _error = context.l10n.networkErrorTitle);
      return;
    }
    _iceRestarts[actor] = attempts + 1;
    _restarting.add(actor);
    try {
      await _createOffer(actor, iceRestart: true);
    } catch (_) {
      // The watchdog makes one more attempt before reporting the failure.
    } finally {
      _restarting.remove(actor);
    }
    if (!_ended && mounted && !_connected.contains(actor)) {
      _armConnectWatchdog();
    }
  }

  /// Manual retry from the error banner.
  Future<void> _retryConnection() async {
    if (_ended || !mounted) return;
    setState(() {
      _error = null;
      _iceRestarts.clear();
    });
    final actors = _pcs.keys.toList();
    if (actors.isEmpty) {
      if (widget.incoming && widget.remoteActor != null) {
        await _signal('accept');
      } else {
        await _signal('invite', data: {
          'media': widget.mediaType,
          'title': widget.title,
        });
      }
      return;
    }
    for (final actor in actors) {
      await _restartIce(actor);
    }
  }

  Future<void> _logMediaStats() async {
    if (_collectingMediaStats || _ended) return;
    _collectingMediaStats = true;
    try {
      for (final entry in _pcs.entries.toList()) {
        final reports = await entry.value.getStats();
        var sent = 0;
        var received = 0;
        for (final report in reports) {
          if (report.type == 'outbound-rtp') {
            sent += (report.values['bytesSent'] as num?)?.toInt() ?? 0;
          } else if (report.type == 'inbound-rtp') {
            received += (report.values['bytesReceived'] as num?)?.toInt() ?? 0;
          }
        }
        debugPrint('Fedi3 call media: ${jsonEncode({
              'call_id': _callId,
              'peer': _actorName(entry.key),
              'connected': _connected.contains(entry.key),
              'connection_state': entry.value.connectionState?.name,
              'ice_state': entry.value.iceConnectionState?.name,
              'gathering_state': entry.value.iceGatheringState?.name,
              'ice_restarts': _iceRestarts[entry.key] ?? 0,
              'local_candidates': reports
                  .where((r) => r.type == 'local-candidate')
                  .map((r) => {
                        'type': r.values['candidateType'],
                        'protocol': r.values['protocol'],
                        'address': r.values['address'],
                        'port': r.values['port'],
                      })
                  .toList(),
              'selected_pair': reports
                  .where((r) =>
                      r.type == 'candidate-pair' &&
                      (r.values['nominated'] == true ||
                          r.values['state'] == 'succeeded'))
                  .map((r) => {
                        'state': r.values['state'],
                        'nominated': r.values['nominated'],
                        'requests_sent': r.values['requestsSent'],
                        'responses_received': r.values['responsesReceived'],
                      })
                  .toList(),
              'candidate_pairs': reports
                  .where((r) => r.type == 'candidate-pair')
                  .take(8)
                  .map((r) => {
                        'state': r.values['state'],
                        'nominated': r.values['nominated'],
                        'requests_sent': r.values['requestsSent'],
                        'responses_received': r.values['responsesReceived'],
                      })
                  .toList(),
              'rtp_bytes_sent': sent,
              'rtp_bytes_received': received,
            })}');
      }
    } catch (_) {
      // A peer may close while its final statistics are being collected.
    } finally {
      _collectingMediaStats = false;
    }
  }

  Future<void> _ensureRenderer(String actor, MediaStream stream) async {
    var renderer = _remoteRenderers[actor];
    if (renderer == null) {
      renderer = RTCVideoRenderer();
      await renderer.initialize();
      if (_ended || !mounted) {
        await renderer.dispose();
        return;
      }
      _remoteRenderers[actor] = renderer;
    }
    renderer.srcObject = stream;
    if (mounted) setState(() {});
  }

  Future<void> _createOffer(String actor, {bool iceRestart = false}) async {
    final pc = await _peer(actor);
    if (iceRestart) {
      try {
        await pc.restartIce();
      } catch (_) {
        // Older native builds can reject restartIce; createOffer still runs.
      }
    }
    final offer = await pc.createOffer(iceRestart
        ? <String, dynamic>{'iceRestart': true}
        : <String, dynamic>{});
    await pc.setLocalDescription(offer);
    final local = await _settledLocalDescription(pc, offer);
    await _signal('offer', to: actor, data: {
      'sdp': local.sdp,
      'type': local.type,
    });
  }

  /// Waits for ICE gathering and returns the local description with the
  /// gathered candidates embedded in its SDP.
  ///
  /// Chat signaling is asynchronous and may queue or drop individual messages.
  /// Trickle candidates alone leave a call stuck when one message is lost, so
  /// the offer/answer carries every candidate gathered within a short window.
  /// Gathering continues afterwards and trickle still sends the rest.
  Future<RTCSessionDescription> _settledLocalDescription(
    RTCPeerConnection pc,
    RTCSessionDescription fallback,
  ) async {
    // Iteration-bounded so widget tests that advance a fake clock still reach
    // the timeout; 25 * 100 ms caps the wait at 2.5 s in real time too.
    for (var i = 0; i < 25; i++) {
      if (pc.iceGatheringState ==
          RTCIceGatheringState.RTCIceGatheringStateComplete) {
        break;
      }
      await Future<void>.delayed(const Duration(milliseconds: 100));
      if (_ended || !mounted) break;
    }
    try {
      final local = await pc.getLocalDescription();
      if (local != null && (local.sdp ?? '').isNotEmpty) return local;
    } catch (_) {
      // Keep the original description when the bridge cannot read it back.
    }
    return fallback;
  }

  Future<void> _handleOffer(ChatCallSignal s, String from) async {
    final pc = await _peer(from);
    final sdp = s.data['sdp']?.toString();
    if (sdp == null) return;
    await pc.setRemoteDescription(
      RTCSessionDescription(sdp, s.data['type']?.toString() ?? 'offer'),
    );
    await _flushIce(from);
    final answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    final local = await _settledLocalDescription(pc, answer);
    await _signal('answer', to: from, data: {
      'sdp': local.sdp,
      'type': local.type,
    });
    _participants.add(from);
    if (mounted) setState(() {});
  }

  Future<void> _flushIce(String actor) async {
    final queued = _pendingIce.remove(actor);
    if (queued == null) return;
    final pc = _pcs[actor];
    if (pc == null) return;
    for (final c in queued) {
      await pc.addCandidate(c);
    }
  }

  Future<void> _closePeer(String actor) async {
    final pc = _pcs.remove(actor);
    if (pc != null) {
      // Detach the senders before closing: an audio sender still attached to a
      // live connection keeps WebRTC's audio device recording after the call,
      // which costs CPU and holds the microphone.
      final senders = <RTCRtpSender>[];
      for (final map in [
        _audioSenders,
        _videoSenders,
        _screenAudioSenders,
        _screenVideoSenders,
      ]) {
        final sender = map.remove(actor);
        if (sender != null) senders.add(sender);
      }
      for (final sender in senders) {
        try {
          await pc.removeTrack(sender);
        } catch (_) {
          // A sender can already be gone when the connection failed early.
        }
      }
      await pc.close();
      // Dispose releases the native peer connection; without it the shared
      // audio device keeps its playout thread running after the call.
      await pc.dispose();
    }
    final renderer = _remoteRenderers.remove(actor);
    renderer?.dispose();
  }

  void _toggleMic() {
    _micOn = !_micOn;
    _micTrack?.enabled = _micOn;
    setState(() {});
  }

  void _toggleCamera() {
    _cameraOn = !_cameraOn;
    _cameraTrack?.enabled = _cameraOn;
    setState(() {});
  }

  /// Switches between the front and back camera on mobile devices.
  ///
  /// The desktop plugin returns NotImplemented for this call, so the button is
  /// only shown on Android and iOS.
  Future<void> _switchCamera() async {
    final track = _cameraTrack;
    if (track == null) return;
    try {
      // Android returns the new facing direction, not a success flag: false
      // means the rear camera is active. Native failures raise an exception.
      final frontFacing = await Helper.switchCamera(track);
      if (!mounted) return;
      setState(() => _frontCamera = frontFacing);
    } catch (e) {
      if (mounted) setState(() => _error = context.l10n.callSwitchCameraFailed);
    }
  }

  Future<void> _toggleScreenShare() async {
    // Portal consent is asynchronous. Ignore repeated taps until the current
    // request completes rather than opening concurrent capture sessions.
    if (_screenShareBusy || _ended) return;
    _screenShareBusy = true;
    try {
      if (_screenSharing) {
        await _stopScreenShare();
      } else {
        await _startScreenShare();
      }
    } finally {
      _screenShareBusy = false;
    }
  }

  Future<void> _startScreenShare() async {
    try {
      // Android needs the mediaProjection foreground service before the
      // projection is created, otherwise getDisplayMedia kills the process.
      if (!await ScreenShareService.prepare()) return;
      final stream = await navigator.mediaDevices.getDisplayMedia({
        'video': true,
        'audio': true,
      });
      if (_ended || !mounted) {
        for (final track in stream.getTracks()) {
          await track.stop();
        }
        await stream.dispose();
        return;
      }
      _screenStream = stream;
      final video = stream.getVideoTracks().isNotEmpty
          ? stream.getVideoTracks().first
          : null;
      final audio = stream.getAudioTracks().isNotEmpty
          ? stream.getAudioTracks().first
          : null;
      final renegotiate = <String>{};
      for (final entry in _pcs.entries) {
        final actor = entry.key;
        final pc = entry.value;
        if (video != null) {
          // A video call already owns a camera sender; an audio call uses the
          // video transceiver reserved before the first offer.
          final sender = _videoSenders[actor] ?? _screenVideoSenders[actor];
          if (sender != null) {
            await sender.replaceTrack(video);
            await CallMediaPolicy.tuneSender(sender,
                video: true, group: widget.isGroup, screenShare: true);
          } else {
            // Peer created before the reserved transceivers: append the track
            // and renegotiate once.
            final addedSender = await pc.addTrack(video, stream);
            _screenVideoSenders[actor] = addedSender;
            await CallMediaPolicy.tuneSender(addedSender,
                video: true, group: widget.isGroup, screenShare: true);
            renegotiate.add(actor);
          }
        }
        if (audio != null) {
          // Keep the microphone: the far end must hear the operator and the
          // PC sounds together. Replacing the mic sender would silence the
          // microphone for the whole screen share.
          var sender = _screenAudioSenders[actor];
          if (sender == null) {
            sender = await pc.addTrack(audio, stream);
            _screenAudioSenders[actor] = sender;
            renegotiate.add(actor);
          }
          await sender.replaceTrack(audio);
          await CallMediaPolicy.tuneSender(sender,
              video: false, group: widget.isGroup);
        }
      }
      for (final actor in renegotiate) {
        await _createOffer(actor);
      }
      final conferenceSender = _conferenceVideoSender;
      if (_conferenceMode && conferenceSender != null && video != null) {
        // The conference upload is a single sender towards the host: swapping
        // its track streams the screen to every participant without a
        // renegotiation, and the host's SFU forwards it as usual.
        await conferenceSender.replaceTrack(video);
        await CallMediaPolicy.tuneSender(conferenceSender,
            video: true, group: false, screenShare: true);
      }
      if (audio != null) {
        await _preferSeparateCallOutput();
      }
      _screenSharing = true;
      if (_localRenderer != null) _localRenderer!.srcObject = stream;
      await _signal('screen', data: {'enabled': true});
      if (mounted) setState(() {});
    } catch (e) {
      // Screen sharing is optional: a cancelled system dialog or a missing
      // permission must not turn the call into an error state.
      await ScreenShareService.stop();
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(e.toString())),
        );
      }
    }
  }

  /// Moves the call playout away from the sink captured as system audio.
  ///
  /// The Linux loopback captures the default sink, so a call playing on that
  /// sink is echoed back to the far end. When the operator did not choose an
  /// output explicitly, route the call to another device for the duration of
  /// the share and restore it afterwards.
  Future<void> _preferSeparateCallOutput() async {
    if (defaultTargetPlatform != TargetPlatform.linux) return;
    final selected = widget.appState.prefs.audioOutputDeviceId;
    final defaultId = await AudioDevices.defaultOutputId();
    if (defaultId == null) return;
    if (selected.isNotEmpty && selected != defaultId) return;
    final devices = await AudioDevices.outputs();
    AudioDeviceOption? headset;
    AudioDeviceOption? fallback;
    for (final device in devices) {
      if (device.id == defaultId) continue;
      final label = device.label.toLowerCase();
      // The ADM lists the default device twice ("default: <name>" and
      // "<name>"); the alias points at the captured sink, so skip it.
      if (label.startsWith('default:')) continue;
      final isHeadset = label.contains('headset') ||
          label.contains('headphone') ||
          label.contains('cuffie') ||
          label.contains('auricolari') ||
          label.contains('earbud');
      if (isHeadset) {
        headset = device;
        break;
      }
      if (fallback == null &&
          !label.contains('hdmi') &&
          !label.contains('digital')) {
        fallback = device;
      }
    }
    final target = headset ?? fallback;
    if (target == null) return;
    try {
      await Helper.selectAudioOutput(target.id);
      _screenShareOutputBackup = selected;
      _screenShareOutputChanged = true;
    } catch (_) {
      // Keep the default when the alternative cannot be selected.
    }
  }

  Future<void> _restoreCallOutput() async {
    if (!_screenShareOutputChanged) return;
    _screenShareOutputChanged = false;
    final backup = _screenShareOutputBackup;
    _screenShareOutputBackup = null;
    try {
      final restore = backup != null && backup.isNotEmpty
          ? backup
          : await AudioDevices.defaultOutputId();
      if (restore != null) await Helper.selectAudioOutput(restore);
    } catch (_) {
      // The saved device may have been unplugged during the share.
    }
  }

  Future<void> _stopScreenShare() async {
    final stream = _screenStream;
    _screenStream = null;
    final conferenceSender = _conferenceVideoSender;
    if (_conferenceMode && conferenceSender != null && _cameraTrack != null) {
      // Hand the camera back to the conference sender so the participants keep
      // seeing the operator instead of a frozen screen frame.
      await conferenceSender.replaceTrack(_cameraTrack);
      await CallMediaPolicy.tuneSender(conferenceSender,
          video: true, group: false);
    }
    for (final entry in _pcs.entries) {
      final actor = entry.key;
      final cameraSender = _videoSenders[actor];
      final micSender = _audioSenders[actor];
      if (cameraSender != null) {
        // Video call: hand the camera back to the sender that shared the
        // screen. Back to the camera profile: full 1:1 bitrate, 30 fps.
        await cameraSender.replaceTrack(_cameraTrack);
        if (_cameraTrack != null) {
          await CallMediaPolicy.tuneSender(cameraSender,
              video: true, group: widget.isGroup);
        }
      } else {
        // Audio call: drop the screen track from the reserved transceiver.
        // Detaching keeps the m-line, so no renegotiation is needed.
        final screenVideo = _screenVideoSenders[actor];
        if (screenVideo != null) await screenVideo.replaceTrack(null);
      }
      final screenAudio = _screenAudioSenders[actor];
      if (screenAudio != null) await screenAudio.replaceTrack(null);
      if (_micTrack != null && micSender != null) {
        await micSender.replaceTrack(_micTrack);
      }
    }
    stream?.getTracks().forEach((t) => t.stop());
    await ScreenShareService.stop();
    await _restoreCallOutput();
    _screenSharing = false;
    if (_localRenderer != null && _localStream != null) {
      _localRenderer!.srcObject = _localStream;
    }
    await _signal('screen', data: {'enabled': false});
    if (mounted) setState(() {});
  }

  Future<void> _end({bool notify = true}) async {
    if (_ended) return;
    _ended = true;
    _signalTimer?.cancel();
    _retrySignal?.cancel();
    _durationTimer?.cancel();
    _mediaStatsTimer?.cancel();
    _connectWatchdog?.cancel();
    // Stop capture immediately, even when signaling is offline or queued.
    if (notify) {
      if (_conferenceMode) {
        final cfg = widget.appState.config;
        if (cfg != null) {
          unawaited(CoreApi(config: cfg).leaveConference().catchError((_) {}));
        }
      } else {
        unawaited(_signal('leave'));
      }
    }
    _conferencePollTimer?.cancel();
    final conferencePc = _conferencePc;
    _conferencePc = null;
    _conferenceVideoSender = null;
    if (conferencePc != null) {
      // Release the native connection as well as stopping its transports.
      // The observed FD_SETSIZE abort still needs independent diagnosis.
      unawaited(_disposeConferencePeer(conferencePc));
    }
    for (final renderer in _remoteRenderers.values) {
      renderer.dispose();
    }
    _remoteRenderers.clear();
    final peers = _pcs.keys.toList();
    _localStream?.getTracks().forEach((t) => t.stop());
    _screenStream?.getTracks().forEach((t) => t.stop());
    // The foreground service must not outlive the share, or Android keeps
    // showing the "Sharing your screen" notification after the call ends.
    unawaited(ScreenShareService.stop());
    if (mounted) Navigator.of(context).pop();
    // Closing a peer connection can block when it never connected, so the
    // screen must not wait for it.
    for (final actor in peers) {
      unawaited(_closePeer(actor)
          .timeout(const Duration(seconds: 3), onTimeout: () {}));
    }
  }

  String _actorName(String actor) {
    final uri = Uri.tryParse(actor);
    if (uri == null) return actor;
    for (final seg in uri.pathSegments.reversed) {
      if (seg.isNotEmpty) return seg;
    }
    return actor;
  }

  String _durationLabel() {
    final start = _startedAt;
    if (start == null) return '00:00';
    final d = DateTime.now().difference(start);
    final m = d.inMinutes.toString().padLeft(2, '0');
    final s = (d.inSeconds % 60).toString().padLeft(2, '0');
    return '$m:$s';
  }

  Widget _remoteTile(String actor) {
    final renderer = _remoteRenderers[actor];
    return Container(
      decoration: BoxDecoration(
        color: const Color(UiTokens.darkSurface),
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        border: Border.all(color: const Color(UiTokens.darkBorder)),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (renderer != null)
            ValueListenableBuilder<RTCVideoValue>(
              valueListenable: renderer,
              builder: (context, value, _) {
                final width = value.width;
                final height = value.height;
                if (width <= 0 || height <= 0) {
                  return RTCVideoView(renderer,
                      objectFit:
                          RTCVideoViewObjectFit.RTCVideoViewObjectFitContain);
                }
                // Size the tile to the camera frame so a portrait phone feed
                // is not cropped to a landscape slot.
                return Center(
                  child: AspectRatio(
                    aspectRatio: width / height,
                    child: RTCVideoView(renderer,
                        objectFit:
                            RTCVideoViewObjectFit.RTCVideoViewObjectFitContain),
                  ),
                );
              },
            )
          else
            Center(
              child: CircleAvatar(
                radius: 28,
                backgroundColor:
                    Theme.of(context).colorScheme.primary.withAlpha(35),
                child: Text(
                  _actorName(actor).characters.first.toUpperCase(),
                  style: TextStyle(
                    color: Theme.of(context).colorScheme.primary,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ),
            ),
          Positioned(
            left: 8,
            bottom: 6,
            child: Text(
              _actorName(actor),
              style: const TextStyle(fontSize: 11, color: Colors.white70),
            ),
          ),
        ],
      ),
    );
  }

  Widget _controls() {
    return Container(
      padding: const EdgeInsets.fromLTRB(16, 10, 16, 16),
      decoration: BoxDecoration(
        color: const Color(UiTokens.darkSurface),
        borderRadius: const BorderRadius.vertical(
          top: Radius.circular(UiTokens.radiusCard),
        ),
        border: Border.all(color: const Color(UiTokens.darkBorder)),
      ),
      child: Wrap(
        alignment: WrapAlignment.spaceEvenly,
        spacing: 20,
        runSpacing: 12,
        children: [
          _controlButton(
            icon: _micOn ? Icons.mic_rounded : Icons.mic_off_rounded,
            label: _micOn ? context.l10n.callMute : context.l10n.callUnmute,
            active: _micOn,
            onTap: _toggleMic,
          ),
          if (widget.mediaType == 'video')
            _controlButton(
              icon: _cameraOn
                  ? Icons.videocam_rounded
                  : Icons.videocam_off_rounded,
              label: context.l10n.callCamera,
              active: _cameraOn,
              onTap: _toggleCamera,
            ),
          if (widget.mediaType == 'video' &&
              (defaultTargetPlatform == TargetPlatform.android ||
                  defaultTargetPlatform == TargetPlatform.iOS))
            _controlButton(
              icon: Icons.cameraswitch_rounded,
              label: context.l10n.callSwitchCamera,
              active: true,
              onTap: _switchCamera,
            ),
          // Screen sharing works on desktop and Android. Android needs the
          // mediaProjection foreground service, which _startScreenShare arms
          // before getDisplayMedia; iOS keeps the plugin's ReplayKit path.
          _controlButton(
            icon: Icons.screen_share_rounded,
            label: context.l10n.callScreenShare,
            active: _screenSharing,
            onTap: _toggleScreenShare,
          ),
          _controlButton(
            icon: Icons.call_end_rounded,
            label: context.l10n.callEnd,
            danger: true,
            onTap: _end,
          ),
        ],
      ),
    );
  }

  Widget _controlButton({
    required IconData icon,
    required String label,
    required VoidCallback onTap,
    bool active = true,
    bool danger = false,
  }) {
    final color = danger
        ? const Color(0xFFFF5A6E)
        : (active
            ? Theme.of(context).colorScheme.primary
            : Theme.of(context).colorScheme.onSurfaceVariant);
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        InkWell(
          borderRadius: BorderRadius.circular(UiTokens.radiusPill),
          onTap: onTap,
          child: Container(
            width: 46,
            height: 46,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: color.withAlpha(30),
              border: Border.all(color: color.withAlpha(90)),
            ),
            child: Icon(icon, color: color, size: 22),
          ),
        ),
        const SizedBox(height: 4),
        Text(label,
            style: const TextStyle(fontSize: 10, color: Colors.white70)),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final actors = _participants.toList()..sort();
    return Scaffold(
      backgroundColor: const Color(UiTokens.darkBg),
      appBar: AppBar(
        backgroundColor: const Color(UiTokens.darkBg),
        title: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(widget.title, maxLines: 1, overflow: TextOverflow.ellipsis),
            Text(
              _conferenceMode && _conferenceRole.isNotEmpty
                  ? '${_participants.length + 1} · ${_durationLabel()}'
                  : _connected.isNotEmpty
                      ? '${_connected.length + 1} · ${_durationLabel()}'
                      : _pcs.isNotEmpty
                          ? context.l10n.callConnecting
                          : (_connecting
                              ? context.l10n.callWaiting
                              : context.l10n.callNoAnswer),
              style: const TextStyle(fontSize: 11, color: Colors.white54),
            ),
            if (_conferenceMode && _conferenceRole.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(Icons.hub_rounded,
                        size: 12, color: Colors.amberAccent),
                    const SizedBox(width: 4),
                    Flexible(
                      child: Text(
                        context.l10n.conferenceBadge,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                            fontSize: 10, color: Colors.amberAccent),
                      ),
                    ),
                  ],
                ),
              ),
          ],
        ),
        actions: [
          IconButton(
            tooltip: context.l10n.statsTitle,
            isSelected: _statsVisible,
            onPressed: () => setState(() => _statsVisible = !_statsVisible),
            icon: const Icon(Icons.query_stats_rounded),
          ),
          IconButton(
            tooltip: context.l10n.callEnd,
            onPressed: _end,
            icon: const Icon(Icons.call_end_rounded),
          ),
        ],
      ),
      body: Column(
        children: [
          if (_statsVisible)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
              child: Align(
                alignment: Alignment.centerLeft,
                // Same panel as the video player and the live: what this
                // device receives, the route (direct, NAT or TURN) and RTT.
                child: MediaStatsPanel(
                  read: () => _statsCollector.collect(_pcs.values.toList()),
                ),
              ),
            ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.all(12),
              child: Row(
                children: [
                  Expanded(
                    child: Text(_error!,
                        style: const TextStyle(color: Colors.redAccent)),
                  ),
                  TextButton.icon(
                    onPressed: _retryConnection,
                    icon: const Icon(Icons.refresh_rounded, size: 18),
                    label: Text(context.l10n.networkErrorRetry),
                  ),
                ],
              ),
            ),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: actors.isEmpty
                  ? Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          CircleAvatar(
                            radius: 46,
                            backgroundColor: Theme.of(context)
                                .colorScheme
                                .primary
                                .withAlpha(35),
                            child: Icon(
                              widget.mediaType == 'video'
                                  ? Icons.videocam_rounded
                                  : Icons.call_rounded,
                              color: Theme.of(context).colorScheme.primary,
                              size: 34,
                            ),
                          ),
                          const SizedBox(height: 12),
                          Text(
                            _pcs.isNotEmpty || _connecting
                                ? context.l10n.callConnecting
                                : context.l10n.callNoAnswer,
                            style: const TextStyle(color: Colors.white70),
                          ),
                        ],
                      ),
                    )
                  : actors.length == 1
                      ? _remoteTile(actors.first)
                      : GridView.count(
                          crossAxisCount: 2,
                          mainAxisSpacing: 8,
                          crossAxisSpacing: 8,
                          childAspectRatio: 16 / 10,
                          children: actors.map(_remoteTile).toList(),
                        ),
            ),
          ),
          if ((widget.mediaType == 'video' || _screenSharing) &&
              _localStream != null)
            Align(
              alignment: Alignment.centerRight,
              child: Padding(
                padding: const EdgeInsets.only(right: 16, bottom: 4),
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(12),
                  child: SizedBox(
                    width: 110,
                    height: 74,
                    child: _localRenderer != null
                        ? RTCVideoView(_localRenderer!,
                            mirror: _frontCamera,
                            objectFit: RTCVideoViewObjectFit
                                .RTCVideoViewObjectFitContain)
                        : const SizedBox.shrink(),
                  ),
                ),
              ),
            ),
          SafeArea(top: false, child: _controls()),
        ],
      ),
    );
  }
}
