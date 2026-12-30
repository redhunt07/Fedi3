import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:cryptography/cryptography.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_secure_storage/flutter_secure_storage.dart';

import '../model/core_config.dart';
import '../state/app_state.dart';
import 'notification_service.dart';
import 'relay_capabilities.dart';

/// Bridge to the push service of Apple; Android has [AndroidPush]. Push carries a wakeup, never chat data.
class MobilePushService {
  MobilePushService._(
      {bool? ios, FlutterSecureStorage? storage, MethodChannel? channel})
      : _iosOverride = ios,
        _storage = storage ??
            const FlutterSecureStorage(
                iOptions: IOSOptions(
                    accessibility:
                        KeychainAccessibility.first_unlock_this_device)),
        _channel = channel ?? const MethodChannel('org.fedi3.client/push');
  @visibleForTesting
  factory MobilePushService.forTesting(
          {required bool ios,
          required FlutterSecureStorage storage,
          required MethodChannel channel}) =>
      MobilePushService._(ios: ios, storage: storage, channel: channel);
  final bool? _iosOverride;
  bool get _ios => _iosOverride ?? Platform.isIOS;
  static final instance = MobilePushService._();
  static bool get supported => Platform.isIOS;
  final MethodChannel _channel;
  final FlutterSecureStorage _storage;
  static const _settingsKey = 'fedi3.mobilePush.v1';
  final status = ValueNotifier<String>('');
  AppState? _app;
  CoreConfig? _boundConfig;
  String _scope = '';
  String _installationId = CoreConfig.randomToken();
  bool _background = false;
  bool enabled = false;
  bool _initialized = false;
  Future<bool>? _sync;
  int _generation = 0;
  Future<void> _settingsWrites = Future<void>.value();
  Map<String, dynamic>? _registration;

