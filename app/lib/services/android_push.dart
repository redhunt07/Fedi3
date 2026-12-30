/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../model/core_config.dart';
import '../state/app_state.dart';
import 'background_service.dart';
import 'mobile_push_service.dart';
import 'relay_capabilities.dart';

/// Who tells this phone that something is waiting at the relay.
enum PushSource {
  /// Google or an app of UnifiedPush: a wakeup has already arrived.
  push,

  /// The registration is under way; the service waits for news meanwhile.
  starting,

  /// The service of the app, which stays on, as the user chose.
  service,

  /// The same, because this phone has no Google services.
  noGoogle,

  /// The same, because the app of UnifiedPush is gone.
  noApp,

  /// The same, because the account has no relay: nobody could send wakeups.
  noAccountRelay,

  /// The same, because the relay cannot send wakeups.
  noRelay,

  /// The same, because the push service refused the registration.
  refused,
}

/// Registers this phone for the wakeups of its relay.
///
/// Google is the default and needs nothing from the user. A phone without it, or
/// a relay that cannot send wakeups, keeps the service that waits for news by
/// itself. The Kotlin side (PushWake.kt) keeps the state, because it also works
/// with the interface closed.
class AndroidPush extends ChangeNotifier {
  AndroidPush._({bool? supported, Future<bool> Function()? wanted})
      : _supported = supported ?? Platform.isAndroid,
        _wanted = wanted ?? BackgroundService.isEnabled;

  @visibleForTesting
  factory AndroidPush.forTesting({Future<bool> Function()? wanted}) =>
      AndroidPush._(supported: true, wanted: wanted ?? () async => true);

  static final AndroidPush instance = AndroidPush._();

  static const channel = MethodChannel('org.fedi3.client/push');

  /// The choices other than the package of an app of UnifiedPush.
  static const google = 'google';
  static const service = 'service';

  /// The registration on the relay is sent again after this time, so that it
  /// survives a relay that lost it.
  static const _renewal = Duration(hours: 24);

  /// The same while no wakeup has arrived yet: the first may have been lost.
  static const _retryAfter = Duration(minutes: 10);

  final bool _supported;

  /// Whether the user wants notifications with the app closed.
  final Future<bool> Function() _wanted;

  AppState? _app;
  CoreConfig? _bound;
  Future<void>? _running;
  bool _again = false;
  bool _retry = false;
  String? _sent;
  DateTime? _sentAt;

  bool get supported => _supported;

  /// What the user picked: [google], [service] or a package in [apps].
  String choice = google;

  /// The apps of UnifiedPush on this phone, by package.
  Map<String, String> apps = const {};
  PushSource source = PushSource.starting;

  void start(AppState app) {
    if (!_supported || _app != null) return;
    _app = app;
    _bound = app.config;
    app.addListener(_onAccount);
    channel.setMethodCallHandler((call) async {
      if (call.method == 'changed') await sync(retry: false);
    });
    unawaited(sync());
  }

  @override
  void dispose() {
    _app?.removeListener(_onAccount);
    super.dispose();
  }

  static bool _same(CoreConfig? a, CoreConfig? b) =>
      a?.username == b?.username && a?.relayWs == b?.relayWs;

  void _onAccount() {
    if (!_same(_bound, _app?.config)) unawaited(sync());
  }

  void setForeground(bool foreground) {
    if (_app != null && foreground) unawaited(sync());
  }

  Future<void> choose(String value) async {
    _sent = null;
    choice = value;
    source = value == service ? PushSource.service : PushSource.starting;
    notifyListeners();
    await channel.invokeMethod<void>('choose', value);
    await sync();
  }

  /// Brings the phone and the relay to what the user chose. A call that comes
  /// while one is running runs once more after it.
  ///
  /// Without [retry] a refusal of the push service is final until the app is
  /// opened again: asking at once would only bring the same answer.
  Future<void> sync({bool retry = true}) {
    _again = true;
    _retry = _retry || retry;
    return _running ??= () async {
      try {
        while (_again) {
          _again = false;
          final again = _retry;
          _retry = false;
          await _sync(retry: again);
        }
      } catch (error) {
        // The relay or the network: what worked goes on, the next opening of the
        // app tries again.
        debugPrint('[push] not registered: $error');
      } finally {
        _running = null;
        notifyListeners();
      }
    }();
  }

