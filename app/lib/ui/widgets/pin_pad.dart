/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/app_lock.dart';
import '../theme/ui_tokens.dart';

/// Numeric keypad for the PIN of the app.
///
/// It is also shown above the navigator, where there is no overlay: no text
/// fields and no tooltips here.
class PinPad extends StatefulWidget {
  const PinPad({
    super.key,
    required this.title,
    required this.onPin,
    this.length,
    this.error,
    this.wait = Duration.zero,
    this.onBiometric,
    this.footer,
  });

  final String title;

  /// Called with the PIN typed; the pad is empty again when it completes.
  final Future<void> Function(String pin) onPin;

  /// Known length: the PIN is sent as soon as it is complete.
  final int? length;
  final String? error;

  /// The keys do not work for this long after too many wrong attempts.
  final Duration wait;
  final VoidCallback? onBiometric;
  final Widget? footer;

  @override
  State<PinPad> createState() => _PinPadState();
}

class _PinPadState extends State<PinPad> {
  String _pin = '';
  bool _busy = false;
  DateTime _waitUntil = DateTime.fromMillisecondsSinceEpoch(0);
  Timer? _tick;

  @override
  void initState() {
    super.initState();
    _startWait();
  }

  @override
  void didUpdateWidget(PinPad old) {
    super.didUpdateWidget(old);
    _startWait();
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  void _startWait() {
    if (widget.wait <= Duration.zero) return;
    _waitUntil = DateTime.now().add(widget.wait);
    _tick ??= Timer.periodic(const Duration(seconds: 1), (timer) {
      if (_secondsLeft == 0) {
        timer.cancel();
        _tick = null;
      }
      setState(() {});
    });
  }

  int get _secondsLeft {
    final left = _waitUntil.difference(DateTime.now()).inMilliseconds;
    return left <= 0 ? 0 : (left / 1000).ceil();
  }

  bool get _enabled => !_busy && _tick == null;

  void _digit(String digit) {
    if (!_enabled || _pin.length >= AppLock.maxPinLength) return;
    setState(() => _pin += digit);
    if (_pin.length == widget.length) unawaited(_submit());
  }

  void _delete() {
    if (!_enabled || _pin.isEmpty) return;
    setState(() => _pin = _pin.substring(0, _pin.length - 1));
  }

  Future<void> _submit() async {
    if (!_enabled || _pin.length < AppLock.minPinLength) return;
    setState(() => _busy = true);
    try {
      await widget.onPin(_pin);
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _pin = '';
        });
      }
    }
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.backspace) {
      _delete();
    } else if (key == LogicalKeyboardKey.enter ||
        key == LogicalKeyboardKey.numpadEnter) {
      // Enter on a focused button belongs to that button.
      if (!node.hasPrimaryFocus) return KeyEventResult.ignored;
      unawaited(_submit());
    } else {
      final digit = event.character ?? '';
      if (!RegExp(r'^\d$').hasMatch(digit)) return KeyEventResult.ignored;
      _digit(digit);
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final waiting = _tick != null;
    final message =
        waiting ? context.l10n.appLockWait(_secondsLeft) : widget.error;
    final dots = widget.length ?? _pin.length;
    return Focus(
      autofocus: true,
      onKeyEvent: _onKey,
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 300),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.lock_outline_rounded,
                    size: 36, color: scheme.primary),
                const SizedBox(height: 14),
                Text(widget.title,
                    textAlign: TextAlign.center,
                    style: theme.textTheme.titleMedium),
                const SizedBox(height: 18),
                Semantics(
                  label: '${_pin.length}',
                  child: SizedBox(
                    height: 16,
                    child: Row(
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        for (var i = 0; i < dots; i++)
                          Container(
                            width: 13,
                            height: 13,
                            margin: const EdgeInsets.symmetric(horizontal: 6),
                            decoration: BoxDecoration(
                              shape: BoxShape.circle,
                              color: i < _pin.length ? scheme.primary : null,
                              border: Border.all(color: scheme.primary),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(height: 10),
                Semantics(
                  liveRegion: true,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: 22),
                    child: Text(
                      message ?? '',
                      textAlign: TextAlign.center,
                      style: TextStyle(color: scheme.error),
                    ),
                  ),
                ),
                const SizedBox(height: 10),
                for (final row in const ['123', '456', '789'])
                  Row(
                    children: [for (final d in row.split('')) _digitKey(d)],
                  ),
                Row(
                  children: [
                    if (widget.onBiometric == null)
                      const Expanded(child: SizedBox())
                    else
                      _key(
                        label: context.l10n.appLockBiometric,
                        onTap: _busy ? null : widget.onBiometric,
                        child: const Icon(Icons.fingerprint_rounded, size: 30),
                      ),
                    _digitKey('0'),
                    _key(
                      label: context.l10n.appLockDelete,
                      onTap: _enabled && _pin.isNotEmpty ? _delete : null,
                      child: const Icon(Icons.backspace_outlined),
                    ),
                  ],
                ),
                if (widget.length == null) ...[
                  const SizedBox(height: 14),
                  FilledButton(
                    onPressed: _enabled && _pin.length >= AppLock.minPinLength
                        ? _submit
                        : null,
                    child: Text(context.l10n.appLockNext),
                  ),
                ],
                if (widget.footer != null) ...[
                  const SizedBox(height: 14),
                  widget.footer!,
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _digitKey(String digit) => _key(
        label: digit,
        onTap: _enabled ? () => _digit(digit) : null,
        child:
            Text(digit, style: const TextStyle(fontSize: UiTokens.textDisplay)),
      );

  Widget _key({
    required String label,
    required VoidCallback? onTap,
    required Widget child,
  }) =>
      Expanded(
        child: Padding(
          padding: const EdgeInsets.all(5),
          child: Semantics(
            label: label,
            button: true,
            excludeSemantics: true,
            onTap: onTap,
            child: TextButton(
              onPressed: onTap,
              style: TextButton.styleFrom(
                minimumSize: const Size(0, 60),
                shape: const StadiumBorder(),
              ),
              child: child,
            ),
          ),
        ),
      );
}
