/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../core/core_api.dart';
import '../../model/chat_models.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../busy_activity.dart';
import '../call_activity_marker.dart';
import '../call_ice_config.dart';
import '../core_event_stream.dart';
import '../relay_capabilities.dart';
import '../sound_service.dart';
import '../voice/voice_player.dart';
import 'call_media.dart';
import 'call_platform.dart';
import 'call_quality.dart';
import 'call_transport.dart';
import 'conference_transport.dart';
import 'mesh_transport.dart';

enum CallPhase {
  /// The microphone is being opened.
  preparing,

  /// Nobody has answered yet.
  ringing,
  connecting,
  connected,

  /// The network was lost; the call repairs itself.
  reconnecting,
  ended,
}

enum CallEnd { hungUp, declined, busy, noAnswer, lost, failed }

/// Somebody else in the call.
class CallParticipant {
  CallParticipant(this.actor);

  final String actor;
  RTCVideoRenderer? renderer;
  bool connected = false;

  /// What the other side says about itself; null for clients before 0.12.13,
  /// which do not say it.
  bool? mic;
  bool? camera;
  bool screen = false;

  bool speaking = false;
  bool weak = false;

  bool get muted => mic == false;

  void apply(Map<String, dynamic> state) {
    mic = state['mic'] as bool?;
    camera = state['camera'] as bool?;
    screen = state['screen'] == true;
  }

  /// False when the picture would be black or the last one of a camera that
  /// was turned off.
  bool get showsVideo =>
      renderer != null &&
      renderer!.value.width > 0 &&
      (camera == null || camera! || screen);

  String get name {
    final path = Uri.tryParse(actor)?.pathSegments ?? const [];
    return path.lastWhere((part) => part.isNotEmpty, orElse: () => actor);
  }
}

/// A call from the first ring to the end.
///
/// It lives outside of the call screen, so that the call goes on while the user
/// reads a chat. There is one at a time: [current].
class CallSession extends ChangeNotifier {
  CallSession({
    required this.appState,
    required this.threadId,
    required this.title,
    required this.mediaType,
    this.isGroup = false,
    this.incoming = false,
    this.remoteActor,
    String? callId,
    String? conferenceRoomId,
    bool conference = false,
  })  : _config = appState.config!,
        _roomToJoin = conferenceRoomId,
        // Only the device that starts a group call may make it a conference;
        // who is called follows the invitation.
        isConference = conference ||
            (!incoming && isGroup && appState.config!.conferenceEnable),
        callId = (callId ?? '').isNotEmpty
            ? callId!
            : 'call-${DateTime.now().microsecondsSinceEpoch}-'
                '${Random.secure().nextInt(1 << 32)}' {
    media = CallMedia(appState.prefs);
    self = '${_config.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}'
        '/users/${_config.username}';
  }

  /// The call in progress on this device.
  static final ValueNotifier<CallSession?> current = ValueNotifier(null);

  final AppState appState;
  final String threadId;
  final String title;

  /// `audio` or `video`: how the call was started.
  final String mediaType;
  final bool isGroup;
  bool incoming;
  final bool isConference;

  /// Who called, for an incoming call.
  String? remoteActor;
  final String? _roomToJoin;
  final CoreConfig _config;
  String callId;
  late final CallMedia media;
  late final String self;

  CallPhase phase = CallPhase.preparing;
  CallEnd? end;

  /// Technical reason of a call that could not start.
  String? failure;
  DateTime? startedAt;
  final Map<String, CallParticipant> _participants = {};
  final Map<String, Map<String, dynamic>> _states = {};

  CallTransport? _transport;
  MeshTransport? get _mesh => switch (_transport) {
        final MeshTransport mesh => mesh,
        _ => null,
      };
  StreamSubscription<CoreEvent>? _events;
  Timer? _poll;
  Timer? _ring;
  Timer? _activity;
  Timer? _quality;
  Timer? _announce;
  int _rings = 0;