  Future<Map<String, dynamic>> _state() async =>
      await channel.invokeMapMethod<String, dynamic>('state') ?? const {};

  Future<void> _sync({required bool retry}) async {
    var state = await _state();
    final installation = state['installation'] as String?;
    if (installation == null) return;
    choice = state['choice'] as String? ?? google;
    apps = (state['apps'] as Map?)?.cast<String, String>() ?? const {};
    if (state['works'] == true) source = PushSource.push;

    final config = _app?.config;
    final closing = _bound;
    if (!_same(closing, config)) {
      _bound = config;
      _sent = null;
      if (closing != null) await _revoke(closing, installation);
    }

    final distributor = switch (choice) {
      service => null,
      google => state['google'] == true ? state['self'] as String : null,
      _ => apps.containsKey(choice) ? choice : null,
    };
    final hasRelay = config != null &&
        config.relayWs.trim().isNotEmpty &&
        config.relayToken.trim().isNotEmpty;
    if (!hasRelay || distributor == null || !await _wanted()) {
      if (config != null) await _revoke(config, installation);
      source = switch (choice) {
        service => PushSource.service,
        _ when config != null && !hasRelay => PushSource.noAccountRelay,
        google when state['google'] != true => PushSource.noGoogle,
        google => PushSource.service,
        _ when distributor == null => PushSource.noApp,
        _ => PushSource.service,
      };
      return;
    }

    // Again also when nothing changed, as the push services ask, but not at
    // every return to the app.
    final sentAt = _sentAt;
    final endpoint = state['endpoint'] as String?;
    final fresh = endpoint != null &&
        endpoint == _sent &&
        sentAt != null &&
        DateTime.now().difference(sentAt) <
            (state['works'] == true ? _renewal : _retryAfter);
    if (fresh) {
      if (state['works'] != true) source = PushSource.starting;
      return;
    }

    if (endpoint == null && state['failure'] != null && !retry) {
      source = PushSource.refused;
      return;
    }

    // An address that has just arrived is only passed on.
    if (retry) {
      final relay = await RelayCapabilities.pushConfig(config);
      final vapid = relay['vapid_public_key'] as String?;
      if (relay['enabled'] != true ||
          vapid == null ||
          !(relay['providers'] as List).contains('unifiedpush')) {
        await channel.invokeMethod<void>('unregister');
        source = PushSource.noRelay;
        return;
      }
      await channel.invokeMethod<void>('register', {
        'scope': await MobilePushService.scopeFor(config),
        'vapid': vapid,
        'distributor': distributor,
      });
      // Another key or service starts from an empty address; the new one comes
      // with a "changed" call.
      state = await _state();
    }
    final address = state['endpoint'] as String?;
    if (address == null) {
      source =
          state['failure'] == null ? PushSource.starting : PushSource.refused;
      return;
    }
    final publicKey = state['pub_key'] as String?;
    final auth = state['auth'] as String?;
    // The relay answers with a first wakeup, which shows that push works here.
    await RelayCapabilities.registerPush(config, 'unifiedpush', address,
        installationId: installation,
        webpushKeys: publicKey == null || auth == null
            ? null
            : {'pub_key': publicKey, 'auth': auth});
    _sent = address;
    _sentAt = DateTime.now();
    await channel.invokeMethod<void>('onRelay', address);
    state = await _state();
    source = state['works'] == true ? PushSource.push : PushSource.starting;
  }

  /// The phone stops at once, also when the relay does not answer: its next
  /// wakeup is then refused by the push service, and the relay forgets it.
  Future<void> _revoke(CoreConfig config, String installation) async {
    final registered = (await _state())['endpoint'] != null;
    await channel.invokeMethod<void>('unregister');
    _sent = null;
    if (!registered) return;
    try {
      await RelayCapabilities.unregisterPush(config,
          installationId: installation);
    } catch (error) {
      debugPrint('[push] registration left on the relay: $error');
    }
  }
}
