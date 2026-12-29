/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../model/chat_models.dart';
import '../call_media_policy.dart';
import 'call_transport.dart';
import 'media_seal.dart';

/// One connection of the mesh.
class _Peer {
  _Peer(this.actor, this.pc, this.gatherer, {required this.offers});

  final String actor;
  final RTCPeerConnection pc;
  final CandidateGatherer gatherer;

  /// This side made the first offer, and makes every later one too. With one
  /// side in charge two offers never cross, which neither could answer.
  final bool offers;
  RTCRtpSender? mic;
  RTCRtpSender? video;
  RTCRtpSender? screenAudio;

  /// The second encryption of the media, once both sides agreed on it.
  MediaSeal? seal;
  bool sealed = false;

  /// The remote description is set: candidates can be added.
  bool ready = false;
  final List<RTCIceCandidate> early = [];

  RTCSessionDescription? openOffer;
  int offerTries = 0;
  String? answeredSdp;
  RTCSessionDescription? answer;

  bool connected = false;
  bool wasConnected = false;
  bool closed = false;

  /// When the connection was lost, or started to be made.
  DateTime waitingSince = DateTime.now();
  Timer? timer;

  /// Offers and answers of one connection never overlap.
  Future<void> _last = Future.value();
  Future<void> run(Future<void> Function() work) => _last = _last
      .then((_) => closed ? null : work())
      .catchError((Object error) => debugPrint('Call peer $actor: $error'));
}

/// Every participant is connected to every other one, end to end.
class MeshTransport extends CallTransport {
  MeshTransport(this._link, {required this.group});

  final CallLink _link;
  final bool group;
  final Map<String, _Peer> _peers = {};
  final Map<String, Future<_Peer?>> _opening = {};
  final Map<String, List<RTCIceCandidate>> _early = {};
  bool _closed = false;

  /// Time between two attempts to repair a connection.
  static const _retryEvery = Duration(seconds: 8);

  /// An offer without an answer was probably lost and is sent again sooner.
  static const _offerAgain = Duration(seconds: 4);

  /// A short interruption repairs itself faster than a new exchange would.
  static const _grace = Duration(seconds: 3);

  /// After this time without a connection the other side is gone.
  static const lostAfter = Duration(seconds: 60);

  @override
  Iterable<RTCPeerConnection> get connections =>
      _peers.values.map((peer) => peer.pc);

  RTCPeerConnection? connectionOf(String actor) => _peers[actor]?.pc;

  bool knows(String actor) =>
      _peers.containsKey(actor) || _opening.containsKey(actor);

  /// Starts the connection to [actor]. Asked again, it repeats an offer that
  /// may be lost.
  Future<void> connect(String actor) async {
    final known = _peers[actor];
    if (known == null) {
      final peer = await _open(actor, offers: true);
      if (peer != null) await peer.run(() => _offer(peer));
    } else if (known.offers && !known.ready) {
      await known.run(() => _repeatOffer(known));
    }
  }

  Future<_Peer?> _open(String actor, {required bool offers}) {
    final known = _peers[actor];
    if (known != null) return Future.value(known);
    return _opening[actor] ??= _create(actor, offers: offers)
        .then<_Peer?>((peer) => peer, onError: (Object error) {
      // The other side asks again, and that is a new attempt.
      debugPrint('Call peer $actor not opened: $error');
      return null;
    }).whenComplete(() {
      // In a block: returning the removed future would wait for itself.
      _opening.remove(actor);
    });
  }

