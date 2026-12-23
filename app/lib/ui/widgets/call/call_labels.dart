/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../l10n/gen/app_localizations.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_session.dart';

/// Minutes and seconds, with the hours from the first one on.
String callClock(Duration time) {
  String two(int value) => value.toString().padLeft(2, '0');
  final rest = '${two(time.inMinutes % 60)}:${two(time.inSeconds % 60)}';
  return time.inHours > 0 ? '${time.inHours}:$rest' : rest;
}

String callEndText(AppLocalizations l10n, CallSession session) =>
    switch (session.end) {
      CallEnd.declined => l10n.callEndedDeclined,
      CallEnd.busy => l10n.callEndedBusy,
      CallEnd.noAnswer => l10n.callNoAnswer,
      CallEnd.lost => l10n.callEndedLost,
      CallEnd.failed => l10n.callEndedFailed,
      CallEnd.hungUp || null => l10n.callEnded,
    };

/// What the call does now: ringing, its duration, or why it ended.
class CallStatusText extends StatefulWidget {
  const CallStatusText({super.key, required this.session, this.style});

  final CallSession session;
  final TextStyle? style;

  @override
  State<CallStatusText> createState() => _CallStatusTextState();
}

class _CallStatusTextState extends State<CallStatusText> {
  /// Only this text changes every second, not the screen around it.
  late final Timer _clock = Timer.periodic(const Duration(seconds: 1), (_) {
    if (widget.session.startedAt != null) setState(() {});
  });

  @override
  void initState() {
    super.initState();
    _clock;
  }

  @override
  void dispose() {
    _clock.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: widget.session,
        builder: (context, _) => Text(
          _text(context.l10n),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: widget.style,
        ),
      );

  String _text(AppLocalizations l10n) {
    final session = widget.session;
    final startedAt = session.startedAt;
    switch (session.phase) {
      case CallPhase.ended:
        return callEndText(l10n, session);
      case CallPhase.reconnecting:
        return l10n.callReconnecting;
      case CallPhase.ringing:
        return l10n.callRinging;
      case CallPhase.preparing || CallPhase.connecting:
        return l10n.callConnecting;
      case CallPhase.connected:
        if (startedAt == null) return l10n.callWaiting;
        final time = callClock(DateTime.now().difference(startedAt));
        final people = session.participants.length + 1;
        return session.isGroup ? '$people · $time' : time;
    }
  }
}
