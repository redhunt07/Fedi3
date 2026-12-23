/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';

import '../../model/ui_prefs.dart';
import '../audio_devices.dart';
import '../call_media_policy.dart';
import '../screen_share_service.dart';

bool get callOnMobile =>
    defaultTargetPlatform == TargetPlatform.android ||
    defaultTargetPlatform == TargetPlatform.iOS;

/// Microphone, camera, screen and speaker of this device during a call.
///
/// It knows nothing about the other participants: the transports take the
/// tracks from here and send them.
class CallMedia {
  CallMedia(this._prefs);

  final UiPrefs _prefs;
  final RTCVideoRenderer renderer = RTCVideoRenderer();
  MediaStream? _stream;
  MediaStream? _cameraStream;
  MediaStream? _screen;
  bool _rendererReady = false;
  bool _closed = false;

  MediaStreamTrack? mic;
  MediaStreamTrack? camera;
  bool micOn = true;
  bool cameraOn = false;
  bool frontCamera = true;
  bool speakerOn = false;

  /// Stream the tracks are announced with.
  MediaStream? get stream => _stream;
  bool get sharing => _screen != null;
  MediaStreamTrack? get screenVideo => _first(_screen?.getVideoTracks());
  MediaStreamTrack? get screenAudio => _first(_screen?.getAudioTracks());

  /// What the others see of this device now, if anything.
  MediaStreamTrack? get outgoingVideo => screenVideo ?? camera;

  static MediaStreamTrack? _first(List<MediaStreamTrack>? tracks) =>
      tracks == null || tracks.isEmpty ? null : tracks.first;