  Future<_Peer?> _create(String actor, {required bool offers}) async {
    final servers = await _link.iceServers();
    if (_closed) return null;
    final pc = await createPeerConnection(peerConfiguration(servers));
    if (_closed) {
      await disposePeer(pc);
      return null;
    }
    final gatherer = CandidateGatherer(
      pc,
      (candidate) => _link.signal('ice', to: actor, data: {
        'candidate': candidate.candidate,
        'sdp_mid': candidate.sdpMid,
        'sdp_mline_index': candidate.sdpMLineIndex,
      }),
    );
    final peer = _Peer(actor, pc, gatherer, offers: offers)
      ..early.addAll(_early.remove(actor) ?? const []);
    _peers[actor] = peer;
    pc.onTrack = (event) async {
      if (event.track.kind != 'video') return;
      // The track of a reserved section can arrive without a stream.
      final stream = event.streams.isNotEmpty
          ? event.streams.first
          : await createLocalMediaStream('remote-$actor');
      if (event.streams.isEmpty) await stream.addTrack(event.track);
      if (!peer.closed) await _link.onStream(actor, stream);
    };
    pc.onConnectionState = (state) => _onState(peer, state);
    try {
      // Whoever offers proposes the key; an older client ignores it.
      if (offers) peer.seal = await MediaSeal.offer();
      await _addTracks(peer);
      // Before the first offer: a section added later needs a new exchange.
      if (offers) await _reserveSections(peer);
      await CallMediaPolicy.preferAudioCodec(pc);
    } catch (_) {
      await remove(actor);
      rethrow;
    }
    _watch(peer, offers ? _offerAgain : _retryEvery);
    return peer;
  }

  Future<void> _addTracks(_Peer peer) async {
    final media = _link.media;
    final stream = media.stream;
    if (stream == null) return;
    final mic = media.mic;
    if (mic != null) {
      peer.mic = await peer.pc.addTrack(mic, stream);
      await CallMediaPolicy.tuneSender(peer.mic!, video: false, group: group);
    }
    final video = media.outgoingVideo;
    if (video != null) peer.video = await peer.pc.addTrack(video, stream);
  }

  /// Reserves the sections for a camera or a screen that is turned on during
  /// the call, so that this only changes a track.
  Future<void> _reserveSections(_Peer peer) async {
    try {
      final init =
          RTCRtpTransceiverInit(direction: TransceiverDirection.SendRecv);
      peer.video ??= (await peer.pc.addTransceiver(
              kind: RTCRtpMediaType.RTCRtpMediaTypeVideo, init: init))
          .sender;
      peer.screenAudio = (await peer.pc.addTransceiver(
              kind: RTCRtpMediaType.RTCRtpMediaTypeAudio, init: init))
          .sender;
    } catch (error) {
      debugPrint('Call sections not reserved: $error');
    }
  }

  /// The answering side sends in the sections of the offer. WebRTC pairs only
  /// tracks with them, not reserved sections of its own, and leaves the others
  /// receive-only: without this whoever answers could not share its screen.
  Future<void> _adoptSections(_Peer peer) async {
    try {
      for (final section in await peer.pc.getTransceivers()) {
        final sender = section.sender;
        if (sender.senderId == peer.mic?.senderId ||
            sender.senderId == peer.video?.senderId ||
            sender.senderId == peer.screenAudio?.senderId) {
          continue;
        }
        final video = section.receiver.track?.kind == 'video';
        if (video ? peer.video != null : peer.screenAudio != null) continue;
        await section.setDirection(TransceiverDirection.SendRecv);
        if (video) {
          peer.video = sender;
        } else {
          peer.screenAudio = sender;
        }
      }
    } catch (error) {
      debugPrint('Call sections not adopted: $error');
    }
  }

  Future<void> _offer(_Peer peer, {bool restart = false}) async {
    if (restart) {
      try {
        // Relay credentials expire during a long call.
        await peer.pc
            .setConfiguration(peerConfiguration(await _link.iceServers()));
        await peer.pc.restartIce();
      } catch (_) {
        // Older native builds reject it; the option below still restarts.
      }
    }
    final offer =
        await peer.pc.createOffer(restart ? {'iceRestart': true} : {});
    final local = await peer.gatherer.apply(offer);
    peer
      ..openOffer = local
      ..offerTries = 0;
    // Not awaited: the answer can be here before the core confirms the offer.
    unawaited(_sendOffer(peer, local));
    peer.gatherer.sent(local.sdp ?? '');
    await _attach(peer);
  }

  Future<void> _repeatOffer(_Peer peer) async {
    final open = peer.openOffer;
    if (open != null) unawaited(_sendOffer(peer, open));
  }

  Future<void> _sendOffer(_Peer peer, RTCSessionDescription offer) =>
      _link.signal('offer', to: peer.actor, data: {
        'sdp': offer.sdp,
        'type': offer.type,
        if (peer.seal != null) 'media_key': peer.seal!.keyB64,
        // The receiver drops identical signals: a repeated one must differ.
        if (peer.offerTries++ > 0) 'try': peer.offerTries,
      });