  /// The others may know about this call, so they have to learn that it ended.
  bool _announced = false;
  bool _fetching = false;
  bool _fetchAgain = false;

  /// Signals that came before the screen opened belong to the call too, such
  /// as the caller giving up.
  final int _afterMs = DateTime.now().millisecondsSinceEpoch - 60000;
  int _afterId = 0;

  late final CoreApi _api = CoreApi(config: _config);
  final CallQuality _meter = CallQuality();

  /// How long each step of a call takes, for the reports of slow ones.
  final _clock = Stopwatch()..start();
  void _log(String step) =>
      debugPrint('[call] $step +${_clock.elapsedMilliseconds}ms');

  bool get ended => phase == CallPhase.ended;

  /// Nobody else is in the call yet.
  bool get alone => _participants.isEmpty;
  bool get hasVideo =>
      mediaType == 'video' ||
      media.cameraOn ||
      media.sharing ||
      participants.any((p) => p.showsVideo);
  List<CallParticipant> get participants =>
      _participants.values.toList()..sort((a, b) => a.actor.compareTo(b.actor));
  Iterable<RTCPeerConnection> get connections =>
      _transport?.connections ?? const [];

  // ---- Start ---------------------------------------------------------------

  Future<void> start() async {
    if (ended) return;
    current.value = this;
    BusyActivity.enter();
    unawaited(VoicePlayer.instance.stop());
    appState.holdCore();
    unawaited(CallActivityMarker.start());
    // The account's other devices show that it is in a call here.
    _reportActivity(true);
    _activity = Timer.periodic(
        const Duration(seconds: 20), (_) => _reportActivity(true));
    try {
      if (!await media.open(video: mediaType == 'video') || ended) return;
    } catch (error) {
      failure = '$error';
      if (incoming) unawaited(_signal('decline', to: remoteActor));
      await finish(CallEnd.failed);
      return;
    }
    _updatePlatform();
    unawaited(_iceServers());
    _listen();
    _setPhase(incoming ? CallPhase.connecting : CallPhase.ringing);
    if (isConference) {
      await _startConference();
    } else {
      await _startMesh();
    }
    if (ended) return;
    _quality = Timer.periodic(const Duration(seconds: 2), (_) => _measure());
  }

  CallLink _link() => CallLink(
        api: _api,
        threadId: threadId,
        self: self,
        media: media,
        iceServers: _iceServers,
        signal: _signal,
        onStream: _onStream,
        onLink: _onLink,
        onLeft: (actor) => _left(actor, CallEnd.lost),
        onChanged: _changed,
      );

  Future<void> _startMesh() async {
    _transport = MeshTransport(_link(), group: isGroup);
    if (!incoming) unawaited(SoundService.playRingback());
    if (incoming && remoteActor != null) _add(remoteActor!);
    _rings = 0;
    await _repeatUntilAnswered();
    unawaited(_fetchSignals());
  }

  /// Sends the invitation, or the acceptance, until somebody reacts: a single
  /// one can be lost. The receiver recognizes the copies.
  Future<void> _repeatUntilAnswered() async {
    if (ended) return;
    const pauses = [3, 3, 4, 5, 5, 10, 10, 10, 10];
    if (_rings >= pauses.length) {
      if (_mesh?.connections.isEmpty ?? true) {
        await finish(incoming ? CallEnd.lost : CallEnd.noAnswer);
      }
      return;
    }
    final pause = Duration(seconds: pauses[_rings++]);
    _ring = Timer(pause, _repeatUntilAnswered);
    _announced = true;
    if (incoming) {
      await _signal('accept');
    } else {
      await _signal('invite', data: {
        'media': mediaType,
        'title': title,
        'group': isGroup,
      });
    }
  }

