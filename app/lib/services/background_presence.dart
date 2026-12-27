/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:isolate';
import 'dart:ui' show IsolateNameServer;

/// A snapshot of the interface, as the Android keep-alive service sees it.
class UiPresence {
  const UiPresence({required this.foreground, required this.status});

  /// Whether the interface is in the foreground and therefore owns the core
  /// itself. While this is true the service must not start, adopt or stop a
  /// core: both would fight over the one Rust process and cycle it.
  final bool foreground;

  /// What to show in the background: `away`, `busy`, or null to stay hidden.
  final String? status;
}

/// Lets the Android keep-alive service know whether the app is still open,
/// whether it is in the foreground, and what presence it wants shown.
///
/// The service outlives the interface: only an answer from the interface tells
/// an app left in the background from one the user closed, and a foreground one
/// (which runs its own core) from one that has handed the core to the service.
class BackgroundPresence {
  BackgroundPresence._();

  static const String _name = 'fedi3.ui.presence';
  static ReceivePort? _port;

  /// Called by the interface. [state] reports, each time it is asked, whether
  /// the interface is in the foreground and the presence to show.
  static void answer(UiPresence Function() state) {
    _port?.close();
    final port = _port = ReceivePort();
    port.listen((message) {
      if (message is SendPort) {
        final s = state();
        // Only primitives cross a SendPort reliably across every engine.
        message.send(<Object?>[s.foreground, s.status]);
      }
    });
    // A closed interface leaves its name behind.
    IsolateNameServer.removePortNameMapping(_name);
    IsolateNameServer.registerPortWithName(port.sendPort, _name);
  }

  static void close() {
    _port?.close();
    _port = null;
    IsolateNameServer.removePortNameMapping(_name);
  }

  /// Called by the service. Null when the app is closed (no interface isolate).
  static Future<UiPresence?> probe(
      {Duration timeout = const Duration(seconds: 2)}) async {
    final target = IsolateNameServer.lookupPortByName(_name);
    if (target == null) return null;
    final reply = ReceivePort();
    try {
      target.send(reply.sendPort);
      final message = await reply.first.timeout(timeout);
      if (message is List && message.length == 2) {
        return UiPresence(
            foreground: message[0] == true, status: message[1] as String?);
      }
      return null;
    } on TimeoutException {
      return null;
    } finally {
      reply.close();
    }
  }

  /// Called by the service. The presence to show, or null when the app is
  /// closed or hidden.
  static Future<String?> ask(
          {Duration timeout = const Duration(seconds: 2)}) async =>
      (await probe(timeout: timeout))?.status;
}
