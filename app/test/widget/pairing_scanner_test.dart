/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:camera_platform_interface/camera_platform_interface.dart';
import 'package:fedi3/model/contact_key.dart';
import 'package:fedi3/services/pairing_links.dart';
import 'package:fedi3/ui/widgets/pairing_scanner.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

/// The back camera of an Android phone, pointed at [frame].
class _BackCamera extends CameraPlatform {
  _BackCamera(this.frame);

  final CameraImageData frame;
  final _ready = StreamController<CameraInitializedEvent>.broadcast();

  @override
  Future<List<CameraDescription>> availableCameras() async => const [
        CameraDescription(
            name: 'back',
            lensDirection: CameraLensDirection.back,
            sensorOrientation: 90),
      ];

  @override
  Future<int> createCameraWithSettings(
          CameraDescription description, MediaSettings mediaSettings) async =>
      1;

  @override
  Stream<CameraInitializedEvent> onCameraInitialized(int cameraId) =>
      _ready.stream;
  @override
  Stream<CameraErrorEvent> onCameraError(int cameraId) =>
      StreamController<CameraErrorEvent>.broadcast().stream;
  @override
  Stream<DeviceOrientationChangedEvent> onDeviceOrientationChanged() =>
      StreamController<DeviceOrientationChangedEvent>.broadcast().stream;

  @override
  Future<void> initializeCamera(int cameraId,
      {ImageFormatGroup imageFormatGroup = ImageFormatGroup.unknown}) async {
    _ready.add(CameraInitializedEvent(
        1,
        frame.width.toDouble(),
        frame.height.toDouble(),
        ExposureMode.auto,
        true,
        FocusMode.auto,
        true));
  }

  @override
  bool supportsImageStreaming() => true;
  @override
  Stream<CameraImageData> onStreamedFrameAvailable(int cameraId,
          {CameraImageStreamOptions? options}) =>
      Stream.periodic(const Duration(milliseconds: 33), (_) => frame);

  @override
  Future<double> getMinZoomLevel(int cameraId) async => 1;
  @override
  Future<double> getMaxZoomLevel(int cameraId) async => 4;
  @override
  Future<void> setZoomLevel(int cameraId, double zoom) async {}
  @override
  Future<void> setFlashMode(int cameraId, FlashMode mode) async {}
  @override
  Widget buildPreview(int cameraId) => const SizedBox.expand();
  @override
  Future<void> dispose(int cameraId) async {}
}

/// A 1280x720 frame with [data] in the middle, as wide as [part] of the
/// narrow side of the picture, or in a [corner]. Rows are padded, as on many phones.
CameraImageData _frameOf(String data, double part, {bool corner = false}) {
  const width = 1280, height = 720, stride = 1344;
  final qr = QrImage(
      QrCode.fromData(data: data, errorCorrectLevel: QrErrorCorrectLevel.L));
  final luma = Uint8List(stride * height)..fillRange(0, stride * height, 170);
  final side = (height * part).round();
  final modules = qr.moduleCount + 8; // with the white border
  final left = corner ? 100 : (width - side) ~/ 2;
  final top = corner ? 100 : (height - side) ~/ 2;
  for (var y = 0; y < side; y++) {
    for (var x = 0; x < side; x++) {
      final row = y * modules ~/ side - 4, col = x * modules ~/ side - 4;
      final dark = row >= 0 &&
          col >= 0 &&
          row < qr.moduleCount &&
          col < qr.moduleCount &&
          qr.isDark(row, col);
      luma[(top + y) * stride + left + x] = dark ? 40 : 215;
    }
  }
  final chroma = Uint8List(stride ~/ 2 * height ~/ 2)
    ..fillRange(0, stride ~/ 2 * height ~/ 2, 128);
  CameraImagePlane plane(Uint8List bytes, int rowStride) =>
      CameraImagePlane(bytes: bytes, bytesPerRow: rowStride, bytesPerPixel: 1);
  return CameraImageData(
    format: const CameraImageFormat(ImageFormatGroup.yuv420, raw: 35),
    width: width,
    height: height,
    planes: [
      plane(luma, stride),
      plane(chroma, stride ~/ 2),
      plane(chroma, stride ~/ 2),
    ],
  );
}

void main() {
  final secret = '0123456789abcdef' * 2;
  final codes = {
    'login': PairingLinks.offer(
            relayBase: 'https://relay.example.test:8443', code: secret)
        .toString(),
    'computer': PairingLinks.request(secret).toString(),
    'verify': SafetyCode.encode(
        number: '0123456789' * 6,
        selfActor: 'https://alice.relay.example.test/users/alice'),
    'invite': 'https://relay.example.test/invite/alice',
  };

  Future<void> check(
      WidgetTester tester, String data, CameraImageData frame) async {
    tester.view.physicalSize = const Size(412, 892);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final before = CameraPlatform.instance;
    CameraPlatform.instance = _BackCamera(frame);
    addTearDown(() => CameraPlatform.instance = before);

    String? read;
    await tester.runAsync(() async {
      await tester.pumpWidget(MaterialApp(
        home: PairingScanner(enabled: true, onCode: (code) => read = code),
      ));
      for (var i = 0; i < 100 && read == null; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 50));
        await tester.pump();
      }
      await tester.pumpWidget(const SizedBox());
      await Future<void>.delayed(const Duration(milliseconds: 100));
    });
    expect(read, data);
  }

  final android = TargetPlatformVariant.only(TargetPlatform.android);
  for (final MapEntry(key: name, value: data) in codes.entries) {
    // Far away, at a normal distance, and filling the width of the screen.
    for (final part in [0.35, 0.6, 0.95]) {
      testWidgets('reads the $name code at $part of the picture',
          (tester) => check(tester, data, _frameOf(data, part)),
          variant: android);
    }
  }

  testWidgets('reads a code away from the middle', (tester) async {
    final data = codes['login']!;
    await check(tester, data, _frameOf(data, 0.35, corner: true));
  }, variant: android);
}
