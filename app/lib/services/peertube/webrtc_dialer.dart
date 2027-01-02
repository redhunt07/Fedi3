/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../call/call_transport.dart';
import 'segment_peer.dart';
import 'swarm_tracker.dart';

/// Connects to the other viewers with WebRTC, like the page of PeerTube.
class WebRtcDialer implements PeerDialer {
  WebRtcDialer(List<String> stunServers)
      : _configuration = peerConfiguration([
          if (stunServers.isNotEmpty) {'urls': stunServers},
        ]);

  /// Whether this computer can open a connection. WebRTC also handles sound: on
  /// Linux it closes the whole app when no sound server answers it.
  static bool available({Map<String, String>? environment}) {
    if (!Platform.isLinux) return true;
    final env = environment ?? Platform.environment;
    if ((env['PULSE_SERVER'] ?? '').isNotEmpty) return true;
    final folder = env['PULSE_RUNTIME_PATH'] ??
        switch (env['XDG_RUNTIME_DIR']) {
          final runtime? => '$runtime/pulse',
          null => null,
        };
    return folder != null &&
        FileSystemEntity.typeSync('$folder/native') !=
            FileSystemEntityType.notFound;
  }

  final Map<String, dynamic> _configuration;
  final _open = <RTCPeerConnection>{};
  bool _closed = false;

  static const _gathering = Duration(seconds: 5);
  static const _connecting = Duration(seconds: 15);

  Future<RTCPeerConnection> _connection() async {
    if (_closed) throw StateError('The video was closed');
    final pc = await createPeerConnection(_configuration);
    if (_closed) {
      await disposePeer(pc);
      throw StateError('The video was closed');
    }
    _open.add(pc);
    return pc;
  }

  void _release(RTCPeerConnection pc) {
    if (_open.remove(pc)) unawaited(disposePeer(pc));
  }

  /// The tracker passes one message each way, so the addresses of this device
  /// go inside the description.
  Future<String> _describe(
    RTCPeerConnection pc,
    RTCSessionDescription description,
  ) async {
    final gathered = Completer<void>();
    pc.onIceGatheringState = (state) {
      if (state == RTCIceGatheringState.RTCIceGatheringStateComplete &&
          !gathered.isCompleted) {
        gathered.complete();
      }
    };
    await pc.setLocalDescription(description);
    await gathered.future.timeout(_gathering, onTimeout: () {});
    return (await pc.getLocalDescription())?.sdp ?? description.sdp!;
  }

  /// [link] once its channel is open.
  Future<PeerLink> _opened(RTCPeerConnection pc, Future<_WebRtcLink> link) =>
      link.then((link) async {
        await link.opened;
        return link;
      }).timeout(_connecting, onTimeout: () {
        _release(pc);
        throw TimeoutException('The other viewer did not answer');
      });

  @override
  Future<PeerOffer> offer() async {
    final pc = await _connection();
    try {
      final link = _WebRtcLink(
          pc,
          await pc.createDataChannel('webtorrent', RTCDataChannelInit()),
          () => _release(pc));
      final sdp = await _describe(pc, await pc.createOffer());
      return _WebRtcOffer(
        sdp,
        onAccept: (answer) async {
          try {
            await pc
                .setRemoteDescription(RTCSessionDescription(answer, 'answer'));
            return await _opened(pc, Future.value(link));
          } catch (_) {
            _release(pc);
            rethrow;
          }
        },
        onCancel: () => _release(pc),
      );
    } catch (_) {
      _release(pc);
      rethrow;
    }
  }

  @override
  Future<({String sdp, Future<PeerLink> link})> answer(String offer) async {
    final pc = await _connection();
    try {
      final link = Completer<_WebRtcLink>();
      pc.onDataChannel = (channel) {
        // At once: the other viewer speaks as soon as the channel opens.
        if (!link.isCompleted) {
          link.complete(_WebRtcLink(pc, channel, () => _release(pc)));
        }
      };
      await pc.setRemoteDescription(RTCSessionDescription(offer, 'offer'));
      final sdp = await _describe(pc, await pc.createAnswer());
      return (sdp: sdp, link: _opened(pc, link.future));
    } catch (_) {
      _release(pc);
      rethrow;
    }
  }

  @override
  void close() {
    _closed = true;
    for (final pc in _open.toList()) {
      _release(pc);
    }
  }
}

class _WebRtcOffer implements PeerOffer {
  _WebRtcOffer(this.sdp, {required this.onAccept, required this.onCancel});

  @override
  final String sdp;
  final Future<PeerLink> Function(String answer) onAccept;
  final void Function() onCancel;

  @override
  Future<PeerLink> accept(String answer) => onAccept(answer);

  @override
  void cancel() => onCancel();
}

class _WebRtcLink implements PeerLink {
  _WebRtcLink(RTCPeerConnection pc, this._channel, this._release) {
    _channel.onMessage = (message) {
      // The protocol has no text, and a closed controller takes nothing.
      if (message.isBinary && !_messages.isClosed) {
        _messages.add(message.binary);
      }
    };
    void look(RTCDataChannelState? state) {
      if (state == RTCDataChannelState.RTCDataChannelOpen) {
        if (!_opened.isCompleted) _opened.complete();
      } else if (state == RTCDataChannelState.RTCDataChannelClosed) {
        close();
      }
    }

    _channel.onDataChannelState = look;
    look(_channel.state);
    pc.onIceConnectionState = (state) {
      if (const {
        RTCIceConnectionState.RTCIceConnectionStateFailed,
        RTCIceConnectionState.RTCIceConnectionStateDisconnected,
        RTCIceConnectionState.RTCIceConnectionStateClosed,
      }.contains(state)) {
        close();
      }
    };
  }

  final RTCDataChannel _channel;
  final void Function() _release;

  /// Keeps what arrives before somebody listens: peers speak first.
  final _messages = StreamController<Uint8List>();
  final _closed = Completer<void>();
  final _opened = Completer<void>()..future.ignore();

  Future<void> get opened => _opened.future;

  @override
  Stream<Uint8List> get messages => _messages.stream;

  @override
  Future<void> get closed => _closed.future;

  @override
  Future<void> send(Uint8List message) =>
      _channel.send(RTCDataChannelMessage.fromBinary(message));

  @override
  Future<int> waiting() async {
    try {
      return await _channel.getBufferedAmount();
    } on MissingPluginException {
      // Linux and Windows only tell it by themselves.
      return _channel.bufferedAmount ?? 0;
    }
  }

  @override
  void close() {
    if (_closed.isCompleted) return;
    _closed.complete();
    if (!_opened.isCompleted) {
      _opened.completeError(StateError('The other viewer cannot be reached'));
    }
    unawaited(_messages.close());
    _release();
  }
}