  Future<void> _startConference() async {
    final transport = ConferenceTransport(
      _link(),
      onRoster: _onRoster,
      onEnded: (reason) =>
          finish(reason == 'unreachable' ? CallEnd.lost : CallEnd.hungUp),
    );
    _transport = transport;
    try {
      if (incoming) {
        await transport.join(
            room: _roomToJoin ?? callId, host: remoteActor ?? '');
      } else {
        unawaited(SoundService.playRingback());
        // The room stays open for who joins later, but silently.
        _ring = Timer(MeshTransport.lostAfter, SoundService.stopRingback);
        await transport.host(media: mediaType);
      }
      callId = transport.roomId;
    } catch (error) {
      failure = '$error';
      await finish(CallEnd.failed);
    }
  }

  /// Both called each other at the same time. The call of the person whose
  /// address comes first is kept; true when this device has to answer it.
  /// Null when [invite] is not such a call.
  bool? crosses(ChatCallSignal invite) {
    if (isGroup || incoming || phase != CallPhase.ringing) return null;
    if (invite.threadId != threadId || invite.callId == callId) return null;
    return invite.fromActor.compareTo(self) < 0;
  }

  /// Turns this unanswered call into the answer to [invite].
  Future<void> answerInstead(ChatCallSignal invite) async {
    _ring?.cancel();
    await _transport?.close();
    if (ended) return;
    unawaited(SoundService.stopRingback());
    incoming = true;
    remoteActor = invite.fromActor;
    callId = invite.callId;
    _afterId = 0;
    _setPhase(CallPhase.connecting);
    await _startMesh();
  }

  // ---- Signals -------------------------------------------------------------

  void _listen() {
    // The core pushes every signal; the timer only covers a missed event.
    _events = CoreEventStream(config: _config)
        .stream(kind: 'chat', reconnect: true)
        .listen((event) {
      if (event.activityId != threadId || event.activityType != 'call') return;
      unawaited(_fetchSignals());
      _transport?.wake();
    }, onError: (_) {});
    _schedulePoll();
  }

  void _schedulePoll() {
    _poll?.cancel();
    if (ended) return;
    final wait = phase == CallPhase.connected
        ? const Duration(seconds: 5)
        : const Duration(seconds: 2);
    _poll = Timer(wait, () {
      unawaited(_fetchSignals());
      _schedulePoll();
    });
  }

  Future<bool> _signal(String action,
      {String? to, Map<String, dynamic>? data}) async {
    try {
      await _api.sendChatCallSignal(
        threadId: threadId,
        callId: callId,
        action: action,
        to: to,
        data: data,
      );
      if (action != 'ice') _log('sent $action');
      return true;
    } catch (error) {
      // Every signal that matters is repeated by who sends it.
      debugPrint('Call signal $action not sent: $error');
      return false;
    }
  }

  Future<void> _fetchSignals() async {
    if (_fetching) {
      _fetchAgain = true;
      return;
    }
    _fetching = true;
    try {
      do {
        _fetchAgain = false;
        final signals = await _api.fetchChatCallSignals(
            threadId: threadId, afterMs: _afterMs, afterId: _afterId);
        for (final signal in signals) {
          if (ended) return;
          // Signals of other calls in this chat move the position on too.
          if (signal.id > _afterId) _afterId = signal.id;
          if (signal.callId != callId) continue;
          try {
            await _onSignal(signal);
          } catch (error) {
            debugPrint('Call signal ${signal.action} failed: $error');
          }
        }
      } while (_fetchAgain && !ended);
    } catch (error) {
      debugPrint('Call signals not read: $error');
    } finally {
      _fetching = false;
    }
  }

