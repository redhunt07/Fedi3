import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/chat_models.dart';

/// True for the signals that finish a call for whoever sent them.
bool endsCall(ChatCallSignal signal) =>
    const ['leave', 'reject', 'decline'].contains(signal.action);

/// True when [signal] settles the ringing call [callId]: the caller gave up,
/// or this account answered or declined on another of its devices. Another
/// member of a group leaving the call does not stop it ringing here.
bool stopsRinging(
  ChatCallSignal signal, {
  required String? callId,
  required String? caller,
  required String self,
}) {
  String clean(String? actor) =>
      (actor ?? '').trim().replaceFirst(RegExp(r'/$'), '');
  if (callId == null || signal.callId != callId) return false;
  final from = clean(signal.fromActor);
  if (from == clean(self)) return signal.action == 'accept' || endsCall(signal);
  return from == clean(caller) && endsCall(signal);
}

/// One foreground dialog per invite, even when both shell and thread see it.
class IncomingCallGate {
  static final Map<String, DateTime> _shown = {};
  static bool claim(String id) {
    final now = DateTime.now();
    _shown.removeWhere((_, at) => now.difference(at).inMinutes >= 2);
    if (_shown.containsKey(id)) return false;
    _shown[id] = now;
    return true;
  }
}

/// The Android service has no shell. Polling also covers invites delivered
/// during the handoff between the visible engine and the background engine.
class IncomingCallNotifications {
  IncomingCallNotifications(
      {required this.api,
      required this.selfActor,
      required this.onInvite,
      required this.onEnded})
      : _afterMs = DateTime.now().millisecondsSinceEpoch - 60000;

  final CoreApi api;
  final String selfActor;
  final Future<void> Function(ChatCallSignal) onInvite;
  final Future<void> Function() onEnded;
  final int _afterMs;
  int _afterId = 0;
  String? _ringing;
  Timer? _timer;
  bool _polling = false;
  bool _stopped = false;
  int _failures = 0;
  int _skip = 0;

  void start() {
    // Loopback polling is cheap, but every tick still wakes this isolate.
    // 5 s keeps an invite ringing promptly without a constant 2 s heartbeat;
    // the core event stream also triggers an immediate poll on call signals.
    _timer ??= Timer.periodic(const Duration(seconds: 5), (_) {
      // Back off while the local core is unreachable (for example after the
      // UI stopped it on backgrounding) instead of failing every tick.
      if (_skip > 0) {
        _skip--;
        return;
      }
      poll();
    });
    unawaited(poll());
  }

  bool _isSelf(String actor) =>
      actor.trim().replaceFirst(RegExp(r'/$'), '') ==
      selfActor.trim().replaceFirst(RegExp(r'/$'), '');

  void stop() {
    _stopped = true;
    _timer?.cancel();
  }

  Future<void> poll() async {
    if (_polling || _stopped) return;
    _polling = true;
    try {
      final signals = await api.fetchGlobalChatCallSignals(
          afterId: _afterId, afterMs: _afterMs, limit: 200);
      _failures = 0;
      if (_stopped) return;
      final ended = signals
          .where((s) =>
              endsCall(s) || (s.action == 'accept' && _isSelf(s.fromActor)))
          .map((s) => s.callId)
          .toSet();
      if (_ringing != null && ended.contains(_ringing)) {
        _ringing = null;
        await onEnded();
      }
      ChatCallSignal? newest;
      for (final signal in signals) {
        if (signal.id > _afterId) _afterId = signal.id;
        if (signal.action != 'invite' ||
            ended.contains(signal.callId) ||
            _isSelf(signal.fromActor) ||
            signal.callId == _ringing ||
            DateTime.now().millisecondsSinceEpoch - signal.createdAtMs >
                60000) {
          continue;
        }
        if (newest == null || signal.id > newest.id) newest = signal;
      }
      if (newest != null) {
        debugPrint('[bg] ring ${newest.callId} from ${newest.fromActor}');
        _ringing = newest.callId;
        await onInvite(newest);
      }
    } catch (e) {
      _failures++;
      _skip = (1 << (_failures - 1).clamp(0, 2)) - 1;
      if (_failures == 1) debugPrint('[bg] call poll failed: $e');
      /* Retry transient local-core failures on the next tick. */
    } finally {
      _polling = false;
    }
  }
}