  Future<void> _answer(_Peer peer, String sdp, String type,
      {Object? mediaKey}) async {
    if (sdp == peer.answeredSdp) {
      // The other side asks again: the answer was lost.
      final answer = peer.answer;
      if (answer != null) unawaited(_sendAnswer(peer, answer, again: true));
      return;
    }
    if (peer.openOffer != null) {
      // Both sides offered, which clients before 0.12.13 do after a failure.
      // The offer of this side counts.
      return;
    }
    await peer.pc.setRemoteDescription(RTCSessionDescription(sdp, type));
    await _adoptSections(peer);
    // The key of the first offer stays for the whole connection.
    if (mediaKey == null) {
      await peer.seal?.close();
      peer.seal = null;
    } else {
      peer.seal ??= await MediaSeal.accept(mediaKey);
    }
    final seal = peer.seal;
    if (seal != null && !await seal.protect(peer.pc, peer.actor)) {
      await seal.close();
      peer.seal = null;
    }
    peer.sealed = peer.seal != null;
    final local = await peer.gatherer.apply(await peer.pc.createAnswer());
    peer
      ..answeredSdp = sdp
      ..answer = local;
    unawaited(_sendAnswer(peer, local));
    peer.gatherer.sent(local.sdp ?? '');
    await _addEarly(peer);
    await _attach(peer);
  }

  Future<void> _sendAnswer(_Peer peer, RTCSessionDescription answer,
          {bool again = false}) =>
      _link.signal('answer', to: peer.actor, data: {
        'sdp': answer.sdp,
        'type': answer.type,
        if (peer.sealed) 'media_sealed': true,
        if (again) 'try': DateTime.now().millisecondsSinceEpoch,
      });

  /// The side that offered learns from the answer whether the other one encrypts
  /// the media a second time, and does the same or gives the key up.
  Future<void> _agreeOnSeal(_Peer peer, bool accepted) async {
    final seal = peer.seal;
    if (seal == null) return;
    if (accepted && await seal.protect(peer.pc, peer.actor)) {
      peer.sealed = true;
      return;
    }
    if (accepted) debugPrint('Call peer ${peer.actor}: media key not applied');
    await seal.close();
    peer
      ..seal = null
      ..sealed = false;
  }

  /// Whether audio and video to [actor] are encrypted a second time, with a key
  /// that came through the chat.
  bool sealedWith(String actor) => _peers[actor]?.sealed ?? false;

  Future<void> _addEarly(_Peer peer) async {
    peer.ready = true;
    final queued = [...peer.early];
    peer.early.clear();
    for (final candidate in queued) {
      await _addCandidate(peer, candidate);
    }
  }

  /// One unusable address must not stop the others.
  Future<void> _addCandidate(_Peer peer, RTCIceCandidate candidate) async {
    try {
      await peer.pc.addCandidate(candidate);
    } catch (error) {
      debugPrint('Call candidate refused: $error');
    }
  }

  @override
  Future<void> onSignal(ChatCallSignal signal) async {
    final from = signal.fromActor;
    final sdp = signal.data['sdp']?.toString() ?? '';
    switch (signal.action) {
      case 'offer' when sdp.isNotEmpty:
        final peer = await _open(from, offers: false);
        await peer?.run(() => _answer(
            peer, sdp, signal.data['type']?.toString() ?? 'offer',
            mediaKey: signal.data['media_key']));
      case 'answer' when sdp.isNotEmpty:
        final peer = _peers[from];
        await peer?.run(() async {
          if (peer.openOffer == null) return;
          await _agreeOnSeal(peer, signal.data['media_sealed'] == true);
          await peer.pc.setRemoteDescription(RTCSessionDescription(
              sdp, signal.data['type']?.toString() ?? 'answer'));
          peer.openOffer = null;
          await _addEarly(peer);
        });
      case 'ice':
        final value = signal.data['candidate']?.toString() ?? '';
        final index = (signal.data['sdp_mline_index'] as num?)?.toInt();
        // A candidate without a section aborts libwebrtc on Android.
        if (value.isEmpty || index == null) return;
        final candidate =
            RTCIceCandidate(value, signal.data['sdp_mid']?.toString(), index);
        final peer = _peers[from];
        if (peer == null) {
          _early.putIfAbsent(from, () => []).add(candidate);
        } else if (peer.ready) {
          await _addCandidate(peer, candidate);
        } else {
          peer.early.add(candidate);
        }
      case 'restart':
        final peer = _peers[from];
        if (peer != null && peer.offers) await _repair(peer);
    }
  }

