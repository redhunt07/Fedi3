/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/services/account_backup.dart';
import 'package:fedi3/services/backup_codec.dart';
import 'package:fedi3/services/identity_sync.dart';
import 'package:fedi3/services/pairing_links.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/ui/screens/link_device_screen.dart';
import 'package:fedi3/ui/screens/onboarding_screen.dart';
import 'package:fedi3/ui/screens/pairing_screen.dart';
import 'package:fedi3/ui/widgets/pairing_qr.dart';
import 'package:fedi3/ui/widgets/pairing_scanner.dart';
import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../support/fake_core.dart';
import '../support/fake_file_picker.dart';
import '../support/fake_http.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

const _passphrase = 'a long private passphrase';
const _keys = {
  'private_key_pem': 'account-private-key',
  'chat_identity_public_b64': 'chat-public',
  'chat_identity_secret_b64': 'chat-secret',
};

/// Pumps real time until [done]: the keys are derived on another isolate.
Future<void> _until(WidgetTester tester, bool Function() done) async {
  for (var i = 0; i < 400 && !done(); i++) {
    await tester
        .runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump(const Duration(milliseconds: 100));
  }
  expect(done(), isTrue);
}

Map<String, dynamic> _started(FakeCoreRuntime core) =>
    jsonDecode(core.lastConfigJson!) as Map<String, dynamic>;