  /// Opens the microphone, and the camera for a video call. A camera that is
  /// missing or in use does not prevent the call. False when the call was
  /// closed in the meantime.
  Future<bool> open({required bool video}) async {
    await renderer.initialize();
    if (_closed) {
      await renderer.dispose();
      return false;
    }
    _rendererReady = true;
    final audio = CallMediaPolicy.audioConstraints(
      desktop: !callOnMobile,
      inputDeviceId: callOnMobile ? null : await _selectDevices(),
    );
    MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        'audio': audio,
        'video': video ? CallMediaPolicy.videoConstraints() : false,
      });
    } catch (_) {
      if (!video || _closed) rethrow;
      stream = await navigator.mediaDevices
          .getUserMedia({'audio': audio, 'video': false});
    }
    if (_closed) {
      await _release(stream);
      return false;
    }
    _stream = stream;
    mic = _first(stream.getAudioTracks());
    camera = _first(stream.getVideoTracks());
    cameraOn = camera != null;
    speakerOn = video;
    _showLocal();
    await _applySpeaker();
    return true;
  }

  /// Selects the speaker and microphone of the audio settings, or the system
  /// defaults: the native bridge keeps the devices of an earlier call.
  Future<String?> _selectDevices() async {
    try {
      final output = _prefs.audioOutputDeviceId.isNotEmpty
          ? _prefs.audioOutputDeviceId
          : await AudioDevices.defaultOutputId();
      if (output != null) await Helper.selectAudioOutput(output);
    } catch (_) {
      // A removed device falls back to the system default.
    }
    try {
      final input = _prefs.audioInputDeviceId.isNotEmpty
          ? _prefs.audioInputDeviceId
          : await AudioDevices.defaultInputId();
      if (input != null) await Helper.selectAudioInput(input);
      return input;
    } catch (_) {
      return null;
    }
  }

  void _showLocal() {
    if (!_rendererReady || _closed) return;
    renderer.srcObject = _screen ?? _cameraStream ?? _stream;
  }

  void setMic(bool on) {
    micOn = on;
    mic?.enabled = on;
  }

  /// Turns the camera on or off. True when a new track was opened, which the
  /// transport has to send.
  Future<bool> setCamera(bool on) async {
    final known = camera;
    if (known != null || !on) {
      cameraOn = on && known != null;
      known?.enabled = cameraOn;
      return false;
    }
    final stream = await navigator.mediaDevices.getUserMedia({
      'audio': false,
      'video': CallMediaPolicy.videoConstraints(),
    });
    if (_closed) {
      await _release(stream);
      return false;
    }
    _cameraStream = stream;
    camera = _first(stream.getVideoTracks());
    cameraOn = camera != null;
    _showLocal();
    return cameraOn;
  }

  /// Switches between the front and back camera on phones.
  Future<void> switchCamera() async {
    final track = camera;
    if (track == null) return;
    // Android returns the new facing direction, not a success flag: false
    // means the rear camera is active. Native failures raise an exception.
    frontCamera = await Helper.switchCamera(track);
  }

  Future<void> setSpeaker(bool on) async {
    speakerOn = on;
    await _applySpeaker();
  }

  Future<void> _applySpeaker() async {
    if (!callOnMobile) return;
    try {
      // A headset wins over both the loudspeaker and the earpiece.
      if (speakerOn) {
        await Helper.setSpeakerphoneOnButPreferBluetooth();
      } else {
        await Helper.setSpeakerphoneOn(false);
      }
    } catch (error) {
      debugPrint('Call audio route: $error');
    }
  }

  /// Asks for a screen or window to share. False when the user cancels.
  Future<bool> startScreen({required VoidCallback onStopped}) async {
    // Android needs the mediaProjection foreground service before the
    // projection is created, otherwise getDisplayMedia kills the process.
    if (!await ScreenShareService.prepare()) return false;
    try {
      final stream = await navigator.mediaDevices
          .getDisplayMedia({'video': true, 'audio': true});
      if (_closed) {
        await _release(stream);
        return false;
      }
      _screen = stream;
    } catch (_) {
      await ScreenShareService.stop();
      rethrow;
    }
    // The system has its own button to stop sharing.
    screenVideo?.onEnded = onStopped;
    if (screenAudio != null) await _preferSeparateOutput();
    _showLocal();
    return true;
  }

  Future<void> stopScreen() async {
    final stream = _screen;
    _screen = null;
    if (stream == null) return;
    for (final track in stream.getTracks()) {
      track.onEnded = null;
    }
    await _release(stream);
    await ScreenShareService.stop();
    await _restoreOutput();
    _showLocal();
  }

  String? _outputToRestore;

  /// Moves the call away from the speaker captured as system audio.
  ///
  /// The Linux loopback captures the default sink, so a call playing on that
  /// sink is echoed back to the far end. When the user did not choose another
  /// output, the call moves to one for the duration of the share.
  Future<void> _preferSeparateOutput() async {
    if (defaultTargetPlatform != TargetPlatform.linux) return;
    final selected = _prefs.audioOutputDeviceId;
    final defaultId = await AudioDevices.defaultOutputId();
    if (defaultId == null) return;
    if (selected.isNotEmpty && selected != defaultId) return;
    AudioDeviceOption? target;
    for (final device in await AudioDevices.outputs()) {
      final label = device.label.toLowerCase();
      // The module lists the default device twice ("default: <name>" and
      // "<name>"); the alias points at the captured sink.
      if (device.id == defaultId || label.startsWith('default:')) continue;
      if (_headset.hasMatch(label)) {
        target = device;
        break;
      }
      if (!label.contains('hdmi') && !label.contains('digital')) {
        target ??= device;
      }
    }
    if (target == null) return;
    try {
      await Helper.selectAudioOutput(target.id);
      _outputToRestore = defaultId;
    } catch (_) {
      // Keep the default when the alternative cannot be selected.
    }
  }

  static final _headset = RegExp('headset|headphone|cuffie|auricolari|earbud');

  Future<void> _restoreOutput() async {
    final output = _outputToRestore;
    _outputToRestore = null;
    if (output == null) return;
    try {
      await Helper.selectAudioOutput(output);
    } catch (_) {
      // The device may have been unplugged during the share.
    }
  }

  static Future<void> _release(MediaStream stream) async {
    for (final track in stream.getTracks()) {
      await track.stop();
    }
    await stream.dispose();
  }

  /// Stops every capture at once and gives the devices back.
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    final streams = [_stream, _cameraStream, _screen].nonNulls.toList();
    final sharing = _screen != null;
    _stream = null;
    _cameraStream = null;
    _screen = null;
    await Future.wait([
      for (final stream in streams)
        _release(stream).catchError((Object error) {
          debugPrint('Call capture not released: $error');
        }),
    ]);
    // The foreground service must not outlive the share, or Android keeps
    // showing its notification after the call.
    await ScreenShareService.stop();
    if (sharing) await _restoreOutput();
    if (callOnMobile) {
      try {
        await Helper.setSpeakerphoneOn(false);
      } catch (_) {
        // The audio session is already gone.
      }
    }
    if (_rendererReady) {
      _rendererReady = false;
      await renderer.dispose();
    }
  }
}
