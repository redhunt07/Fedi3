/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:fedi3/services/app_lock.dart';
import 'package:fedi3/services/biometric_unlock.dart';
import 'package:fedi3/ui/widgets/app_lock_gate.dart';
import 'package:fedi3/ui/widgets/app_lock_settings.dart';
import 'package:fedi3/ui/widgets/call/call_bar.dart';
import 'package:fedi3/ui/widgets/call/call_layer.dart';
import 'package:fedi3/ui/widgets/pin_pad.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/on_lock.dart';
import '../support/pump_app.dart';

class _FakeBiometric extends BiometricUnlock {
  _FakeBiometric(this.result);

  final bool result;
  int asked = 0;

  @override
  Future<bool> get available async => true;

  @override
  Future<bool> authenticate({
    required String reason,
    required String cancel,
  }) async {
    asked++;
    return result;
  }
}

Future<AppLock> _lock(WidgetTester tester, {String? pin}) async {
  final dir = await setUpPumpEnv(tester);
  recordOnLock();
  final lock = AppLock(file: File('${dir.path}/lock.json'), iterations: 10);
  if (pin != null) await tester.runAsync(() => lock.setPin(pin));
  lock.load();
  return lock;
}

Future<void> _type(WidgetTester tester, String pin) async {
  for (final digit in pin.split('')) {
    await tester.tap(find.widgetWithText(TextButton, digit));
    await tester.pump();
  }
  // The derivation completes outside of the fake clock.
  for (var i = 0; i < 5; i++) {
    await tester
        .runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump();
  }
}

Widget _gate(AppLock lock, {bool active = true, bool isLive = false}) =>
    AppLockGate(
      lock: lock,
      active: active,
      isLive: () => isLive,
      child: const Scaffold(body: TextField(autofocus: true)),
    );

void _background(WidgetTester tester) {
  for (final state in [
    AppLifecycleState.inactive,
    AppLifecycleState.hidden,
    AppLifecycleState.paused,
  ]) {
    tester.binding.handleAppLifecycleStateChanged(state);
  }
}

void _foreground(WidgetTester tester) {
  for (final state in [
    AppLifecycleState.hidden,
    AppLifecycleState.inactive,
    AppLifecycleState.resumed,
  ]) {
    tester.binding.handleAppLifecycleStateChanged(state);
  }
}

