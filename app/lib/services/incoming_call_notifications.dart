/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/chat_models.dart';
import 'settled_calls.dart';

String _clean(String? actor) =>
    (actor ?? '').trim().replaceFirst(RegExp(r'/$'), '');

/// True for the signals that finish a call for whoever sent them. A conference
/// whose host leaves goes on with the successor that it names.
bool endsCall(ChatCallSignal signal) => switch (signal.action) {
      'leave' || 'reject' || 'decline' => true,
      'conference_end' => (signal.data['successor'] ?? '') == '',
      _ => false,
    };

/// True when [signal] settles the ringing call [callId]: the caller gave up,
/// or this account answered or declined on another of its devices. Another
/// member of a group leaving the call does not stop it ringing here.
bool stopsRinging(
  ChatCallSignal signal, {
  required String? callId,
  required String? caller,
  required String self,
}) {
  if (callId == null || signal.callId != callId) return false;
  return _handles(signal, self) ||
      _clean(signal.fromActor) == _clean(caller) && endsCall(signal);
}

/// True when [signal] says that the account [self] answered or refused a call
/// on one of its devices.
bool _handles(ChatCallSignal signal, String self) =>
    _clean(signal.fromActor) == _clean(self) &&
    (signal.action == 'accept' ||
        signal.action == 'conference_join' ||
        endsCall(signal));

/// An incoming call, whichever way its media will travel.
class IncomingCall {
  IncomingCall(this.signal);

  final ChatCallSignal signal;

  String get callId => signal.callId;
  String get threadId => signal.threadId;
  String get from => signal.fromActor;
  bool get isConference => signal.action == 'conference_start';

  /// The core was not there while it rang.
  bool get cameLate => signal.action == 'missed';
  DateTime get at => DateTime.fromMillisecondsSinceEpoch(
      (signal.data['at'] as num?)?.toInt() ?? signal.createdAtMs);
  bool get isVideo => signal.data['media']?.toString() == 'video';
  bool get isGroup =>
      isConference ||
      signal.threadKind == 'group' ||
      signal.data['group'] == true;
  String get caller => _clean(from).split('/').last;
  String get title =>
      signal.threadTitle.isNotEmpty ? signal.threadTitle : caller;
}

/// Watches the calls of every chat. The app and the Android background service
/// both use it, so that a call rings the same way in either of them.
///
/// The core announces every signal and [poll] runs at once; the timer covers
/// missed events and invites delivered while the two hand over to each other.
class IncomingCallNotifications {
  IncomingCallNotifications(
      {required this.api,
      required this.selfActor,
      required this.onInvite,
      required this.onEnded,
      required this.onMissed,
      this.paused,
      this.answerTime = const Duration(seconds: 5)})
      : _afterMs = DateTime.now().millisecondsSinceEpoch - _lookBack;

  /// Nobody waits longer than this for an answer.
  static const _ringTime = 60000;

  /// A call can end while the app and the service hand over to each other.
  static const _lookBack = 5 * _ringTime;
  static const _pageSize = 200;

  final CoreApi api;
  final String selfActor;
  final Future<void> Function(IncomingCall) onInvite;

  /// The ringing call was settled elsewhere, or the caller gave up.
  final Future<void> Function() onEnded;

  /// Nobody of this account answered or refused the call. Told once.
  final Future<void> Function(IncomingCall) onMissed;

  /// While it is true somebody else watches the calls.
  final bool Function()? paused;

  /// The signal that another device answered may come right after an old call.
  final Duration answerTime;
  final int _afterMs;
  int _afterId = 0;
  IncomingCall? _ringing;

  /// Calls that rang already: the caller repeats the invitation.
  final Map<String, int> _known = {};

  /// Calls without an answer so far, with the time when they count as missed.
  final Map<String, (IncomingCall, int)> _unanswered = {};

  /// A call is still going to be answered or missed.
  bool get waiting => _unanswered.isNotEmpty;
  Timer? _timer;
  bool _polling = false;
  bool _pollAgain = false;
  bool _stopped = false;
  int _failures = 0;
  int _skip = 0;

  void start() {
    // Loopback polling is cheap, but every tick still wakes this isolate.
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

  void stop() {
    _stopped = true;
    _timer?.cancel();
    _timer = null;
  }

  Future<void> poll() async {
    if (_stopped || (paused?.call() ?? false)) return;
    if (_polling) {
      _pollAgain = true;
      return;
    }
    _polling = true;
    try {
      do {
        _pollAgain = false;
        await _read();
      } while (_pollAgain && !_stopped);
      _failures = 0;
    } catch (e) {
      _failures++;
      _skip = (1 << (_failures - 1).clamp(0, 2)) - 1;
      if (_failures == 1) debugPrint('Incoming calls not read: $e');
      /* Retry transient local-core failures on the next tick. */
    } finally {
      _polling = false;
    }
  }

  Future<void> _read() async {
    final signals = await api.fetchGlobalChatCallSignals(
        afterId: _afterId, afterMs: _afterMs, limit: _pageSize);
    if (_stopped) return;
    if (signals.length >= _pageSize) _pollAgain = true;
    final now = DateTime.now().millisecondsSinceEpoch;
    _known.removeWhere((_, at) => now - at > 2 * _ringTime);
    bool settled(IncomingCall call) =>
        signals.any((signal) => stopsRinging(signal,
            callId: call.callId, caller: call.from, self: selfActor));

    final ringing = _ringing;
    if (ringing != null && settled(ringing)) {
      _ringing = null;
      await onEnded();
    }
    IncomingCall? newest;
    for (final signal in signals) {
      if (signal.id > _afterId) _afterId = signal.id;
      // The answer of another device can be here before the call.
      if (_handles(signal, selfActor)) _known[signal.callId] = now;
      final call = IncomingCall(signal);
      if (signal.action != 'invite' &&
          signal.action != 'conference_start' &&
          !call.cameLate) {
        continue;
      }
      if (_clean(call.from) == _clean(selfActor) ||
          _known.containsKey(call.callId)) {
        continue;
      }
      // Answered or refused here, before this watcher started.
      if (await SettledCalls.contains(call.callId)) {
        _known[call.callId] = now;
        continue;
      }
      final until = call.cameLate
          ? now + answerTime.inMilliseconds
          : signal.createdAtMs + _ringTime;
      _unanswered[call.callId] = (call, until);
      if (call.cameLate || now > until || settled(call)) {
        _known[call.callId] = now;
        continue;
      }
      newest = call;
    }
    await _findMissed(signals, now);
    // Of several calls the last one rings; an older one may already be over.
    if (newest == null) return;
    _known[newest.callId] = now;
    _ringing = newest;
    await onInvite(newest);
  }

  Future<void> _findMissed(List<ChatCallSignal> signals, int now) async {
    for (final (call, until) in [..._unanswered.values]) {
      final here = signals.where((signal) => signal.callId == call.callId);
      final handled = here.any((signal) => _handles(signal, selfActor));
      final over = now >= until ||
          here.any((signal) => stopsRinging(signal,
              callId: call.callId, caller: call.from, self: selfActor));
      if (!handled && !over) continue;
      _unanswered.remove(call.callId);
      if (await SettledCalls.settle(call.callId) && !handled) {
        await onMissed(call);
      }
    }
  }
}
