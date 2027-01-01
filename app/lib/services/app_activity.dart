import 'dart:async';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

/// Shared foreground gate; active calls keep their dedicated signaling timers.
class AppActivity {
  static bool foreground = true;
  static final _changes = StreamController<bool>.broadcast(sync: true);
  static Stream<bool> get changes => _changes.stream;
  static void update(AppLifecycleState state) {
    // Without the focus the app is still in view, for example below the
    // question for the fingerprint. It may never get further than this when
    // it comes back.
    final next = state == AppLifecycleState.resumed ||
        state == AppLifecycleState.inactive;
    if (next == foreground) return;
    foreground = next;
    _changes.add(next);
  }

  /// Whether somebody can be looking at the app: on a computer the window also
  /// stays open behind others, where it is in the foreground but not in use.
  static bool get inUse {
    if (!foreground) return false;
    final phone = defaultTargetPlatform == TargetPlatform.android ||
        defaultTargetPlatform == TargetPlatform.iOS;
    return phone ||
        WidgetsBinding.instance.lifecycleState != AppLifecycleState.inactive;
  }

  static bool shouldStopCore(
          {required TargetPlatform platform, required bool coreHeld}) =>
      platform == TargetPlatform.android && !foreground && !coreHeld;

  static Future<void> waitForForeground() async {
    if (!foreground) await changes.firstWhere((value) => value);
  }

  /// Periodic timer that only exists while the app is in the foreground.
  ///
  /// The underlying [Timer] is cancelled when the app goes to the background
  /// and recreated when it returns, so background screens no longer wake the
  /// CPU every few seconds just to skip their callback (a battery drain on
  /// phones). The returned handle behaves like a normal periodic timer.
  static Timer periodic(Duration duration, void Function(Timer) callback) =>
      _ForegroundTimer(duration, callback);
}

class _ForegroundTimer implements Timer {
  _ForegroundTimer(this._duration, this._callback) {
    _sub = AppActivity.changes.listen(_onForegroundChanged);
    if (AppActivity.foreground) _start();
  }

  final Duration _duration;
  final void Function(Timer) _callback;
  StreamSubscription<bool>? _sub;
  Timer? _inner;
  bool _cancelled = false;
  int _tick = 0;

  void _start() {
    _inner ??= Timer.periodic(_duration, (_) {
      if (_cancelled || !AppActivity.foreground) return;
      _tick++;
      _callback(this);
    });
  }

  void _onForegroundChanged(bool foreground) {
    if (_cancelled) return;
    if (foreground) {
      _start();
    } else {
      _inner?.cancel();
      _inner = null;
    }
  }

  @override
  void cancel() {
    _cancelled = true;
    _inner?.cancel();
    _inner = null;
    _sub?.cancel();
    _sub = null;
  }

  @override
  bool get isActive => !_cancelled;

  @override
  int get tick => _tick;
}
