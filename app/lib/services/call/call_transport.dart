/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../core/core_api.dart';
import '../../model/chat_models.dart';
import 'call_media.dart';

/// Sends one call signal; false when it could not be handed over.
typedef SendCallSignal = Future<bool> Function(
  String action, {
  String? to,
  Map<String, dynamic>? data,
});

/// What a transport needs from the call it belongs to.
class CallLink {
  const CallLink({
    required this.api,
    required this.threadId,
    required this.self,
    required this.media,
    required this.iceServers,
    required this.signal,
    required this.onStream,
    required this.onLink,
    required this.onLeft,
    required this.onChanged,
  });

  final CoreApi api;
  final String threadId;
  final String self;
  final CallMedia media;
  final Future<List<Map<String, dynamic>>> Function() iceServers;
  final SendCallSignal signal;

  /// Somebody's video arrived.
  final Future<void> Function(String actor, MediaStream stream) onStream;

  /// The connection to somebody was made or lost.
  final void Function(String actor, bool connected) onLink;

  /// Somebody left, or did not come back in time.
  final void Function(String actor) onLeft;
  final VoidCallback onChanged;
}

/// How media reaches the others: directly to each of them, or through the
/// participant that hosts a conference.
abstract class CallTransport {
  Iterable<RTCPeerConnection> get connections;

  /// Takes the signals of this call that are about its connections.
  Future<void> onSignal(ChatCallSignal signal);

  /// Something was signalled in this chat: a transport that polls can look now.
  void wake() {}

  /// Sends what [CallMedia] captures now: after the camera or the screen were
  /// turned on or off.
  Future<void> updateTracks();

  /// Tries again after the network was lost.
  Future<void> retry();

  Future<void> close();
}

/// Turns a local description into one the other side can use at once.
///
/// Signals travel as encrypted messages and one of them can be late or lost.
/// The description carries the candidates found in a short time, so that it is
/// often enough alone; the later ones follow on their own.
class CandidateGatherer {
  CandidateGatherer(this._pc, this._send) {
    _pc.onIceCandidate = (candidate) {
      if ((candidate.candidate ?? '').isEmpty) return;
      if (_described) {
        _send(candidate);
      } else {
        _waiting.add(candidate);
      }
    };
  }

  final RTCPeerConnection _pc;
  final void Function(RTCIceCandidate) _send;
  final List<RTCIceCandidate> _waiting = [];
  bool _described = false;

  static const _step = Duration(milliseconds: 100);
  static const _steps = 10;

  /// Applies [local] and gives back the description to send. Call [sent]
  /// after it left.
  Future<RTCSessionDescription> apply(RTCSessionDescription local) async {
    _described = false;
    await _pc.setLocalDescription(local);
    for (var i = 0; i < _steps && !_ready; i++) {
      await Future<void>.delayed(_step);
    }
    try {
      final settled = await _pc.getLocalDescription();
      if ((settled?.sdp ?? '').isNotEmpty) return settled!;
    } catch (_) {
      // Keep the original description when the bridge cannot read it back.
    }
    return local;
  }

  /// A relayed candidate is the last kind to be found and works everywhere.
  bool get _ready =>
      _pc.iceGatheringState ==
          RTCIceGatheringState.RTCIceGatheringStateComplete ||
      _waiting.any((c) => c.candidate!.contains(' typ relay'));

  /// Sends the candidates that are not in the description [sdp].
  void sent(String sdp) {
    _described = true;
    for (final candidate in _waiting) {
      if (!sdp.contains(_address(candidate.candidate!))) _send(candidate);
    }
    _waiting.clear();
  }

  /// Foundation, protocol, priority, address and port: the rest is written
  /// differently in a description.
  static String _address(String candidate) =>
      candidate.split(' ').take(6).join(' ');
}

Map<String, dynamic> peerConfiguration(List<Map<String, dynamic>> servers) =>
    {'iceServers': servers, 'sdpSemantics': 'unified-plan'};

/// Releases the native connection even when closing its transports fails.
Future<void> disposePeer(RTCPeerConnection pc) async {
  try {
    await pc.close().timeout(const Duration(seconds: 3));
  } catch (error) {
    debugPrint('Call peer close failed: $error');
  }
  try {
    await pc.dispose();
  } catch (error) {
    debugPrint('Call peer dispose failed: $error');
  }
}
