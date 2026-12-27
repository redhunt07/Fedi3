/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../core/core_api.dart';
import '../../model/chat_models.dart';
import '../call_media_policy.dart';
import 'call_transport.dart';

/// One connection to the participant that hosts the conference, whose core
/// forwards the media of everybody. The local core does the signalling; this
/// class answers its offers.
class ConferenceTransport extends CallTransport {
  ConferenceTransport(
    this._link, {
    required this.onRoster,
    required this.onEnded,
  });

  final CallLink _link;
  final void Function(List<String> actors) onRoster;

  /// The room is over; the argument is the reason given by the core.
  final void Function(String? reason) onEnded;

  String roomId = '';
  String _host = '';
  RTCPeerConnection? _pc;
  CandidateGatherer? _gatherer;
  RTCRtpSender? _video;
  String? _connection;
  String? _offerId;
  bool _connected = false;
  bool _closed = false;
  bool _polling = false;
  bool _pollAgain = false;
  DateTime? _lostAt;
  Timer? _timer;

  static const _setupPoll = Duration(milliseconds: 700);
  static const _steadyPoll = Duration(seconds: 2);

  /// Joining again repairs a connection that does not come back alone.
  static const _rejoinAfter = Duration(seconds: 12);

  @override
  Iterable<RTCPeerConnection> get connections => [if (_pc != null) _pc!];

  Future<void> host({required String media}) async {
    final started =
        await _link.api.startConference(threadId: _link.threadId, media: media);
    roomId = started.roomId;
    _host = _link.self;
    _begin();
  }

  Future<void> join({required String room, required String host}) async {
    roomId = room;
    _host = host;
    await _join();
    _begin();
  }

  Future<void> _join() => _link.api.joinConference(
      threadId: _link.threadId, roomId: roomId, hostActor: _host);

  void _begin() {
    _lostAt = DateTime.now();
    unawaited(_poll());
  }

  void _schedule() {
    _timer?.cancel();
    if (_closed) return;
    _timer = Timer(_connected ? _steadyPoll : _setupPoll, _poll);
  }

  @override
  void wake() => unawaited(_poll());

  @override
  Future<void> onSignal(ChatCallSignal signal) async {}

  /// Reads the offer, the roster and the candidates from the core. The poll
  /// also drives the room: heartbeats and the election of a new host.
  Future<void> _poll() async {
    if (_closed) return;
    if (_polling) {
      _pollAgain = true;
      return;
    }
    _polling = true;
    try {
      do {
        _pollAgain = false;
        final poll = await _link.api.pollConference(connected: _connected);
        if (_closed) return;
        await _apply(poll);
      } while (_pollAgain && !_closed);
      await _repair();
    } catch (error) {
      // The next poll repeats what a lost request did not do.
      debugPrint('Conference poll: $error');
    } finally {
      _polling = false;
      _schedule();
    }
  }

  Future<void> _apply(ConferencePoll poll) async {
    final state = poll.state;
    if (!state.active) {
      onEnded(state.endedReason);
      return;
    }
    onRoster(state.participants);
    final offer = state.offer;
    if (offer != null) {
      final connection = state.connection ?? state.role;
      if (_pc == null || connection != _connection) {
        // The host changed, or gave this device a new connection.
        await _open(connection);
        if (_closed) return;
      }
      final id = state.offerId ?? offer;
      if (id != _offerId) await _answer(offer, state.offerId, id);
    }
    for (final candidate in poll.candidates) {
      final value = candidate['candidate']?.toString() ?? '';
      final index = (candidate['sdpMLineIndex'] as num?)?.toInt() ??
          (candidate['sdp_mline_index'] as num?)?.toInt();
      // A candidate without a section aborts libwebrtc on Android.
      if (value.isEmpty || index == null) continue;
      try {
        await _pc?.addCandidate(RTCIceCandidate(value,
            (candidate['sdpMid'] ?? candidate['sdp_mid'])?.toString(), index));
      } catch (error) {
        debugPrint('Conference candidate refused: $error');
      }
    }
  }

