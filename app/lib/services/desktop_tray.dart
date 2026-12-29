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
import 'package:tray_manager/legacy.dart';
import 'package:window_manager/legacy.dart';

import '../l10n/gen/app_localizations.dart';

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
      if (!trayManager.isSupported) {
        debugPrint('[tray] no status notifier area, keeping normal close');
        return;
      }
      final l10n = lookupAppLocalizations(
        locale ?? PlatformDispatcher.instance.locale,
      );
      await trayManager.setIcon(_iconAsset);
      await trayManager.setToolTip(l10n.trayTooltip);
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
