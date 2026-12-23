/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:isolate';
import 'dart:ui' show IsolateNameServer;

/// Lets the Android keep-alive service know whether the app is still open.
///
/// The service outlives the interface: only an answer from the interface tells
/// an app left in the background from one the user closed.
class BackgroundPresence {
  BackgroundPresence._();

  static const String _name = 'fedi3.ui.presence';
  static ReceivePort? _port;

  /// Called by the interface. [status] is what to show in the background:
  /// `away`, `busy`, or null to stay hidden.
  static void answer(String? Function() status) {
    _port?.close();
    final port = _port = ReceivePort();
    port.listen((message) {
      if (message is SendPort) message.send(status());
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

  /// Called by the service. Null when the app is closed or hidden.
  static Future<String?> ask(
      {Duration timeout = const Duration(seconds: 2)}) async {
    final target = IsolateNameServer.lookupPortByName(_name);
    if (target == null) return null;
    final reply = ReceivePort();
    try {
      target.send(reply.sendPort);
      return await reply.first.timeout(timeout) as String?;
    } on TimeoutException {
      return null;
    } finally {
      reply.close();
    }
  }
}
