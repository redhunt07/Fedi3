/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' show ImageByteFormat, PictureRecorder;

import 'package:dbus/dbus.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/services.dart' show rootBundle;
import 'package:nativeapi/nativeapi.dart' as native;

import '../state/app_state.dart';
import 'desktop_tray.dart';

/// The number of unread notifications and chats on the icons of Fedi3: the one
/// on the taskbar or dock, and the one in the system tray.
///
/// Not every desktop shows both. The taskbar has no icon while the window is
/// closed into the tray, GNOME has no tray of its own, and an AppImage that
/// was never added to the menu has no taskbar icon that Linux can count on.
class DesktopBadge {
  DesktopBadge._();

  static AppState? _appState;
  static int _shown = 0;
  static bool _updating = false;

  /// Starts to follow [appState]. The tray may come later: it then begins with
  /// the number of that moment.
  static void follow(AppState appState) {
    if (!DesktopTray.supported) return;
    if (_appState != null) return;
    _appState = appState;
    appState.unreadChanges.addListener(() => unawaited(_update()));
    unawaited(_update());
  }

  static int countOf(AppState appState) =>
      appState.unreadNotifications + appState.unreadChats;

  /// Empty when there is nothing to show.
  static String labelOf(int count) => switch (count) {
        <= 0 => '',
        > 99 => '99+',
        _ => '$count',
      };

  static Future<void> _update() async {
    // One at a time: a number that changes meanwhile is drawn right after.
    if (_updating) return;
    _updating = true;
    try {
      while (_shown != countOf(_appState!)) {
        final count = _shown = countOf(_appState!);
        try {
          await _setTaskbar(count);
        } catch (error) {
          debugPrint('[badge] taskbar: $error');
        }
        try {
          await DesktopTray.setUnread(count);
        } catch (error) {
          debugPrint('[badge] tray: $error');
        }
      }
    } finally {
      _updating = false;
    }
  }

  static Future<void> _setTaskbar(int count) async {
    if (Platform.isLinux) return _LauncherEntry.update(count);
    DesktopTray.designateWindow();
    native.Application.instance.setBadgeLabel(labelOf(count));
  }
}

/// The counter that Plasma, Dash to Dock, Dash to Panel and the docks derived
/// from them (Ubuntu, Zorin OS) show on the icon of an application.
class _LauncherEntry {
  static DBusClient? _bus;
  static List<String>? _desktopFiles;

  static Future<void> update(int count) async {
    final files = _desktopFiles ??= launcherDesktopFiles(Platform.environment);
    // The bus stays open: the docks drop the counter of who leaves it.
    final bus = _bus ??= DBusClient.session();
    for (final file in files) {
      await bus.emitSignal(
        path: DBusObjectPath('/org/fedi3/client'),
        interface: 'com.canonical.Unity.LauncherEntry',
        name: 'Update',
        values: launcherUpdate(file, count),
      );
    }
  }
}

/// The docks know an application by the name of its desktop file, which changes
/// with the package: `org.fedi3.client` for Flatpak, `fedi3` for deb and AUR,
/// and a name of their own for the tools that add an AppImage to the menu.
@visibleForTesting
List<String> launcherDesktopFiles(Map<String, String> environment) {
  final home = environment['HOME'] ?? '';
  final dataHome = environment['XDG_DATA_HOME'] ?? '';
  final dataDirs = environment['XDG_DATA_DIRS'] ?? '';
  final folders = {
    if (dataHome.isNotEmpty)
      dataHome
    else if (home.isNotEmpty)
      '$home/.local/share',
    ...(dataDirs.isEmpty ? '/usr/local/share:/usr/share' : dataDirs).split(':'),
  };
  final found = {'org.fedi3.client.desktop', 'fedi3.desktop'};
  for (final folder in folders) {
    if (folder.isEmpty) continue;
    try {
      for (final entry in Directory('$folder/applications').listSync()) {
        final name = entry.uri.pathSegments.lastWhere((s) => s.isNotEmpty);
        if (name.endsWith('.desktop') && name.toLowerCase().contains('fedi3')) {
          found.add(name);
        }
      }
    } on FileSystemException {
      // Most of these folders do not exist everywhere.
    }
  }
  return found.toList();
}

@visibleForTesting
List<DBusValue> launcherUpdate(String desktopFile, int count) => [
      DBusString('application://$desktopFile'),
      DBusDict.stringVariant({
        'count': DBusInt64(count),
        'count-visible': DBusBoolean(count > 0),
      }),
    ];

/// Draws [label] in a red badge over the icon at [asset], as the `data:` address
/// of a PNG. The panels show it as small as 16 pixels, so the badge is large.
Future<String> drawBadgedIcon(String asset, String label) async {
  final data = await rootBundle.load(asset);
  final image = await decodeImageFromList(data.buffer.asUint8List(
    data.offsetInBytes,
    data.lengthInBytes,
  ));
  final side = image.width.toDouble();
  final recorder = PictureRecorder();
  final canvas = Canvas(recorder);
  canvas.drawImage(image, Offset.zero, Paint());

  final height = side * 0.66;
  final text = TextPainter(
    text: TextSpan(
      text: label,
      style: TextStyle(
        fontFamily: 'Inter',
        fontWeight: FontWeight.w700,
        fontSize: height * (label.length > 2 ? 0.66 : 0.8),
        height: 1,
        color: const Color(0xFFFFFFFF),
      ),
    ),
    textDirection: TextDirection.ltr,
  )..layout();
  final width = math.min(side, math.max(height, text.width + side * 0.14));
  final badge = Rect.fromLTWH(side - width, 0, width, height);
  canvas.drawRRect(
    RRect.fromRectAndRadius(badge, Radius.circular(height / 2)),
    Paint()..color = const Color(0xFFE53935),
  );
  text.paint(
    canvas,
    badge.center - Offset(text.width / 2, text.height / 2),
  );

  final picture = recorder.endRecording();
  final drawn = await picture.toImage(image.width, image.height);
  final png = await drawn.toByteData(format: ImageByteFormat.png);
  text.dispose();
  picture.dispose();
  drawn.dispose();
  image.dispose();
  return 'data:image/png;base64,${base64Encode(png!.buffer.asUint8List())}';
}
