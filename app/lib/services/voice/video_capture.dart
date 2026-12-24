/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:camera/camera.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../core/core_api.dart';
import '../../model/ui_prefs.dart';
import '../call/call_media.dart';
import '../call/call_transport.dart';
import '../call_media_policy.dart';
import 'note_file.dart';

/// Why a video message cannot be recorded.
enum CaptureProblem { denied, noCamera, failed }

class CaptureException implements Exception {
  const CaptureException(this.problem, [this.detail]);

  final CaptureProblem problem;
  final Object? detail;

  @override
  String toString() => 'CaptureException(${problem.name}, $detail)';
}

/// Camera and microphone that record one video message.
abstract class VideoCapture {
  /// Phones and Macs write the file with the encoder of the system. On Linux
  /// and Windows no library of the app does, and the core records.
  factory VideoCapture(CoreApi api, UiPrefs prefs) =>
      switch (defaultTargetPlatform) {
        TargetPlatform.linux ||
        TargetPlatform.windows =>
          CoreVideoCapture(api, prefs),
        _ => CameraVideoCapture(),
      };

  /// Extension of the file that [stop] returns.
  String get extension;

  /// Opens the devices and starts to record. Throws a [CaptureException].
  Future<void> start();

  /// What the camera sees, as large as its parent.
  Widget preview();

  /// Whether there is another camera to change to while recording.
  bool get canFlip;
  Future<void> flip();

  /// Ends the recording. Null when nothing was recorded.
  Future<Uint8List?> stop();

  /// Gives the devices back and deletes what was recorded.
  Future<void> dispose();
}

class CameraVideoCapture implements VideoCapture {
  CameraController? _camera;
  List<CameraDescription> _cameras = const [];
  Future<void>? _starting;
  DateTime? _startedAt;
  bool _recording = false;
  bool _closed = false;

  /// CameraX never ends a recording whose camera the system took away.
  static const _closeWithin = Duration(seconds: 5);

  @override
  String get extension => 'mp4';

  @override
  Future<void> start() => _starting = _start();

  Future<void> _start() async {
    try {
      _cameras = await availableCameras();
      if (_cameras.isEmpty) {
        throw const CaptureException(CaptureProblem.noCamera);
      }
      final front = _cameras
          .where((c) => c.lensDirection == CameraLensDirection.front)
          .firstOrNull;
      final camera = CameraController(
        front ?? _cameras.first,
        // 480p is sharp in a circle as large as a hand, and light.
        ResolutionPreset.medium,
        videoBitrate: 1500000,
        audioBitrate: 96000,
      );
      _camera = camera;
      await camera.initialize();
      if (_closed) return;
      _startedAt = DateTime.now();
      await camera.startVideoRecording();
      _recording = true;
    } on CameraException catch (error) {
      final denied = error.code.contains('AccessDenied') ||
          error.code.contains('AccessRestricted');
      throw CaptureException(
          denied ? CaptureProblem.denied : CaptureProblem.failed, error);
    }
  }

  @override
  Widget preview() {
    final camera = _camera;
    final size = camera?.value.previewSize;
    if (camera == null || size == null) return const SizedBox.shrink();
    // The size is the one of the sensor, which lies on its side in a phone.
    final upright = callOnMobile &&
        camera.value.deviceOrientation.index % 2 ==
            DeviceOrientation.portraitUp.index % 2;
    return FittedBox(
      fit: BoxFit.cover,
      clipBehavior: Clip.hardEdge,
      child: SizedBox(
        width: upright ? size.height : size.width,
        height: upright ? size.width : size.height,
        child: CameraPreview(camera),
      ),
    );
  }

  CameraDescription? get _other {
    final now = _camera?.description.lensDirection;
    return _cameras.where((c) => c.lensDirection != now).firstOrNull;
  }

  @override
  bool get canFlip => callOnMobile && _recording && _other != null;

  @override
  Future<void> flip() async {
    final other = _other;
    if (other != null) await _camera?.setDescription(other);
  }

  @override
  Future<Uint8List?> stop() async {
    if (!_recording) return null;
    _recording = false;
    final file = await _camera?.stopVideoRecording().timeout(_closeWithin);
    _startedAt = null;
    return file == null ? null : NoteFile(file.path).take();
  }

  @override
  Future<void> dispose() async {
    _closed = true;
    try {
      // A recording that is just starting would go on without the camera.
      await _starting?.timeout(_closeWithin);
      // Also deletes the file.
      await stop();
    } catch (error) {
      debugPrint('Video recording not closed: $error');
    }
    final camera = _camera;
    _camera = null;
    await camera?.dispose();
    final startedAt = _startedAt;
    _startedAt = null;
    if (startedAt != null) await NoteFile.deleteCameraFiles(startedAt);
  }
}

