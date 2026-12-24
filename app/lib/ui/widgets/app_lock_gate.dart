/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io' show Platform;

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/app_lock.dart';
import '../../services/biometric_unlock.dart';
import '../../services/call/call_platform.dart';
import 'call/call_layer.dart';
import 'pin_pad.dart';

/// Covers the whole app until the PIN is entered. The app underneath stays
/// alive, so a draft or an open chat is still there after unlocking.
class AppLockGate extends StatefulWidget {
  const AppLockGate({
    super.key,
    required this.lock,
    required this.active,
    required this.isLive,
    required this.child,
  });

  final AppLock lock;

  /// False while there is no profile on this device.
  final bool active;

  /// A live must stay usable when coming back to the app. The pages of a call
  /// are above this widget and need no exception.
  final bool Function() isLive;
  final Widget child;

  @override
  State<AppLockGate> createState() => _AppLockGateState();
}

class _AppLockGateState extends State<AppLockGate> {
  late final AppLifecycleListener _lifecycle;
  DateTime? _leftAt;
  bool _covered = false;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(onStateChange: _onState);
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    super.dispose();
  }

  void _onState(AppLifecycleState state) {
    final lock = widget.lock;
    if (state == AppLifecycleState.resumed) {
      final left = _leftAt;
      _leftAt = null;
      if (left != null && !widget.isLive()) {
        final away = DateTime.now().difference(left);
        // A clock set back must not keep the app open.
        if (away.isNegative || away >= Duration(minutes: lock.timeoutMinutes)) {
          lock.lock();
        }
      }
      if (_covered) setState(() => _covered = false);
      return;
    }
    if (state != AppLifecycleState.inactive) _leftAt ??= DateTime.now();
    // Hides the content in the list of recent apps. On a desktop the window
    // only lost the focus and is still in use.
    if ((Platform.isAndroid || Platform.isIOS) &&
        lock.enabled &&
        !_covered &&
        !widget.isLive()) {
      setState(() => _covered = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.lock,
      child: widget.child,
      builder: (context, child) {
        final locked = widget.active && widget.lock.locked;
        final covered = widget.active && _covered;
        return Stack(
          fit: StackFit.expand,
          children: [
            ExcludeFocus(
              excluding: locked,
              child: ExcludeSemantics(
                excluding: locked || covered,
                child: child,
              ),
            ),
            if (locked)
              _LockScreen(lock: widget.lock)
            else if (covered)
              ColoredBox(
                color: Theme.of(context).colorScheme.surface,
                child: const Center(
                  child: Icon(Icons.lock_outline_rounded, size: 36),
                ),
              ),
          ],
        );
      },
    );
  }
}

class _LockScreen extends StatefulWidget {
  const _LockScreen({required this.lock});

  final AppLock lock;

  @override
  State<_LockScreen> createState() => _LockScreenState();
}

class _LockScreenState extends State<_LockScreen> {
  String? _error;
  bool _biometric = false;
  bool _asking = false;
  bool _forgot = false;

  Timer? _callComes;
  late final AppLifecycleListener _lifecycle;

  @override
  void initState() {
    super.initState();
    CallLayer.shown.addListener(_onCall);
    // Android drops the question when the app is left.
    _lifecycle =
        AppLifecycleListener(onShow: () => unawaited(_startBiometric()));
    WidgetsBinding.instance
        .addPostFrameCallback((_) => unawaited(_startBiometric()));
  }

  @override
  void dispose() {
    _callComes?.cancel();
    _lifecycle.dispose();
    CallLayer.shown.removeListener(_onCall);
    super.dispose();
  }

  void _onCall() {
    _callComes?.cancel();
    if (!CallLayer.shown.value) {
      unawaited(_startBiometric());
    } else if (_asking) {
      unawaited(BiometricUnlock.instance.stop());
    }
  }

  Future<void> _startBiometric() async {
    if (!widget.lock.biometric) return;
    if (!await BiometricUnlock.instance.available || !mounted) return;
    setState(() => _biometric = true);
    // The question of the system would cover the call: it comes afterwards,
    // or when the call that opened the app is already over.
    if (await CallPlatform.comesNow()) {
      _callComes?.cancel();
      _callComes = Timer(const Duration(seconds: 10), () {
        if (mounted && !CallLayer.shown.value) unawaited(_askBiometric());
      });
      return;
    }
    if (mounted && !CallLayer.shown.value) await _askBiometric();
  }

  Future<void> _askBiometric() async {
    if (_asking) return;
    _asking = true;
    final ok = await BiometricUnlock.instance.authenticate(
      reason: context.l10n.appLockReason,
      cancel: context.l10n.cancel,
    );
    _asking = false;
    if (ok && mounted) widget.lock.unlock();
  }

  Future<void> _onPin(String pin) async {
    final result = await widget.lock.check(pin);
    if (result == PinCheck.ok) {
      widget.lock.unlock();
    } else if (mounted) {
      setState(() => _error = context.l10n.appLockWrong);
    }
  }

  @override
  Widget build(BuildContext context) {
    // Not a Scaffold: it would show the snack bars of the app underneath.
    return Material(
      color: Theme.of(context).colorScheme.surface,
      child: SafeArea(
        child: PinPad(
          title: context.l10n.appLockEnter,
          length: widget.lock.pinLength,
          error: _error,
          wait: widget.lock.waitTime,
          onPin: _onPin,
          onBiometric: _biometric ? () => unawaited(_askBiometric()) : null,
          footer: _forgot
              ? Text(context.l10n.appLockForgotBody,
                  textAlign: TextAlign.center)
              : TextButton(
                  onPressed: () => setState(() => _forgot = true),
                  child: Text(context.l10n.appLockForgot),
                ),
        ),
      ),
    );
  }
}
