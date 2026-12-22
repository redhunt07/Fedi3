/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Decides when a viewer should join a live again: its connection failed, or
/// it did not come up in time.
class LiveConnectWatch {
  /// Longer than a slow handshake through TURN, shorter than the 30 seconds
  /// WebRTC takes to give up.
  static const patience = Duration(seconds: 10);

  DateTime? _waitingSince;
  bool _failed = false;

  /// An attempt began.
  void started(DateTime now) {
    _waitingSince = now;
    _failed = false;
  }

  void connected() {
    _waitingSince = null;
    _failed = false;
  }

  void failed() => _failed = true;

  bool retryDue(DateTime now) {
    final since = _waitingSince;
    if (since == null) return _failed;
    final waited = now.difference(since);
    // A quick failure still leaves a moment between attempts.
    return waited >= (_failed ? const Duration(seconds: 2) : patience);
  }
}
