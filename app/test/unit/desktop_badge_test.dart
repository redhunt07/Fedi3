import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'package:dbus/dbus.dart';
import 'package:fedi3/services/app_activity.dart';
import 'package:fedi3/services/desktop_badge.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart' show decodeImageFromList;
import 'package:flutter_test/flutter_test.dart';

Future<Color> _pixel(Image image, int x, int y) async {
  final bytes =
      (await image.toByteData(format: ImageByteFormat.rawStraightRgba))!;
  final at = (y * image.width + x) * 4;
  return Color.fromARGB(bytes.getUint8(at + 3), bytes.getUint8(at),
      bytes.getUint8(at + 1), bytes.getUint8(at + 2));
}

void main() {
  test('nothing unread has no label, and a large number is cut', () {
    expect(DesktopBadge.labelOf(0), '');
    expect(DesktopBadge.labelOf(7), '7');
    expect(DesktopBadge.labelOf(99), '99');
    expect(DesktopBadge.labelOf(100), '99+');
  });

  test('the docks get the number, and hide it at zero', () {
    expect(launcherUpdate('fedi3.desktop', 3), [
      const DBusString('application://fedi3.desktop'),
      DBusDict.stringVariant({
        'count': const DBusInt64(3),
        'count-visible': const DBusBoolean(true),
      }),
    ]);
    expect(
        launcherUpdate('fedi3.desktop', 0).last,
        DBusDict.stringVariant({
          'count': const DBusInt64(0),
          'count-visible': const DBusBoolean(false),
        }));
  });

  test('an AppImage added to the menu is found under its own name', () {
    final home = Directory.systemTemp.createTempSync('fedi3-badge');
    addTearDown(() => home.deleteSync(recursive: true));
    final folder = Directory('${home.path}/.local/share/applications')
      ..createSync(recursive: true);
    File('${folder.path}/appimagekit_0a1b-Fedi3.desktop').createSync();
    File('${folder.path}/other.desktop').createSync();
    expect(
        launcherDesktopFiles({'HOME': home.path, 'XDG_DATA_DIRS': '/nowhere:'}),
        [
          'org.fedi3.client.desktop',
          'fedi3.desktop',
          'appimagekit_0a1b-Fedi3.desktop',
        ]);
  });

  testWidgets('the badge is drawn over the corner of the tray icon',
      (tester) async {
    await tester.runAsync(() async {
      for (final label in ['3', '12', '99+']) {
        final address =
            await drawBadgedIcon('assets/branding/tray_icon.png', label);
        final png = base64Decode(address.split(',').last);
        final image = await decodeImageFromList(png);
        expect((image.width, image.height), (64, 64));
        expect(await _pixel(image, 43, 40), const Color(0xFFE53935));
        expect((await _pixel(image, 1, 62)).a, 0);
      }
    });
  });

  testWidgets('a window behind others is not in use, a phone below a prompt is',
      (tester) async {
    addTearDown(() => AppActivity.update(AppLifecycleState.resumed));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    AppActivity.update(AppLifecycleState.inactive);
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    expect(AppActivity.inUse, isFalse);
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    expect(AppActivity.inUse, isTrue);
    debugDefaultTargetPlatformOverride = null;
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });
}
