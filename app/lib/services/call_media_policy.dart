/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_webrtc/flutter_webrtc.dart';

/// Codec and bitrate policy for WebRTC calls.
///
/// The goal is to improve networking without degrading the media:
/// - audio stays on Opus at 48 kHz with in-band FEC and a speech-optimised
///   bitrate, captured as a single mono channel;
/// - video is captured at 720p and the per-peer encoder caps keep 1:1 calls at
///   full quality while group calls downscale instead of dropping frames;
/// - screen sharing keeps resolution priority so text stays readable.
///
/// WebRTC negotiates H.264/VP8/VP9 for video; no codec is forced there so the
/// platform hardware encoder and the RTX (retransmission) codecs stay intact.
class CallMediaPolicy {
  /// Opus voice bitrate for a 1:1 call.
  static const int audioBitrateOneToOne = 32000;

  /// Per-peer audio bitrate for mesh group calls.
  static const int audioBitrateGroup = 24000;

  /// 1:1 video bitrate (720p30).
  static const int videoBitrateOneToOne = 1500000;

  /// Per-peer video bitrate for mesh group calls (downscaled).
  static const int videoBitrateGroup = 500000;

  /// Screen-share bitrate: higher so shared text/UI stays legible.
  static const int screenShareBitrate = 2500000;

  static const int captureWidth = 1280;
  static const int captureHeight = 720;
  static const int captureFps = 30;

  /// Capture constraints for the microphone.
  ///
  /// Mono 48 kHz halves the audio payload versus stereo without any loss for
  /// voice; echo cancellation, noise suppression and auto gain stay enabled.
  static Map<String, dynamic> audioConstraints({
    required bool desktop,
    String? inputDeviceId,
  }) {
    final constraints = <String, dynamic>{
      'channelCount': 1,
      'sampleRate': 48000,
      'echoCancellation': true,
      'noiseSuppression': true,
      'autoGainControl': true,
    };
    if (desktop && inputDeviceId != null && inputDeviceId.isNotEmpty) {
      constraints['optional'] = [
        {'sourceId': inputDeviceId}
      ];
    }
    return constraints;
  }

  /// Camera constraints for video calls and video notes.
  static Map<String, dynamic> videoConstraints() => {
        'facingMode': 'user',
        'width': captureWidth,
        'height': captureHeight,
        'frameRate': captureFps,
      };

  /// Preferred audio codecs, Opus first with in-band FEC.
  static List<RTCRtpCodecCapability> audioCodecPreferences() => [
        RTCRtpCodecCapability(
          mimeType: 'audio/opus',
          clockRate: 48000,
          channels: 2,
          sdpFmtpLine: 'minptime=10;useinbandfec=1',
        ),
        RTCRtpCodecCapability(mimeType: 'audio/PCMU', clockRate: 8000),
        RTCRtpCodecCapability(mimeType: 'audio/PCMA', clockRate: 8000),
      ];

  /// Ask the peer connection to put Opus first on every audio transceiver.
  ///
  /// Wrapped in try/catch: a platform that rejects preferences keeps the
  /// default WebRTC codec order instead of failing the call.
  static Future<void> preferAudioCodec(RTCPeerConnection pc) async {
    try {
      final prefs = audioCodecPreferences();
      for (final transceiver in await pc.getTransceivers()) {
        if (transceiver.sender.track?.kind == 'audio') {
          await transceiver.setCodecPreferences(prefs);
        }
      }
    } catch (_) {
      // Default negotiation already prefers Opus on every supported platform.
    }
  }

  /// Apply per-sender bitrate/framerate caps after a track is attached.
  static Future<void> tuneSender(
    RTCRtpSender sender, {
    required bool video,
    required bool group,
    bool screenShare = false,
  }) async {
    try {
      final params = sender.parameters;
      final encodings = params.encodings;
      if (encodings == null || encodings.isEmpty) return;
      for (final encoding in encodings) {
        if (video) {
          encoding.maxBitrate = screenShare
              ? screenShareBitrate
              : (group ? videoBitrateGroup : videoBitrateOneToOne);
          encoding.maxFramerate = screenShare ? 15 : (group ? 24 : captureFps);
          if (group && !screenShare) {
            encoding.scaleResolutionDownBy = 1.5;
          }
          encoding.priority = RTCPriorityType.high;
        } else {
          encoding.maxBitrate =
              group ? audioBitrateGroup : audioBitrateOneToOne;
          encoding.priority = RTCPriorityType.high;
        }
      }
      if (video) {
        params.degradationPreference = screenShare
            ? RTCDegradationPreference.MAINTAIN_RESOLUTION
            : RTCDegradationPreference.BALANCED;
      }
      await sender.setParameters(params);
    } catch (_) {
      // Parameters can be rejected before negotiation; defaults stay in place.
    }
  }
}
