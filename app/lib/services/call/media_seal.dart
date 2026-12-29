/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

/// A second layer of encryption on the audio and video of one connection.
///
/// WebRTC protects media with DTLS, whose key exchange a quantum computer could
/// undo on a recording made today. The key used here travels in the call signals,
/// which are chat messages (X25519 + ML-KEM-768), so each frame is encrypted with
/// AES-GCM under a key that was never agreed with elliptic curves alone.
///
/// Both sides must take part: a client that cannot, or is older, is told nothing
/// and the call goes on as before.
class MediaSeal {
  MediaSeal._(this.keyB64, this._keys);

  /// What the other side needs to open the frames.
  final String keyB64;
  final KeyProvider _keys;
  final Map<String, FrameCryptor> _cryptors = {};
  bool _closed = false;

  static const _salt = 'fedi3-call-media/v1';

  /// A new key for a connection this side offers.
  static Future<MediaSeal?> offer() {
    final random = Random.secure();
    return _with(
        Uint8List.fromList(List<int>.generate(32, (_) => random.nextInt(256))));
  }

  /// The key the other side sent with its offer.
  static Future<MediaSeal?> accept(Object? keyB64) async {
    if (keyB64 is! String) return null;
    try {
      final key = base64Decode(keyB64);
      return key.length == 32 ? await _with(key) : null;
    } on FormatException {
      return null;
    }
  }

  /// Null where this platform cannot encrypt frames.
  static Future<MediaSeal?> _with(Uint8List key) async {
    try {
      final keys = await frameCryptorFactory.createDefaultKeyProvider(
        KeyProviderOptions(
          sharedKey: true,
          ratchetSalt: Uint8List.fromList(utf8.encode(_salt)),
          ratchetWindowSize: 0,
          // Nothing leaves in clear, and nothing in clear is played.
          discardFrameWhenCryptorNotReady: true,
        ),
      );
      await keys.setSharedKey(key: key);
      return MediaSeal._(base64Encode(key), keys);
    } catch (error) {
      debugPrint('Call media encryption not available: $error');
      return null;
    }
  }

  /// Encrypts every section of [pc], those added since the last time too.
  /// False when one could not be: the caller must then [close] this, so that the
  /// two sides do not end up with some sections encrypted and some not.
  Future<bool> protect(RTCPeerConnection pc, String peer) async {
    if (_closed) return false;
    try {
      for (final section in await pc.getTransceivers()) {
        final sender = section.sender;
        final receiver = section.receiver;
        _cryptors['s:${sender.senderId}'] ??= await _enabled(
            await frameCryptorFactory.createFrameCryptorForRtpSender(
          participantId: 'out-$peer-${sender.senderId}',
          sender: sender,
          algorithm: Algorithm.kAesGcm,
          keyProvider: _keys,
        ));
        _cryptors['r:${receiver.receiverId}'] ??= await _enabled(
            await frameCryptorFactory.createFrameCryptorForRtpReceiver(
          participantId: 'in-$peer-${receiver.receiverId}',
          receiver: receiver,
          algorithm: Algorithm.kAesGcm,
          keyProvider: _keys,
        ));
      }
      return true;
    } catch (error) {
      debugPrint('Call media not encrypted: $error');
      return false;
    }
  }

  static Future<FrameCryptor> _enabled(FrameCryptor cryptor) async {
    await cryptor.setKeyIndex(0);
    await cryptor.setEnabled(true);
    return cryptor;
  }

  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    for (final cryptor in _cryptors.values) {
      try {
        await cryptor.setEnabled(false);
        await cryptor.dispose();
      } catch (_) {
        // The connection it belonged to is already gone.
      }
    }
    _cryptors.clear();
    try {
      await _keys.dispose();
    } catch (_) {
      // Already released with the connection.
    }
  }
}