  void _onState(_Peer peer, RTCPeerConnectionState state) {
    if (peer.closed) return;
    switch (state) {
      case RTCPeerConnectionState.RTCPeerConnectionStateConnected:
        peer.timer?.cancel();
        final first = !peer.wasConnected;
        peer
          ..connected = true
          ..wasConnected = true;
        _link.onLink(peer.actor, true);
        if (first) unawaited(_attach(peer));
      case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
        _lost(peer, _grace);
      case RTCPeerConnectionState.RTCPeerConnectionStateFailed:
        _lost(peer, Duration.zero);
      default:
        break;
    }
  }

  void _lost(_Peer peer, Duration wait) {
    if (peer.connected) {
      peer
        ..connected = false
        ..waitingSince = DateTime.now();
      _link.onLink(peer.actor, false);
    }
    _watch(peer, wait);
  }

  /// Repairs the connection after [wait] and keeps trying until it works or
  /// the other side counts as gone.
  void _watch(_Peer peer, Duration wait) {
    peer.timer?.cancel();
    if (_closed || peer.closed) return;
    peer.timer = Timer(wait, () async {
      if (_closed || peer.closed || peer.connected) return;
      if (DateTime.now().difference(peer.waitingSince) >= lostAfter) {
        await remove(peer.actor);
        _link.onLeft(peer.actor);
        return;
      }
      await _repair(peer);
      if (peer.connected) return;
      _watch(peer, peer.openOffer == null ? _retryEvery : _offerAgain);
    });
  }

  Future<void> _repair(_Peer peer) async {
    if (!peer.offers) {
      await _link.signal('restart', to: peer.actor, data: {
        'at': DateTime.now().millisecondsSinceEpoch,
      });
      return;
    }
    await peer.run(() async {
      if (peer.openOffer != null) {
        await _repeatOffer(peer);
      } else {
        await _offer(peer, restart: true);
      }
    });
  }

  /// Puts the current camera or screen on the connection.
  Future<void> _attach(_Peer peer) async {
    final media = _link.media;
    final sender = peer.video;
    final video = media.outgoingVideo;
    try {
      if (sender != null) {
        if (sender.track?.id != video?.id) await sender.replaceTrack(video);
        if (video != null) {
          await CallMediaPolicy.tuneSender(sender,
              video: true,
              group: group,
              peers: _peers.length,
              screenShare: media.sharing);
        }
      }
      // The microphone has its own section: the others hear the voice and the
      // sounds of the computer together.
      final sound = media.screenAudio;
      final screenAudio = peer.screenAudio;
      if (screenAudio != null && screenAudio.track?.id != sound?.id) {
        await screenAudio.replaceTrack(sound);
        if (sound != null) {
          await CallMediaPolicy.tuneSender(screenAudio,
              video: false, group: group);
        }
      }
    } catch (error) {
      debugPrint('Call tracks not updated: $error');
    }
  }

  @override
  Future<void> updateTracks() async {
    await Future.wait([for (final peer in _peers.values) _attach(peer)]);
  }

  Future<void> remove(String actor) async {
    _early.remove(actor);
    final peer = _peers.remove(actor);
    if (peer == null) return;
    peer
      ..closed = true
      ..timer?.cancel();
    // Detach the senders before closing: an audio sender still attached keeps
    // the audio device of WebRTC recording after the call.
    for (final sender in [peer.mic, peer.video, peer.screenAudio].nonNulls) {
      try {
        await peer.pc.removeTrack(sender);
      } catch (_) {
        // The connection may have failed before the sender was negotiated.
      }
    }
    await peer.seal?.close();
    await disposePeer(peer.pc);
    // Fewer connections share the upload now.
    if (!_closed) await updateTracks();
  }

  @override
  Future<void> retry() async {
    for (final peer in [..._peers.values]) {
      if (peer.connected) continue;
      peer.waitingSince = DateTime.now();
      _watch(peer, Duration.zero);
    }
  }

  @override
  Future<void> close() async {
    _closed = true;
    await Future.wait([
      for (final actor in [..._peers.keys]) remove(actor)
    ]);
  }
}