  Future<void> _onSignal(ChatCallSignal signal) async {
    final from = signal.fromActor.trim();
    if (from.isEmpty || _same(from, self)) return;
    if (signal.action != 'ice') _log('received ${signal.action}');
    switch (signal.action) {
      case 'accept':
        await _onAccept(from);
      case 'roster':
        _answered();
        final others = signal.data['participants'];
        if (others is! List) return;
        for (final actor in others.map((e) => '$e')) {
          if (actor.isEmpty || _same(actor, self)) continue;
          _add(actor);
          // Whoever joins later connects to the people already there.
          if (_mesh?.knows(actor) == false) unawaited(_mesh!.connect(actor));
        }
      case 'offer':
        _answered();
        _add(from);
        // Not awaited: the candidates of this offer are read meanwhile.
        unawaited(_transport?.onSignal(signal));
      case 'answer' || 'ice' || 'restart':
        await _transport?.onSignal(signal);
      case 'state':
        // It can come before the list of participants that names the sender.
        _states[from] = signal.data;
        _participants[from]?.apply(signal.data);
        _changed();
      case 'screen':
        _participants[from]?.screen = signal.data['enabled'] == true;
        _changed();
      case 'decline' || 'reject':
        final reason =
            signal.data['reason'] == 'busy' ? CallEnd.busy : CallEnd.declined;
        if (!isGroup) {
          await finish(reason);
        } else if (_participants.containsKey(from)) {
          await _left(from, reason);
        }
      case 'leave':
        // The caller of a group call can leave while it still rings here.
        if (_participants.containsKey(from) || !isGroup) {
          await _left(from, CallEnd.hungUp);
        }
    }
  }

  Future<void> _onAccept(String from) async {
    final mesh = _mesh;
    if (mesh == null) return;
    final fresh = !_participants.containsKey(from);
    final welcome = _welcomes(from);
    _add(from);
    if (!welcome) return;
    if (!isGroup) _answered();
    unawaited(SoundService.stopRingback());
    if (phase == CallPhase.ringing) _setPhase(CallPhase.connecting);
    if (fresh) {
      unawaited(_signal('roster', to: from, data: {
        'participants': [
          for (final actor in _participants.keys)
            if (actor != from) actor,
        ],
        'media': mediaType,
      }));
    }
    // Not awaited: it takes a second, and the signals after this one wait. A
    // repeated accept means that the offer did not arrive.
    unawaited(mesh.connect(from));
  }

  /// One participant connects a new one to the call: who started it or, once
  /// that person has left, the first of the others.
  bool _welcomes(String newcomer) {
    if (!incoming) return true;
    if (remoteActor == null || _participants.containsKey(remoteActor)) {
      return false;
    }
    return _participants.keys
        .where((actor) => actor != newcomer)
        .every((actor) => self.compareTo(actor) < 0);
  }

  /// Stops the repeated invitation. In a group it goes on, because the others
  /// may not have received it yet.
  void _answered() {
    if (isGroup && !incoming) return;
    _ring?.cancel();
    _ring = null;
  }

  // ---- People --------------------------------------------------------------

  static bool _same(String a, String b) =>
      a.replaceFirst(RegExp(r'/$'), '') == b.replaceFirst(RegExp(r'/$'), '');

  CallParticipant _add(String actor) => _participants.putIfAbsent(actor, () {
        scheduleMicrotask(_changed);
        return CallParticipant(actor)..apply(_states[actor] ?? const {});
      });

  Future<void> _onStream(String actor, MediaStream stream) async {
    final person = _add(actor);
    var renderer = person.renderer;
    if (renderer == null) {
      renderer = RTCVideoRenderer();
      await renderer.initialize();
      if (ended || _participants[actor] != person) {
        await renderer.dispose();
        return;
      }
      person.renderer = renderer;
      // The first picture, and a picture of another shape, change the layout.
      renderer.addListener(_changed);
    }
    renderer.srcObject = stream;
    _changed();
  }

