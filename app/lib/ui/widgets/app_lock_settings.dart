/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/app_lock.dart';
import '../../services/biometric_unlock.dart';
import 'fedi3_ui.dart';
import 'pin_pad.dart';

/// Security settings: PIN and fingerprint asked to open the app.
class AppLockSettings extends StatefulWidget {
  const AppLockSettings({super.key, required this.lock});

  final AppLock lock;

  @override
  State<AppLockSettings> createState() => _AppLockSettingsState();
}

class _AppLockSettingsState extends State<AppLockSettings> {
  bool _biometricAvailable = false;

  @override
  void initState() {
    super.initState();
    unawaited(BiometricUnlock.instance.available.then((value) {
      if (mounted && value) setState(() => _biometricAvailable = true);
    }));
  }

  /// Returns true once the PIN of this device was entered.
  Future<bool> _confirmPin() async =>
      await Navigator.of(context).push<bool>(MaterialPageRoute(
        builder: (_) => _PinScreen(lock: widget.lock, choose: false),
      )) ==
      true;

  Future<void> _choosePin() => Navigator.of(context).push<bool>(
        MaterialPageRoute(
          builder: (_) => _PinScreen(lock: widget.lock, choose: true),
        ),
      );

  Future<void> _toggle(bool value) async {
    if (value) {
      await _choosePin();
    } else if (await _confirmPin()) {
      widget.lock.clear();
    }
  }

  Future<void> _toggleBiometric(bool value) async {
    if (value &&
        !await BiometricUnlock.instance.authenticate(
          reason: context.l10n.appLockReason,
          cancel: context.l10n.cancel,
        )) {
      return;
    }
    widget.lock.setBiometric(value);
  }

  @override
  Widget build(BuildContext context) {
    final lock = widget.lock;
    return ListenableBuilder(
      listenable: lock,
      builder: (context, _) => GlassPanel(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(context.l10n.appLockTitle),
              subtitle: Text(context.l10n.appLockHint),
              value: lock.enabled,
              onChanged: _toggle,
            ),
            Text(
              context.l10n.appLockForgetWarning,
              style: Theme.of(context).textTheme.bodySmall?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant),
            ),
            if (lock.enabled) ...[
              const SizedBox(height: 8),
              if (_biometricAvailable)
                SwitchListTile(
                  contentPadding: EdgeInsets.zero,
                  title: Text(context.l10n.appLockBiometric),
                  value: lock.biometric,
                  onChanged: _toggleBiometric,
                ),
              const SizedBox(height: 8),
              DropdownButtonFormField<int>(
                initialValue: lock.timeoutMinutes,
                isExpanded: true,
                decoration:
                    InputDecoration(labelText: context.l10n.appLockAfter),
                items: [
                  for (final minutes in AppLock.timeoutChoices)
                    DropdownMenuItem(
                      value: minutes,
                      child: Text(minutes == 0
                          ? context.l10n.appLockNow
                          : context.l10n.appLockMinutes(minutes)),
                    ),
                ],
                onChanged: (value) {
                  if (value != null) lock.setTimeoutMinutes(value);
                },
              ),
              const SizedBox(height: 12),
              OutlinedButton.icon(
                onPressed: () async {
                  if (await _confirmPin() && mounted) await _choosePin();
                },
                icon: const Icon(Icons.pin_outlined),
                label: Text(context.l10n.appLockChange),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

/// Asks for the current PIN, or for a new one twice.
class _PinScreen extends StatefulWidget {
  const _PinScreen({required this.lock, required this.choose});

  final AppLock lock;
  final bool choose;

  @override
  State<_PinScreen> createState() => _PinScreenState();
}

class _PinScreenState extends State<_PinScreen> {
  String? _first;
  String? _error;

  Future<void> _onPin(String pin) async {
    final navigator = Navigator.of(context);
    final l10n = context.l10n;
    if (!widget.choose) {
      if (await widget.lock.check(pin) == PinCheck.ok) {
        navigator.pop(true);
      } else if (mounted) {
        setState(() => _error = l10n.appLockWrong);
      }
      return;
    }
    final first = _first;
    if (first == null) {
      setState(() {
        _first = pin;
        _error = null;
      });
    } else if (first != pin) {
      setState(() {
        _first = null;
        _error = l10n.appLockDifferent;
      });
    } else {
      try {
        await widget.lock.setPin(pin);
        navigator.pop(true);
      } catch (e) {
        if (mounted) setState(() => _error = l10n.err(e.toString()));
      }
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        appBar: AppBar(title: Text(context.l10n.appLockTitle)),
        body: SafeArea(
          child: PinPad(
            title: !widget.choose
                ? context.l10n.appLockCurrent
                : _first == null
                    ? context.l10n.appLockChoose
                    : context.l10n.appLockRepeat,
            length: widget.choose ? null : widget.lock.pinLength,
            error: _error,
            wait: widget.choose ? Duration.zero : widget.lock.waitTime,
            onPin: _onPin,
          ),
        ),
      );
}
