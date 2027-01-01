/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:camera_platform_interface/camera_platform_interface.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

/// The camera of a phone, which writes its recordings in [folder] like the
/// real one.
class FakeCamera extends CameraPlatform {
  FakeCamera(this.folder);

  final Directory folder;
  final List<String> calls = [];

  /// Completes when the first picture is recorded.
  Completer<void> firstPicture = Completer()..complete();

  /// The recording has lost its camera and never ends.
  bool stuck = false;

  File? _file;
  final _events = StreamController<CameraInitializedEvent>.broadcast();

  @override
  Future<List<CameraDescription>> availableCameras() async => const [
        CameraDescription(
            name: 'front',
            lensDirection: CameraLensDirection.front,
            sensorOrientation: 270),
      ];

  @override
  Future<int> createCameraWithSettings(
          CameraDescription description, MediaSettings mediaSettings) async =>
      1;

  @override
  Stream<CameraInitializedEvent> onCameraInitialized(int cameraId) =>
      _events.stream;
  @override
  Stream<CameraErrorEvent> onCameraError(int cameraId) =>
      StreamController<CameraErrorEvent>.broadcast().stream;
  @override
  Stream<DeviceOrientationChangedEvent> onDeviceOrientationChanged() =>
      StreamController<DeviceOrientationChangedEvent>.broadcast().stream;

  @override
  Future<void> initializeCamera(int cameraId,
      {ImageFormatGroup imageFormatGroup = ImageFormatGroup.unknown}) async {
    _events.add(const CameraInitializedEvent(
        1, 720, 480, ExposureMode.auto, true, FocusMode.auto, true));
  }

  @override
  Future<void> startVideoCapturing(VideoCaptureOptions options) async {
    calls.add('start');
    _file = File('${folder.path}/REC1.mp4')..writeAsBytesSync([1, 2, 3]);
    await firstPicture.future;
  }

  @override
  Future<XFile> stopVideoRecording(int cameraId) async {
    calls.add('stop');
    if (stuck) await Completer<void>().future;
    return XFile(_file!.path);
  }

  @override
  Widget buildPreview(int cameraId) => const SizedBox.expand();
  @override
  Future<void> lockCaptureOrientation(
      int cameraId, DeviceOrientation orientation) async {}
  @override
  Future<void> setFlashMode(int cameraId, FlashMode mode) async {}

  @override
  Future<XFile> takePicture(int cameraId) async {
    calls.add('photo');
    // The smallest picture, so that it can be shown.
    final file = File('${folder.path}/CAP1.jpg')
      ..writeAsBytesSync(base64Decode(
          'R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'));
    return XFile(file.path);
  }

  @override
  Future<void> dispose(int cameraId) async => calls.add('dispose');
}

/// Uses a fake camera for this test.
FakeCamera useFakeCamera() {
  final folder = Directory.systemTemp.createTempSync('fedi3_camera');
  final before = CameraPlatform.instance;
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const paths = MethodChannel('plugins.flutter.io/path_provider');
  messenger.setMockMethodCallHandler(paths, (_) async => folder.path);
  addTearDown(() {
    messenger.setMockMethodCallHandler(paths, null);
    CameraPlatform.instance = before;
    folder.deleteSync(recursive: true);
  });
  final camera = FakeCamera(folder);
  CameraPlatform.instance = camera;
  return camera;
}