  void _onLink(String actor, bool connected) {
    if (ended) return;
    if (isConference) {
      // One connection carries everybody.
      for (final person in _participants.values) {
        person.connected = connected;
      }
    } else {
      _add(actor).connected = connected;
    }
    if (connected) {
      if (_participants.isNotEmpty) _begun();
      _setPhase(CallPhase.connected);
      _announceState();
    } else if (startedAt != null &&
        _participants.values.every((p) => !p.connected)) {
      _setPhase(CallPhase.reconnecting);
    }
    _changed();
  }

  /// Somebody is here: the call is not only ringing any more.
  void _begun() {
    startedAt ??= DateTime.now();
    unawaited(SoundService.stopRingback());
  }

  void _onRoster(List<String> actors) {
    final present = actors.where((actor) => !_same(actor, self)).toSet();
    var joined = false;
    for (final actor in present) {
      if (_participants.containsKey(actor)) continue;
      _add(actor).connected = phase == CallPhase.connected;
      joined = true;
    }
    for (final actor in [..._participants.keys]) {
      if (!present.contains(actor)) unawaited(_forget(actor));
    }
    if (!joined) return;
    _begun();
    _announceState();
  }

  Future<void> _forget(String actor) async {
    final person = _participants.remove(actor);
    _changed();
    if (person != null) await _release(person);
  }

  Future<void> _release(CallParticipant person) async {
    final renderer = person.renderer;
    if (renderer == null) return;
    person.renderer = null;
    renderer.removeListener(_changed);
    // The view still shows it in this frame.
    await Future<void>.delayed(Duration.zero);
    await renderer.dispose();
  }

  Future<void> _left(String actor, CallEnd reason) async {
    if (ended) return;
    // A closing connection takes a while; the last person ends the call now.
    unawaited(_mesh?.remove(actor));
    unawaited(_forget(actor));
    if (_participants.isNotEmpty) return;
    // Whoever started a group call may still wait for the others.
    final waiting = isGroup && !incoming && (_ring?.isActive ?? false);
    if (!waiting) await finish(reason);
  }

  // ---- Controls ------------------------------------------------------------

  void toggleMic() {
    media.setMic(!media.micOn);
    _announceState();
    _changed();
  }

  /// Turns the camera on or off; in an audio call it adds the video.
  Future<void> toggleCamera() async {
    final opened = await media.setCamera(!media.cameraOn);
    if (ended) return;
    if (opened) await _transport?.updateTracks();
    _updatePlatform();
    _announceState();
    _changed();
  }

  Future<void> switchCamera() async {
    await media.switchCamera();
    _changed();
  }

  Future<void> toggleSpeaker() async {
    await media.setSpeaker(!media.speakerOn);
    _updatePlatform();
    _changed();
  }

  bool _sharingBusy = false;

  Future<void> toggleScreen() async {
    // The consent of the system takes a while: a second tap must not open a
    // second capture.
    if (_sharingBusy || ended) return;
    _sharingBusy = true;
    try {
      if (media.sharing) {
        await media.stopScreen();
      } else if (!await media.startScreen(onStopped: () {
        if (media.sharing) unawaited(toggleScreen());
      })) {
        return;
      }
      if (ended) return;
      await _transport?.updateTracks();
      _announceState();
      // Clients before 0.12.13 know only this signal.
      if (!isConference) {
        unawaited(_signal('screen', data: {'enabled': media.sharing}));
      }
    } finally {
      _sharingBusy = false;
      _changed();
    }
  }

  Future<void> retry() async => _transport?.retry();

  /// Tells the others what this device sends, so that they see a muted
  /// microphone and no black picture. Quick changes go out together.
  void _announceState() {
    _announce?.cancel();
    _announce = Timer(const Duration(milliseconds: 300), () {
      if (ended) return;
      for (final actor in _participants.keys) {
        unawaited(_signal('state', to: actor, data: {
          'mic': media.micOn,
          'camera': media.cameraOn,
          'screen': media.sharing,
          'at': DateTime.now().millisecondsSinceEpoch,
        }));
      }
    });
  }