  Future<void> initialize(AppState app, {bool background = false}) async {
    if (!_ios || _initialized) return;
    _initialized = true;
    _app = app;
    _background = background;
    _boundConfig = app.config;
    if (app.config != null) _scope = await scopeFor(app.config!);
    String? raw;
    try {
      raw = await _storage.read(key: _settingsKey);
    } catch (_) {
      // A broken keystore entry must not stop push registration; the settings
      // are rewritten below by _persist().
    }
    try {
      final settings =
          raw == null ? null : jsonDecode(raw) as Map<String, dynamic>;
      _installationId =
          settings?['installation_id'] as String? ?? _installationId;
      enabled = settings?['enabled'] == true && settings?['scope'] == _scope;
      _registration = settings?['scope'] == _scope
          ? (settings?['registration'] as Map<String, dynamic>?)
          : null;
    } catch (_) {
      enabled = false;
    }
    await _persist();
    app.addListener(_accountChanged);
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'token' && call.arguments is String && enabled) {
        _registration = {'provider': 'apns', 'token': call.arguments};
        await _persist();
        await _registerRelay();
      } else if (call.method == 'registrationFailed') {
        status.value = 'apns_registration_failed';
      } else if (call.method == 'wake') {
        bool updated = false;
        try {
          if (enabled) updated = await wake();
        } finally {
          await _channel.invokeMethod<void>(
              'completeWake', {'id': call.arguments, 'updated': updated});
        }
      }
    });
    _background = background ||
        (await _channel.invokeMethod<bool>('initialize') ?? false);
    if (enabled && !background) await _channel.invokeMethod<void>('register');
    if (enabled && !background) unawaited(_registerRelay());
  }

  static Future<String> scopeFor(CoreConfig config) async =>
      base64UrlEncode((await Sha256().hash(utf8.encode(
                  '${Uri.parse(config.relayWs).replace(scheme: Uri.parse(config.relayWs).scheme == 'wss' ? 'https' : 'http').origin}\n${config.username}')))
              .bytes)
          .replaceAll('=', '');

  void _accountChanged() {
    final current = _app?.config;
    if (_boundConfig == null ||
        current == null ||
        current.username != _boundConfig!.username ||
        current.relayWs != _boundConfig!.relayWs) {
      if (enabled) unawaited(disable());
    }
  }

  void setForeground(bool foreground) {
    if (!_ios) return;
    _background = !foreground;
    if (foreground && enabled) unawaited(_registerRelay());
  }

  Future<void> enable() async {
    final generation = ++_generation;
    final cfg = _app?.config;
    if (cfg == null) throw StateError('Account required');
    final config = await RelayCapabilities.pushConfig(cfg);
    if (generation != _generation) return;
    const provider = 'apns';
    if (config['enabled'] != true ||
        !(config['providers'] as List).contains(provider)) {
      throw StateError('Push provider not configured on relay');
    }
    // Re-save existing iOS credentials under the background-accessible,
    // device-only keychain class when the user explicitly enables push.
    await _app!.saveConfig(cfg);
    final nextScope = await scopeFor(cfg);
    if (nextScope != _scope) _registration = null;
    _boundConfig = cfg;
    _scope = nextScope;
    enabled = true;
    await _persist();
    if (generation != _generation) return;
    try {
      await _channel.invokeMethod<void>('enable');
      status.value = 'registering';
    } catch (_) {
      if (generation == _generation) {
        enabled = false;
        await _persist();
      }
      rethrow;
    }
  }

  Future<void> _registerRelay() async {
    final cfg = _app?.config;
    final registration = _registration;
    if (!enabled ||
        cfg == null ||
        registration == null ||
        await scopeFor(cfg) != _scope) {
      return;
    }
    try {
      await RelayCapabilities.registerPush(cfg,
          registration['provider'] as String, registration['token'] as String,
          installationId: _installationId);
      status.value = 'registered';
    } catch (_) {
      status.value = 'relay_registration_pending';
    }
  }

  Future<void> _removeRelayRegistration([CoreConfig? captured]) async {
    final cfg = captured ?? _boundConfig;
    if (cfg != null) {
      try {
        await RelayCapabilities.unregisterPush(cfg,
            installationId: _installationId);
      } catch (_) {
        status.value = 'revocation_pending';
      }
    }
  }

  Future<void> disable() async {
    final generation = ++_generation;
    final config = _boundConfig;
    enabled = false;
    await _persist();
    await _removeRelayRegistration(config);
    if (generation == _generation) {
      await _channel.invokeMethod<void>('disable');
    }
    if (generation == _generation) {
      _registration = null;
      await _persist();
      if (status.value != 'revocation_pending') status.value = 'disabled';
    }
  }

  Future<void> _persist() {
    final value = jsonEncode({
      'installation_id': _installationId,
      'enabled': enabled,
      'scope': _scope,
      'registration': _registration
    });
    final write = _settingsWrites
        .then((_) => _storage.write(key: _settingsKey, value: value));
    _settingsWrites =
        write.then<void>((_) {}, onError: (Object _, StackTrace __) {});
    return write;
  }

  /// Coalesce wakeups; never keep a core alive indefinitely in the background.
  Future<bool> wake() => _sync ??= _wake().whenComplete(() => _sync = null);
  Future<bool> _wake() async {
    final app = _app;
    final cfg = app?.config;
    if (!enabled ||
        app == null ||
        cfg == null ||
        await scopeFor(cfg) != _scope) {
      return false;
    }
    final started = !app.isRunning;
    bool hadItems = false;
    try {
      final pending = await RelayCapabilities.pendingPushItems(cfg);
      hadItems = pending > 0;
      if (pending == 0) return false;
      if (started) await app.startCore();
      final deadline = DateTime.now().add(const Duration(seconds: 10));
      while (DateTime.now().isBefore(deadline)) {
        final count = await RelayCapabilities.pendingPushItems(cfg);
        hadItems = hadItems || count > 0;
        if (count == 0) break;
        await Future<void>.delayed(const Duration(milliseconds: 400));
      }
      if (_background && hadItems) {
        await NotificationService.showChatNotification(
            title: 'Fedi3',
            body: app.prefs.localeTag == 'it'
                ? 'Nuove attività disponibili'
                : 'New activity available');
      }
      return hadItems;
    } catch (_) {
      status.value = 'sync_deferred';
      return false;
    } finally {
      if (started && _background) {
        try {
          await app.stopCore().timeout(const Duration(seconds: 5));
        } catch (_) {}
      }
    }
  }
}