  Future<void> _open(String connection) async {
    await _drop();
    final servers = await _link.iceServers();
    if (_closed) return;
    final pc = await createPeerConnection(peerConfiguration(servers));
    if (_closed) {
      await disposePeer(pc);
      return;
    }
    _pc = pc;
    _connection = connection;
    _lostAt = DateTime.now();
    _gatherer = CandidateGatherer(pc, (candidate) {
      unawaited(_link.api.addConferenceCandidate(candidate: {
        'candidate': candidate.candidate,
        'sdpMid': candidate.sdpMid,
        'sdpMLineIndex': candidate.sdpMLineIndex,
      }).catchError((Object error) {
        debugPrint('Conference candidate not sent: $error');
      }));
    });
    pc.onTrack = (event) async {
      // The host names the stream of each participant `conference-<actor>`.
      const prefix = 'conference-';
      if (event.track.kind != 'video' || event.streams.isEmpty) return;
      final stream = event.streams.first;
      if (!stream.id.startsWith(prefix)) return;
      await _link.onStream(stream.id.substring(prefix.length), stream);
    };
    pc.onConnectionState = (state) {
      if (_closed || !identical(pc, _pc)) return;
      final connected =
          state == RTCPeerConnectionState.RTCPeerConnectionStateConnected;
      if (connected == _connected) return;
      _connected = connected;
      _lostAt = connected ? null : DateTime.now();
      _link.onLink(_host, connected);
      _schedule();
    };
    final media = _link.media;
    final stream = media.stream;
    if (stream == null) return;
    final mic = media.mic;
    if (mic != null) {
      final sender = await pc.addTrack(mic, stream);
      await CallMediaPolicy.tuneSender(sender, video: false, group: false);
    }
    final video = media.outgoingVideo;
    if (video != null) {
      _video = await pc.addTrack(video, stream);
      await _tuneVideo();
    }
  }

  /// One upload serves everybody, so it keeps the quality of a call with one
  /// person.
  Future<void> _tuneVideo() async {
    final sender = _video;
    if (sender == null) return;
    await CallMediaPolicy.tuneSender(sender,
        video: true, group: false, screenShare: _link.media.sharing);
  }

  Future<void> _answer(String offer, String? offerId, String applied) async {
    final pc = _pc;
    final gatherer = _gatherer;
    if (pc == null || gatherer == null) return;
    await pc.setRemoteDescription(RTCSessionDescription(offer, 'offer'));
    final local = await gatherer.apply(await pc.createAnswer());
    final sdp = local.sdp ?? '';
    await _link.api.answerConference(sdp: sdp, offerId: offerId);
    _offerId = applied;
    gatherer.sent(sdp);
    await _tuneVideo();
  }

  Future<void> _repair() async {
    final lostAt = _lostAt;
    if (_closed || _connected || lostAt == null || _pc == null) return;
    if (DateTime.now().difference(lostAt) < _rejoinAfter) return;
    await retry();
  }

  @override
  Future<void> retry() async {
    _lostAt = DateTime.now();
    await _join();
    await _drop();
    wake();
  }

  @override
  Future<void> updateTracks() async {
    final track = _link.media.outgoingVideo;
    final sender = _video;
    if (sender != null) {
      await sender.replaceTrack(track);
      await _tuneVideo();
    } else if (track != null && _pc != null) {
      // The section for video was answered without a camera: only a new
      // connection can send in it.
      await retry();
    }
  }

  Future<void> _drop() async {
    final pc = _pc;
    _pc = null;
    _gatherer = null;
    _video = null;
    _connection = null;
    _offerId = null;
    if (_connected) {
      _connected = false;
      _link.onLink(_host, false);
    }
    if (pc != null) await disposePeer(pc);
  }

  @override
  Future<void> close() async {
    _closed = true;
    _timer?.cancel();
    try {
      await _link.api.leaveConference();
    } catch (error) {
      debugPrint('Conference not left: $error');
    }
    await _drop();
  }
}
