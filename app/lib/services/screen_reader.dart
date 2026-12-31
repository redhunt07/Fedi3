/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:dbus/dbus.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

/// Whether something on this computer reads the interface aloud or drives it.
///
/// Flutter describes every widget to such tools only when they are in use, but
/// not on Linux: there it always does, and with a full timeline that takes about
/// a third of the time of each frame. The desktop knows if one is running.
class ScreenReader {
  ScreenReader._();

  /// True until the desktop says otherwise, and on every other system.
  static final ValueNotifier<bool> wanted = ValueNotifier(true);

  static DBusClient? _bus;
  static StreamSubscription<DBusPropertiesChangedSignal>? _changes;

  static Future<void> watch() async {
    if (kIsWeb || !Platform.isLinux || _bus != null) return;
    // The AppImage starts without the connection to those tools.
    if (Platform.environment['NO_AT_BRIDGE'] == '1') {
      wanted.value = false;
      return;
    }
    final bus = _bus = DBusClient.session();
    try {
      final status = DBusRemoteObject(bus,
          name: 'org.a11y.Bus', path: DBusObjectPath('/org/a11y/bus'));
      Future<void> read() async {
        final all = await status.getAllProperties('org.a11y.Status');
        wanted.value = isWanted(all);
      }

      // One that starts later is served from then on.
      _changes = status.propertiesChanged.listen((_) {
        unawaited(read().catchError((Object _) => wanted.value = true));
      });
      await read().timeout(const Duration(seconds: 5));
    } catch (_) {
      // Nobody answered: keep describing the interface.
      wanted.value = true;
      await _changes?.cancel();
    }
  }

  @visibleForTesting
  static bool isWanted(Map<String, DBusValue> status) {
    bool on(String name) => switch (status[name]) {
          DBusBoolean(:final value) => value,
          _ => false,
        };
    if (!status.containsKey('IsEnabled') &&
        !status.containsKey('ScreenReaderEnabled')) {
      return true;
    }
    return on('IsEnabled') || on('ScreenReaderEnabled');
  }
}

/// Describes [child] to screen readers only while there is one.
class ScreenReaderScope extends StatelessWidget {
  const ScreenReaderScope({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<bool>(
        valueListenable: ScreenReader.wanted,
        builder: (context, wanted, child) =>
            ExcludeSemantics(excluding: !wanted, child: child),
        child: child,
      );
}