/// Sends camera and microphone to the core of this computer, which writes the
/// file.
class CoreVideoCapture implements VideoCapture {
  CoreVideoCapture(this._api, UiPrefs prefs) : _media = CallMedia(prefs);

  final CoreApi _api;
  final CallMedia _media;
  RTCPeerConnection? _pc;
  bool _recording = false;
  bool _closed = false;

  static const _connectWithin = Duration(seconds: 10);

  @override
  String get extension => 'webm';

  @override
  Future<void> start() async {
    try {
      if (!await _media.open(video: true)) return;
    } catch (error) {
      throw CaptureException(CaptureProblem.failed, error);
    }
    if (_media.camera == null) {
      throw const CaptureException(CaptureProblem.noCamera);
    }
    try {
      await _connect();
    } on CaptureException {
      rethrow;
    } catch (error) {
      throw CaptureException(CaptureProblem.failed, error);
    }
  }

  Future<void> _connect() async {
    final offer = await _api.startVideoNote();
    _recording = true;
    if (_closed) return;
    final pc = _pc = await createPeerConnection(peerConfiguration(const []));
    final connected = Completer<void>();
    pc.onConnectionState = (state) {
      if (connected.isCompleted) return;
      if (state == RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
        connected.complete();
      } else if (state == RTCPeerConnectionState.RTCPeerConnectionStateFailed) {
        connected.completeError(
            const CaptureException(CaptureProblem.failed, 'not connected'));
      }
    };
    final stream = _media.stream!;
    for (final track in [_media.mic, _media.camera].nonNulls) {
      final sender = await pc.addTrack(track, stream);
      await CallMediaPolicy.tuneSender(sender,
          video: track.kind == 'video', group: false);
    }
    await pc.setRemoteDescription(
        RTCSessionDescription(withStartBitrate(offer), 'offer'));
    final gatherer = CandidateGatherer(pc, (_) {});
    final answer = await gatherer.apply(await pc.createAnswer());
    final candidates = await _api.answerVideoNote(answer.sdp ?? '');
    for (final candidate in candidates) {
      await pc.addCandidate(RTCIceCandidate(
        candidate['candidate']?.toString(),
        candidate['sdpMid']?.toString(),
        (candidate['sdpMLineIndex'] as num?)?.toInt() ?? 0,
      ));
    }
    await connected.future.timeout(_connectWithin);
    if (_media.mic != null) await _microphoneReady(pc);
    await _api.recordVideoNote();
  }

  /// The microphone opens with the connection, and some take over a second:
  /// the first words would be lost.
  static Future<void> _microphoneReady(RTCPeerConnection pc) async {
    final waited = Stopwatch()..start();
    while (waited.elapsed < const Duration(seconds: 3)) {
      final stats = await pc.getStats();
      if (stats.any((report) =>
          report.type == 'outbound-rtp' &&
          report.values['kind'] == 'audio' &&
          (num.tryParse('${report.values['packetsSent']}') ?? 0) > 0)) {
        return;
      }
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
  }

  /// A call starts with a poor picture and improves as it measures the network.
  /// Here there is no network, and the first second is part of the message.
  @visibleForTesting
  static String withStartBitrate(String sdp) {
    const bitrate = 'x-google-start-bitrate='
        '${CallMediaPolicy.videoBitrateOneToOne ~/ 1000}';
    final lines = sdp.split('\r\n');
    final result = <String>[];
    var video = false;
    for (final line in lines) {
      if (line.startsWith('m=')) video = line.startsWith('m=video');
      if (!video) {
        result.add(line);
        continue;
      }
      if (line.startsWith('a=fmtp:') && !line.contains('apt=')) {
        result.add('$line;$bitrate');
        continue;
      }
      result.add(line);
      final codec = RegExp(r'^a=rtpmap:(\d+) (VP8|VP9|H264|AV1)/')
          .firstMatch(line)
          ?.group(1);
      if (codec != null &&
          !lines.any((other) => other.startsWith('a=fmtp:$codec '))) {
        result.add('a=fmtp:$codec $bitrate');
      }
    }
    return result.join('\r\n');
  }

  @override
  Widget preview() => RTCVideoView(
        _media.renderer,
        mirror: true,
        objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
      );

  @override
  bool get canFlip => false;

  @override
  Future<void> flip() async {}

  @override
  Future<Uint8List?> stop() async {
    if (!_recording) return null;
    _recording = false;
    return _api.finishVideoNote();
  }

  @override
  Future<void> dispose() async {
    if (_closed) return;
    _closed = true;
    final pc = _pc;
    _pc = null;
    if (_recording) {
      _recording = false;
      try {
        await _api.cancelVideoNote();
      } catch (error) {
        debugPrint('Video recording not cancelled: $error');
      }
    }
    if (pc != null) await disposePeer(pc);
    await _media.close();
  }
}