void main() {
  late FakeHttpClient client;
  late FakeCoreRuntime newCore;
  late AppState newDevice;

  Future<void> prepare(WidgetTester tester) async {
    await setUpPumpEnv(tester);
    client = FakeHttpClient();
    client.json('GET', '/_fedi3/identity/export', _keys);
    CoreHttp.useTestClient(client);
    newCore = FakeCoreRuntime();
    newDevice = buildTestAppState(config: null, core: newCore);
    addTearDown(() {
      newDevice.dispose();
      CoreHttp.reset();
      resetStoreOverrides();
    });
  }

  void chooseFile(String text) {
    final previous = FileSelectorPlatform.instance;
    FileSelectorPlatform.instance =
        FakeFilePicker([XFile.fromData(utf8.encode(text), name: 'b.json')]);
    addTearDown(() => FileSelectorPlatform.instance = previous);
  }

  testWidgets('an exported backup signs in on a new device', (tester) async {
    await prepare(tester);
    final old = buildTestAppState(config: buildTestConfig());
    addTearDown(old.dispose);
    late String file;
    await tester.runAsync(() async {
      await old.startCore();
      file = await AccountBackup.export(old, _passphrase);
    });
    expect(file, isNot(contains('account-private-key')));
    chooseFile(file);

    await pumpScreen(
        tester,
        OnboardingScreen(
            appState: newDevice, mode: OnboardingMode.loginExisting));
    await settleWithIo(tester);
    await tester.tap(find.text('Import a backup file'));
    await _until(tester, () => find.byType(AlertDialog).evaluate().isNotEmpty);
    await tester.pumpAndSettle();

    Future<void> type(String passphrase) async {
      await tester.enterText(
          find.descendant(
              of: find.byType(AlertDialog), matching: find.byType(TextField)),
          passphrase);
      await tester.pump();
      await tester.tap(find.text('Continue'));
    }

    await type('not the passphrase');
    await _until(tester,
        () => find.textContaining('Wrong passphrase').evaluate().isNotEmpty);
    await tester.pumpAndSettle();
    expect(newDevice.config, isNull);
    await type(_passphrase);
    await _until(tester, () => newCore.startCalls == 1);

    final started = _started(newCore);
    expect(started['username'], 'alice');
    expect(started['relay_token'], old.config!.relayToken);
    expect(started['identity_private_key_pem'], 'account-private-key');
    expect(started['chat_identity_secret_b64'], 'chat-secret');
    expect(started['internal_token'], isNot(old.config!.internalToken));
    // The page of the synchronization follows, and nothing old alerts.
    await _until(tester, () => newDevice.isRunning);
    expect(newDevice.prefs.deviceSyncPending, isTrue);
    await tester.pumpWidget(const SizedBox.shrink());
  });

  testWidgets('a backup without keys warns before it starts a new identity',
      (tester) async {
    await prepare(tester);
    chooseFile(BackupCodec.encode(
        config: buildTestConfig(), prefs: UiPrefs.defaults()));
    await pumpScreen(
        tester,
        OnboardingScreen(
            appState: newDevice, mode: OnboardingMode.loginExisting));
    await settleWithIo(tester);
    await tester.tap(find.text('Import a backup file'));
    await _until(
        tester, () => find.text('Backup without keys').evaluate().isNotEmpty);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await settleWithIo(tester);
    expect(newCore.startCalls, 0);
    expect(newDevice.config, isNull);
    await tester.pumpWidget(const SizedBox.shrink());
  });

  testWidgets('a phone signs in a computer that has no camera', (tester) async {
    await prepare(tester);
    final packages = <String, String>{};
    client.handler = (request) {
      final id = request.url.path.split('/').last;
      if (request.url.path.startsWith('/_fedi3/pair/')) {
        if (request.method == 'PUT') {
          packages['${request.url.host}/$id'] = client.lastBody;
          return FakeHttpResponse(statusCode: 204, body: '');
        }
        final found = packages['${request.url.host}/$id'];
        if (found != null) return FakeHttpResponse(body: found);
      }
      return client.routes['${request.method} ${request.url.path}'] ??
          FakeHttpResponse(statusCode: 404);
    };

    // The relay is not in the directory, so its address is typed.
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    try {
      await pumpScreen(tester, LinkDeviceScreen(appState: newDevice));
      await settleWithIo(tester);
      expect(find.byType(PairingScanner), findsNothing);
      final qr = tester.widget<PairingQr>(find.byType(PairingQr));
      final code = PairingLinks.parseRequest(qr.data)!;
      await tester.tap(find.text('Is your relay not in the list?'));
      await tester.pumpAndSettle();
      await tester.enterText(
          find.widgetWithText(TextField, 'Instance URL (https://...)'),
          'relay.example.test');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await _until(
          tester,
          () => client.requests.any((r) =>
              r.url.host == 'relay.example.test' &&
              r.url.path.startsWith('/_fedi3/pair/')));

      // A relay cannot answer with a package of its own.
      final id = client.requests
          .lastWhere((r) => r.url.host == 'relay.example.test')
          .url
          .path
          .split('/')
          .last;
      late Map<String, dynamic> forged;
      final package = IdentitySync.buildPackage(buildTestConfig(), _keys);
      await tester.runAsync(() async {
        forged = await IdentitySync.seal(package, PairingLinks.newCode());
      });
      packages['relay.example.test/$id'] = jsonEncode(forged);
      await tester.pump(const Duration(seconds: 3));
      await settleWithIo(tester);
      expect(newCore.startCalls, 0);

      // What the phone uploads after it has scanned the QR.
      late Map<String, dynamic> sealed;
      await tester.runAsync(() async {
        sealed = await IdentitySync.seal(package, code);
      });
      packages['relay.example.test/$id'] = jsonEncode(sealed);
      await _until(tester, () => newCore.startCalls == 1);
      expect(
          _started(newCore)['identity_private_key_pem'], 'account-private-key');
      await _until(
          tester, () => find.byType(LinkDeviceScreen).evaluate().isEmpty);
      await tester.pumpWidget(const SizedBox.shrink());
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('a phone that signs in explains the code of a computer',
      (tester) async {
    await prepare(tester);
    await pumpScreen(tester, LinkDeviceScreen(appState: newDevice));
    tester
        .widget<PairingScanner>(find.byType(PairingScanner))
        .onCode(PairingLinks.request(PairingLinks.newCode()).toString());
    await tester.pump();
    expect(find.textContaining('This is not the code to sign in on this phone'),
        findsOneWidget);
    await tester.pumpWidget(const SizedBox.shrink());
  });

  testWidgets('the phone asks before it sends the account to a computer',
      (tester) async {
    await prepare(tester);
    final app = buildTestAppState(config: buildTestConfig());
    addTearDown(app.dispose);
    final uploads = <String, String>{};
    String? copied;
    tester.binding.defaultBinaryMessenger
        .setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') {
        copied = (call.arguments as Map)['text'] as String;
      }
      return null;
    });
    client.handler = (request) {
      if (request.method == 'PUT') {
        uploads[request.url.path.split('/').last] = client.lastBody;
        return FakeHttpResponse(statusCode: 204, body: '');
      }
      return client.routes['${request.method} ${request.url.path}'] ??
          FakeHttpResponse(statusCode: 404);
    };
    // A phone that has not allowed the camera yet.
    for (final name in ['method', 'event', 'deviceOrientation']) {
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          MethodChannel('dev.steenbakker.mobile_scanner/scanner/$name'),
          (call) async => switch (call.method) {
                'state' => 2,
                'request' => false,
                _ => null,
              });
    }
    await tester.runAsync(app.startCore);
    await pumpScreen(tester, PairingScreen(appState: app));
    await _until(tester, () => find.text('Copy code').evaluate().isNotEmpty);
    await tester.ensureVisible(find.text('Copy code'));
    await tester.pump();
    await tester.tap(find.text('Copy code'));
    await tester.pump();
    final offer = PairingLinks.parseOffer(copied!)!;
    expect(offer.relayBase, 'https://relay.example.test');
    expect(uploads.keys, [await IdentitySync.pairingId(offer.code)]);

    final code = PairingLinks.newCode();
    final id = await IdentitySync.pairingId(code);
    Future<void> scan(String answer) async {
      final button = find.text('Scan the code of a computer');
      // The page is a lazy list, scrolled down by the test.
      await tester.drag(find.byType(ListView), const Offset(0, 1000));
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(button);
      await _until(
          tester, () => find.byType(PairingScanner).evaluate().isNotEmpty);
      final onCode =
          tester.widget<PairingScanner>(find.byType(PairingScanner)).onCode;
      // The code of a phone is of no use here, and the page says so.
      onCode(copied!);
      await tester.pump();
      expect(find.textContaining('This is not the code of a computer'),
          findsOneWidget);
      onCode(PairingLinks.request(code).toString());
      await _until(tester, () => find.text(answer).evaluate().isNotEmpty);
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(find.descendant(
          of: find.byType(AlertDialog), matching: find.text(answer)));
      await tester.pump(const Duration(seconds: 1));
    }

    await scan('Cancel');
    await settleWithIo(tester);
    expect(uploads, isNot(contains(id)));

    await scan('Link');
    await _until(tester, () => uploads.containsKey(id));
    final package = await tester.runAsync(() => IdentitySync.open(
        jsonDecode(uploads[id]!) as Map<String, dynamic>, code));
    expect(package!['identity_private_key_pem'], 'account-private-key');
    await _until(
        tester, () => find.textContaining('Sent.').evaluate().isNotEmpty);
    expect(find.byType(QrImageView), findsNothing);
    await tester.pumpWidget(const SizedBox.shrink());
  });
}
