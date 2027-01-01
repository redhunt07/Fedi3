/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// tray_manager and window_manager still expose the 0.5.x bridge as the stable
// API for the three actions Fedi3 needs here; the newer native API is not
// required and would only add handle bookkeeping.
// ignore_for_file: deprecated_member_use

import 'dart:async';
import 'dart:io';
import 'dart:ui' show Locale, PlatformDispatcher;

import 'package:flutter/foundation.dart';
import 'package:nativeapi/nativeapi.dart' as native;
import 'package:tray_manager/legacy.dart';
import 'package:window_manager/legacy.dart';

import '../l10n/gen/app_localizations.dart';
import 'desktop_badge.dart';

/// Desktop-only window lifecycle: closing the window moves Fedi3 into the
/// system tray instead of quitting, so the core, the relay tunnel and an
/// ongoing call keep running. The tray menu restores the window or quits for
/// real, stopping the core first.
///
/// Platforms without a status notifier area keep the normal close behaviour:
/// the close is only intercepted once a tray icon has been created.
class DesktopTray {
  DesktopTray._();

  static const String _iconAsset = 'assets/branding/tray_icon.png';

  static bool _initialized = false;

  /// Set once there is a tray icon to draw on.
  static AppLocalizations? _l10n;
  static int _unread = 0;

  static bool get supported =>
      !kIsWeb && (Platform.isLinux || Platform.isWindows || Platform.isMacOS);

  /// Creates the tray icon and turns the window close button into "hide".
  ///
  /// [onQuit] runs before the process exits, so the Rust core is stopped the
  /// same way the normal close path stops it. A failure here must never keep
  /// the app from opening.
  static Future<void> initialize({
    Locale? locale,
    Future<void> Function()? onQuit,
  }) async {
    if (!supported || _initialized) return;
    _initialized = true;
    try {
      await windowManager.ensureInitialized();
      designateWindow();
      if (!trayManager.isSupported) {
        debugPrint('[tray] no status notifier area, keeping normal close');
        return;
      }
      final l10n = lookupAppLocalizations(
        locale ?? PlatformDispatcher.instance.locale,
      );
      _l10n = l10n;
      await setUnread(_unread);
      await trayManager.setContextMenu(Menu(items: <MenuItem>[
        MenuItem(key: 'show', label: l10n.trayShow),
        MenuItem.separator(),
        MenuItem(key: 'quit', label: l10n.trayQuit),
      ]));
      trayManager.addListener(_TrayActions(onQuit: onQuit));
      await windowManager.setPreventClose(true);
      windowManager.addListener(_WindowActions());
      debugPrint('[tray] ready');
    } catch (e) {
      // No tray: the title bar close keeps quitting the app.
      debugPrint('[tray] unavailable: $e');
    }
  }

  /// Shows [count] on the tray icon, or the plain icon when it is zero.
  static Future<void> setUnread(int count) async {
    _unread = count;
    final l10n = _l10n;
    if (l10n == null) return;
    await trayManager.setIcon(count > 0
        ? await drawBadgedIcon(_iconAsset, DesktopBadge.labelOf(count))
        : _iconAsset);
    await trayManager
        .setToolTip(count > 0 ? l10n.trayUnread(count) : l10n.trayTooltip);
  }

  /// Tells which window has the icon on the taskbar. Windows finds it by itself
  /// only while it is in view, and it must get its number in the tray too.
  static void designateWindow() {
    if (!Platform.isWindows) return;
    final app = native.Application.instance;
    if (app.getPrimaryWindow() != null) return;
    final windows = native.WindowManager.instance;
    final window = windows.getCurrent() ?? windows.getAll().firstOrNull;
    if (window != null) app.setPrimaryWindow(window);
  }

  /// Moves the window out of the way without losing the render surface.
  ///
  /// On Linux/Wayland hiding a GTK window unmaps it, the engine drops its
  /// surface and the window comes back completely black. Minimising keeps the
  /// GdkWindow mapped, so the app is minimised and removed from the taskbar
  /// instead; Windows and macOS hide the window for real.
  static Future<void> hideWindow() async {
    if (Platform.isLinux) {
      await windowManager.setSkipTaskbar(true);
      await windowManager.minimize();
      return;
    }
    designateWindow();
    await windowManager.hide();
  }

  static Future<void> restoreWindow() async {
    if (Platform.isLinux) {
      await windowManager.setSkipTaskbar(false);
      await windowManager.restore();
    } else {
      await windowManager.show();
    }
    await windowManager.focus();
  }

  static Future<void> quit(Future<void> Function()? onQuit) async {
    try {
      await onQuit?.call();
    } catch (_) {
      // The window must close even when the core refuses to stop.
    }
    await trayManager.destroy();
    await windowManager.destroy();
  }
}

/// Intercepts the title bar close button: the window goes away, the app stays.
class _WindowActions with WindowListener {
  @override
  void onWindowClose() {
    unawaited(DesktopTray.hideWindow());
  }
}

/// Restores the window from the tray icon or quits on demand.
class _TrayActions with TrayListener {
  _TrayActions({Future<void> Function()? onQuit}) : _onQuit = onQuit;

  final Future<void> Function()? _onQuit;

  @override
  void onTrayIconMouseDown() {
    unawaited(DesktopTray.restoreWindow());
  }

  @override
  void onTrayIconRightMouseDown() {
    // Windows (and macOS) never open the context menu on their own: the right
    // click only fires this event, so the menu is shown explicitly. On Linux
    // the status notifier panel opens the menu itself and this never fires,
    // so popping it up here is a no-op there rather than a double menu.
    unawaited(trayManager.popUpContextMenu());
  }

  @override
  void onTrayMenuItemClick(MenuItem menuItem) {
    if (menuItem.key == 'quit') {
      unawaited(DesktopTray.quit(_onQuit));
    } else {
      unawaited(DesktopTray.restoreWindow());
    }
  }
}