void main() {
  tearDown(() => BiometricUnlock.instance = const BiometricUnlock());

  testWidgets('covers the app until the PIN is right and keeps what was open',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock.unlock();
    await pumpScreen(tester, _gate(lock));
    await tester.enterText(find.byType(TextField), 'bozza');
    lock.lock();
    await tester.pump();
    expect(find.byType(PinPad), findsOneWidget);

    await _type(tester, '1111');
    expect(find.text('Wrong PIN'), findsOneWidget);
    expect(find.byType(PinPad), findsOneWidget);

    await _type(tester, '2580');
    expect(find.byType(PinPad), findsNothing);
    expect(find.text('bozza'), findsOneWidget);
  });

  testWidgets('physical keys go to the lock screen', (tester) async {
    final lock = await _lock(tester, pin: '2580');
    await pumpScreen(tester, _gate(lock));
    await tester.pump();
    for (final key in [
      LogicalKeyboardKey.digit2,
      LogicalKeyboardKey.digit5,
      LogicalKeyboardKey.digit8,
      LogicalKeyboardKey.digit0,
    ]) {
      await tester.sendKeyEvent(key);
      await tester.pump();
    }
    await _type(tester, '');
    expect(lock.locked, isFalse);
  });

  testWidgets('does not appear without a profile', (tester) async {
    final lock = await _lock(tester, pin: '2580');
    await pumpScreen(tester, _gate(lock, active: false));
    expect(find.byType(PinPad), findsNothing);
  });

  testWidgets('locks again after leaving the app, but not during a live',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock
      ..setTimeoutMinutes(0)
      ..unlock();
    await pumpScreen(tester, _gate(lock, isLive: true));
    _background(tester);
    _foreground(tester);
    await tester.pump();
    expect(lock.locked, isFalse);

    await pumpScreen(tester, _gate(lock));
    // Only losing the focus is not leaving.
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    expect(lock.locked, isFalse);
    _background(tester);
    _foreground(tester);
    await tester.pump();
    expect(lock.locked, isTrue);
  });

  testWidgets('a call is used without the PIN and opens nothing else',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock.setBiometric(true);
    var coming = true;
    recordOnLock(comesNow: () => coming);
    final finger = _FakeBiometric(false);
    BiometricUnlock.instance = finger;
    var answered = 0;
    var opened = 0;
    await pumpScreen(
      tester,
      Stack(fit: StackFit.expand, children: [
        CallBarHost(
          child: AppLockGate(
            lock: lock,
            active: true,
            isLive: () => false,
            child: TextButton(
                onPressed: () => opened++, child: const Text('Chat')),
          ),
        ),
        const CallLayer(),
      ]),
    );
    final context = tester.element(find.byType(CallBarHost));
    Route<void> page() => MaterialPageRoute(
        builder: (_) => Scaffold(
            body: TextButton(
                onPressed: () => answered++, child: const Text('Answer'))));

    CallLayer.push(context, page());
    coming = false;
    await tester.pumpAndSettle();
    expect(finger.asked, 0, reason: 'its question would cover the call');
    await tester.tap(find.text('Answer'));
    expect(answered, 1);

    // Leaving the app and coming back changes nothing.
    _background(tester);
    _foreground(tester);
    await tester.pumpAndSettle();
    expect(find.text('Answer').hitTestable(), findsOneWidget);
    expect(lock.locked, isTrue);

    // Back, or the end of the call, leads to the lock screen.
    expect(CallLayer.back(), isTrue);
    await tester.pumpAndSettle();
    expect(CallLayer.back(), isFalse);
    expect(find.text('Answer'), findsNothing);
    expect(lock.locked, isTrue);
    expect(find.byType(PinPad).hitTestable(), findsOneWidget);
    expect(find.text('Chat').hitTestable(), findsNothing);
    expect(finger.asked, 1);
    await _type(tester, '2580');
    await tester.tap(find.text('Chat'));
    expect(opened, 1);
  });

  testWidgets('a long call does not open the app without the PIN',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock
      ..setTimeoutMinutes(0)
      ..unlock();
    await pumpScreen(tester, Stack(children: [_gate(lock), const CallLayer()]));
    CallLayer.push(tester.element(find.byType(AppLockGate)),
        MaterialPageRoute<void>(builder: (_) => const Text('Call')));
    await tester.pumpAndSettle();
    _background(tester);
    _foreground(tester);
    await tester.pumpAndSettle();
    expect(find.text('Call'), findsOneWidget);
    expect(lock.locked, isTrue);
  });

  testWidgets('a short absence within the chosen time does not lock',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock
      ..setTimeoutMinutes(5)
      ..unlock();
    await pumpScreen(tester, _gate(lock));
    _background(tester);
    _foreground(tester);
    await tester.pump();
    expect(lock.locked, isFalse);
  });

  testWidgets('the fingerprint opens the app, a refusal leaves the PIN',
      (tester) async {
    final lock = await _lock(tester, pin: '2580');
    lock.setBiometric(true);
    final refused = _FakeBiometric(false);
    BiometricUnlock.instance = refused;
    await pumpScreen(tester, _gate(lock));
    await tester.pumpAndSettle();
    expect(refused.asked, 1);
    expect(lock.locked, isTrue);

    BiometricUnlock.instance = _FakeBiometric(true);
    await tester.tap(find.byIcon(Icons.fingerprint_rounded));
    await tester.pumpAndSettle();
    expect(lock.locked, isFalse);
  });

  testWidgets('settings turn the lock on with a repeated PIN and off again',
      (tester) async {
    tester.view.physicalSize = const Size(800, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final lock = await _lock(tester);
    await pumpScreen(tester,
        Scaffold(body: ListView(children: [AppLockSettings(lock: lock)])));
    expect(find.textContaining('recovery key'), findsOneWidget);

    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    await _type(tester, '2580');
    await tester.tap(find.text('Continue'));
    await tester.pumpAndSettle();
    await _type(tester, '2581');
    await tester.tap(find.text('Continue'));
    await tester.pumpAndSettle();
    expect(find.textContaining('do not match'), findsOneWidget);
    expect(lock.enabled, isFalse);

    for (var i = 0; i < 2; i++) {
      await _type(tester, '2580');
      await tester.tap(find.text('Continue'));
      await _type(tester, '');
      await tester.pumpAndSettle();
    }
    expect(lock.enabled, isTrue);
    expect(find.text('Change PIN'), findsOneWidget);

    // Turning it off needs the PIN too.
    await tester.tap(find.byType(Switch).first);
    await tester.pumpAndSettle();
    await _type(tester, '2580');
    await tester.pumpAndSettle();
    expect(lock.enabled, isFalse);
  });
}