  void _updatePlatform() {
    if (ended) return;
    unawaited(CallPlatform.start(
      title: title,
      video: media.cameraOn,
      nearEar: !media.speakerOn && !media.cameraOn,
      onHangUp: hangUp,
    ));
  }

  // ---- Network -------------------------------------------------------------

  Future<List<Map<String, dynamic>>>? _servers;
  DateTime _serversAt = DateTime.now();

  /// The servers that help the devices to find each other. They are asked for
  /// while it rings, so that the connection does not wait for them.
  Future<List<Map<String, dynamic>>> _iceServers() {
    final now = DateTime.now();
    if (now.difference(_serversAt) > const Duration(minutes: 1)) {
      _servers = null;
    }
    return _servers ??= () {
      _serversAt = now;
      return _findIceServers();
    }();
  }

  Future<List<Map<String, dynamic>>> _findIceServers() async {
    final servers = buildCallIceServers(
      _config.webrtcIceUrls,
      username: _config.webrtcIceUsername,
      credential: _config.webrtcIceCredential,
      // The relay host also runs TURN, for users who only typed credentials.
      relayHost: callRelayHost(_config.relayWs, _config.publicBaseUrl),
    );
    final known = {for (final server in servers) server['urls']};
    final pool = await RelayCapabilities.turnPool(_config);
    _log('${pool.length} TURN servers');
    return [
      ...servers,
      for (final server in pool)
        if (known.add(server['urls'])) server,
    ];
  }

  Future<void> _measure() async {
    if (ended || phase != CallPhase.connected) return;
    final readings = await _meter.read(connections);
    if (ended || readings == null) return;
    var changed = false;
    for (final person in _participants.values) {
      // The host of a conference names each track `<actor>-Audio`.
      final reading = isConference
          ? readings.values.firstOrNull
          : readings[_mesh?.connectionOf(person.actor)];
      if (reading == null) continue;
      final speaking = isConference
          ? reading.loud.contains('${person.actor}-Audio')
          : reading.loud.isNotEmpty;
      changed |= person.speaking != speaking || person.weak != reading.weak;
      person
        ..speaking = speaking
        ..weak = reading.weak;
    }
    if (changed) _changed();
  }

  void _reportActivity(bool active) {
    unawaited(_api
        .reportCall(id: callId, title: title, active: active)
        .catchError((Object _) {}));
  }

  // ---- End -----------------------------------------------------------------

  /// The user ended the call on this device and needs no explanation.
  bool endedHere = false;

  Future<void> hangUp() {
    if (!ended) endedHere = true;
    return finish(CallEnd.hungUp, notify: true);
  }

  /// Ends the call. The devices are released before anything else: the network
  /// may be slow to answer, or gone.
  Future<void> finish(CallEnd reason, {bool? notify}) async {
    if (ended) return;
    end = reason;
    _setPhase(CallPhase.ended);
    for (final timer in [_poll, _ring, _activity, _quality, _announce]) {
      timer?.cancel();
    }
    unawaited(_events?.cancel());
    unawaited(SoundService.stopRingback());
    unawaited(CallPlatform.stop());
    unawaited(CallActivityMarker.stop());
    appState.releaseCore();
    BusyActivity.leave();
    _reportActivity(false);
    if (identical(current.value, this)) current.value = null;

    // The others learn it unless they ended the call themselves.
    final tell = notify ??
        const {CallEnd.noAnswer, CallEnd.lost, CallEnd.failed}.contains(reason);
    if (tell && _announced && !isConference) unawaited(_signal('leave'));
    final people = [..._participants.values];
    await Future.wait([
      media.close(),
      if (_transport case final transport?) transport.close(),
      for (final person in people) _release(person),
    ]);
  }

  void _setPhase(CallPhase next) {
    if (phase == next || ended) return;
    phase = next;
    _log(next.name);
    _schedulePoll();
    _changed();
  }

  void _changed() => notifyListeners();
}
