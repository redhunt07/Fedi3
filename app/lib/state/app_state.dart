/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../core/core_http.dart';
import '../core/fedi3_core.dart';
import '../model/core_config.dart';
import '../model/profile_content.dart';
import '../model/profile_style.dart';
import '../services/picture_cache.dart';
import '../services/actor_repository.dart';
import '../model/ui_prefs.dart';
import '../services/app_lock.dart';
import '../services/app_activity.dart';
import '../services/background_service.dart';
import '../services/telemetry_service.dart';
import 'account_store.dart';
import 'chat_status_store.dart';
import 'config_store.dart';
import 'device_key.dart';
import 'followed_feeds.dart';
import 'pinned_posts.dart';
import 'news_store.dart';
import 'moderation_store.dart';
import 'story_seen_store.dart';
import 'peer_presence_store.dart';
import 'post_updates.dart';
import 'prefs_store.dart';
import '../services/media_upload_service.dart';

/// Probes `/_fedi3/health` (C12/H-51). Injectable for tests.
typedef CoreHealthCheck = Future<bool> Function(CoreConfig config);

/// Asks the relay whether it accepts the account token of this device: false
/// when it refuses it, null without a clear answer. Injectable for tests.
typedef RelayTokenCheck = Future<bool?> Function(CoreConfig config);

class AppState extends ChangeNotifier {
  AppState({
    required CoreConfig? config,
    required UiPrefs prefs,
    CoreRuntime? core,
    CoreHealthCheck? healthCheck,
    RelayTokenCheck? relayTokenCheck,
    Duration? watchdogInterval = const Duration(seconds: 5),
    bool watchdogEnabled = true,
    Duration restartBaseDelay = const Duration(seconds: 2),
    int restartMaxAttempts = 5,
    bool configCorrupt = false,
    bool credentialsUnavailable = false,
    bool prefsCorrupt = false,
  })  : _config = config,
        _prefs = prefs,
        _core = core,
        _healthCheck = healthCheck,
        _relayTokenCheck = relayTokenCheck ?? _askRelay,
        _watchdogInterval = watchdogInterval,
        _watchdogEnabled = watchdogEnabled,
        _restartBaseDelay = restartBaseDelay,
        _restartMaxAttempts = restartMaxAttempts,
        _configCorrupt = configCorrupt,
        _credentialsUnavailable = credentialsUnavailable,
        _prefsCorrupt = prefsCorrupt {
    MediaUploadService.quality = prefs.mediaQuality;
    ActorRepository.instance.core = () => isRunning ? _config : null;
  }

  CoreConfig? _config;
  UiPrefs _prefs;
  int? _coreHandle;
  Future<void>? _stopFuture;
  Future<void> _prefsWrites = Future<void>.value();
  String? _lastError;
  int _unreadNotifications = 0;
  int _unreadChats = 0;

  final CoreRuntime? _core;
  final CoreHealthCheck? _healthCheck;
  final RelayTokenCheck _relayTokenCheck;
  final Duration? _watchdogInterval;
  final bool _watchdogEnabled;
  final Duration _restartBaseDelay;
  final int _restartMaxAttempts;
  bool _configCorrupt;
  bool _credentialsUnavailable;
  bool _prefsCorrupt;

  /// Mobile platforms have no HOME, so the core cannot derive a writable data
  /// directory. The runner supplies the app support directory here.
  String? _coreDataDirBase;

  Timer? _watchdog;
  Future<void>? _starting;
  bool _restarting = false;
  int _restartAttempt = 0;
  DateTime? _restartAfter;
  bool _relayRefused = false;
  DateTime? _nextRelayCheck;
  bool _disposed = false;

  /// Configuration the running core was actually started with. The core binds
  /// one port and keeps that configuration, so it must be compared before a
  /// start request is treated as a no-op.
  CoreConfig? _activeConfig;

  CoreConfig? get config => _config;
  UiPrefs get prefs => _prefs;
  int? get coreHandle => _coreHandle;
  bool get isRunning => _coreHandle != null;
  String? get lastError => _lastError;

  /// The core runs, but the relay does not accept the token of this device:
  /// nothing reaches the network until the token is corrected.
  bool get relayRefused => isRunning && _relayRefused;
  bool get configCorrupt => _configCorrupt;
  bool get credentialsUnavailable => _credentialsUnavailable;
  bool get prefsCorrupt => _prefsCorrupt;
  int get unreadNotifications => _unreadNotifications;
  int get unreadChats => _unreadChats;

  final _unreadChanges = _Signal();

  /// Tells when the unread counters or the read positions change. They change
  /// at every message, so they do not notify the listeners of the whole state,
  /// which would build every visible page again. What does notify those
  /// listeners is told here as well.
  Listenable get unreadChanges => _unreadChanges;

  CoreRuntime get _runtime => _core ?? Fedi3Core.instance;

  /// Tells the native core whether the client is visible. Background workers
  /// stretch their network cadence so a phone stops waking the radio for an
  /// app nobody is looking at. Without a core it is the profile of the next one:
  /// Android starts a new process for a wakeup, and a core that begins as if the
  /// app were open reads every feed again. No-op when the injected runtime does
  /// not support the profile switch.
  void setPowerMode(int mode) {
    final handle = _coreHandle ?? 0;
    final runtime = _runtime;
    if (runtime is PowerAwareCore) {
      try {
        (runtime as PowerAwareCore).setPowerMode(handle, mode);
      } catch (_) {
        // A core built before the power API keeps its cadence.
      }
    }
  }

  /// Loopback health probe used by the background supervisor.
  Future<bool> probeCoreHealth() async {
    final cfg = _config;
    if (cfg == null) return false;
    return _probeHealth(cfg);
  }

  /// Supervisors may outlive a native handle stopped by another Flutter engine.
  /// Clear that stale ownership before asking startCore to reuse its config.
  Future<bool> ensureCoreRunning() async {
    if (isRunning && await probeCoreHealth()) return true;
    await stopCore();
    await startCore();
    return isRunning && await probeCoreHealth();
  }

  /// Leaves the running core to another owner in the same process: the app and
  /// the Android service share it. The next start takes it up again.
  void leaveCore() {
    _stopWatchdog();
    _coreHandle = null;
    _activeConfig = null;
    notifyListeners();
  }

  /// Waits for the core to answer, without starting it: on a phone it stops
  /// while another app, such as the file picker, is in front, and the app
  /// starts it again on return.
  Future<bool> waitForCore(
      {Duration timeout = const Duration(seconds: 30)}) async {
    const pause = Duration(milliseconds: 300);
    for (var waited = Duration.zero; !_disposed; waited += pause) {
      if (isRunning && await probeCoreHealth()) return true;
      if (waited >= timeout) break;
      await Future<void>.delayed(pause);
    }
    return false;
  }

  @override
  void notifyListeners() {
    if (_disposed) return;
    super.notifyListeners();
    _unreadChanges.notify();
  }

  void markCoreDead([String? error]) {
    final handle = _coreHandle;
    _coreHandle = null;
    _activeConfig = null;
    if (handle != null) {
      final operation = _releaseHandle(handle).catchError((Object e) {
        TelemetryService.record('core_stop_failed', e.toString());
      });
      late final Future<void> tracked;
      tracked = operation.whenComplete(() {
        if (identical(_stopFuture, tracked)) _stopFuture = null;
      });
      _stopFuture = tracked;
      unawaited(tracked);
    }
    _lastError = error;
    _unreadNotifications = 0;
    _unreadChats = 0;
    if (error != null && error.trim().isNotEmpty) {
      TelemetryService.record('core_dead', error);
    }
    notifyListeners();
  }

  Future<void> _releaseHandle(int handle) async {
    final runtime = _runtime;
    if (runtime is AsyncCoreStop) {
      await (runtime as AsyncCoreStop).stopAsync(handle);
    } else {
      runtime.stop(handle);
    }
  }

  void _notifyUnread() {
    if (!_disposed) _unreadChanges.notify();
  }

  void incrementUnreadNotifications([int delta = 1]) {
    _unreadNotifications = (_unreadNotifications + delta).clamp(0, 1 << 30);
    _notifyUnread();
  }

  void clearUnreadNotifications() {
    if (_unreadNotifications == 0) return;
    _unreadNotifications = 0;
    _notifyUnread();
  }

  void incrementUnreadChats([int delta = 1]) {
    _unreadChats = (_unreadChats + delta).clamp(0, 1 << 30);
    _notifyUnread();
  }

  void setUnreadChats(int value) {
    final next = value.clamp(0, 1 << 30);
    if (_unreadChats == next) return;
    _unreadChats = next;
    _notifyUnread();
  }

  void clearUnreadChats() {
    if (_unreadChats == 0) return;
    _unreadChats = 0;
    _notifyUnread();
  }

  static Future<AppState> load({
    CoreRuntime? core,
    CoreHealthCheck? healthCheck,
    Duration? watchdogInterval,
    bool watchdogEnabled = true,
  }) async {
    // Before anything reads the configuration: an interrupted account switch
    // would otherwise show half of one account and half of another.
    await AccountStore.recover();
    final configResult = await ConfigStore.loadSecure();
    final prefsResult = await PrefsStore.load();
    final cfgData = configResult.data;
    final state = AppState(
      config: cfgData == null ? null : CoreConfig.fromJson(cfgData),
      prefs: await _withArrivedAccountPrefs(prefsResult.prefs),
      core: core,
      healthCheck: healthCheck,
      watchdogInterval: watchdogInterval,
      watchdogEnabled: watchdogEnabled,
      configCorrupt: configResult.isCorrupt,
      credentialsUnavailable: configResult.isUnavailable,
      prefsCorrupt: prefsResult.corrupt,
    );
    if (configResult.isCorrupt || configResult.isUnavailable) {
      state._lastError = configResult.error;
    }
    state._otherAccounts = AccountStore.list();
    return state;
  }

  /// Stores the account preferences that an account switch left to apply.
  static Future<UiPrefs> _withArrivedAccountPrefs(UiPrefs prefs) async {
    final arrived = AccountStore.takeAccountPrefs();
    if (arrived == null) return prefs;
    final next = prefs.withAccountJson(arrived);
    await PrefsStore.write(next);
    AccountStore.dropAccountPrefs();
    return next;
  }

  // ---------------------------------------------------------------------------
  // Several accounts on one device. One is open; the others wait apart.
  // ---------------------------------------------------------------------------

  List<AccountSummary> _otherAccounts = const [];
  int _accountEpoch = 0;
  bool _switchingAccount = false;

  /// The accounts of this device that are not the open one.
  List<AccountSummary> get otherAccounts => _otherAccounts;

  /// Changes whenever another account is opened: the interface of the
  /// previous one is thrown away as a whole instead of being updated.
  int get accountEpoch => _accountEpoch;
  bool get switchingAccount => _switchingAccount;

  /// Opens the waiting account [id] and puts the open one aside.
  Future<void> switchAccount(String id) => _changeAccount(open: id);

  /// Puts the open account aside and leaves the app ready for a sign-in or a
  /// sign-up. The first-run screen offers the way back.
  Future<void> beginAddAccount() => _changeAccount();

  /// Removes the open account from this device. When others wait, the one
  /// used before it is opened.
  Future<void> removeAccount() async {
    final next = _otherAccounts.isEmpty ? null : _otherAccounts.last.id;
    await _changeAccount(open: next, keep: false);
  }

  Future<void> _changeAccount({String? open, bool keep = true}) async {
    if (_switchingAccount) return;
    if (coreHeld) throw StateError('call in progress');
    _switchingAccount = true;
    notifyListeners();
    try {
      // The contacts of the account that closes see it leave.
      try {
        await PeerPresenceStore.instance
            .leave(PresenceStatus.offline)
            .timeout(const Duration(seconds: 3));
      } catch (_) {}
      // A start in flight would leave a core running for the closing account.
      await _starting;
      await stopCore();
      // Writes in flight belong to the account that closes.
      await _configWrites;
      await _prefsWrites;
      final closing = _config;
      if (closing != null && !keep) {
        ConfigStore.clear();
        await AccountStore.clearOpenAccountFiles();
        await PictureCache.instance?.clear();
      }
      await AccountStore.swap(
        park: closing != null && keep ? AccountSummary.of(closing) : null,
        accountPrefs: _prefs.accountJson(),
        open: open,
      );
      await BackgroundService.stopForAccountSwitch();
    } finally {
      // Also after a failure: the files on disk say which account is open.
      final result = await ConfigStore.loadSecure();
      final prefs = await _withArrivedAccountPrefs(_prefs);
      final others = AccountStore.list();
      // From here on without a pause: a frame drawn halfway would show one
      // account with the data of the other.
      _config = result.data == null ? null : CoreConfig.fromJson(result.data!);
      _configCorrupt = result.isCorrupt;
      _credentialsUnavailable = result.isUnavailable;
      _lastError = result.error;
      _prefs = prefs;
      _otherAccounts = others;
      // Nothing in memory may outlive its account.
      ModerationStore.instance.clear();
      FollowedFeeds.instance.clear();
      PinnedPosts.instance.clear();
      NewsStore.instance.clear();
      PostUpdates.clear();
      StorySeenStore.clear();
      PeerPresenceStore.instance.stop();
      ChatStatusStore.reset();
      _unreadNotifications = 0;
      _unreadChats = 0;
      _relayRefused = false;
      _nextRelayCheck = null;
      _restartAttempt = 0;
      _restartAfter = null;
      if (_config == null && others.isEmpty) {
        // The last account left: the PIN protected its data.
        AppLock.instance.clear();
      }
      _accountEpoch++;
      _switchingAccount = false;
      notifyListeners();
    }
  }

  Future<void> reloadConfig() async {
    final result = await ConfigStore.loadSecure();
    _configCorrupt = result.isCorrupt;
    _credentialsUnavailable = result.isUnavailable;
    _lastError = result.error;
    if (result.data != null) _config = CoreConfig.fromJson(result.data!);
    notifyListeners();
  }

  Future<void> _configWrites = Future<void>.value();

  Future<void> saveConfig(CoreConfig cfg) async {
    // A write that arrives late must not land in the files of the account
    // that is being opened.
    if (_switchingAccount) throw StateError('account switch in progress');
    // Atomic write first: if it fails, the previous config stays authoritative.
    final write =
        _configWrites.then((_) => ConfigStore.writeSecure(cfg.toJson()));
    _configWrites =
        write.then<void>((_) {}, onError: (Object _, StackTrace __) {});
    await write;
    // Signing in again to an account that waits here replaces that copy.
    for (final other in _otherAccounts) {
      if (other.isSameAccount(cfg.username, cfg.domain)) {
        await AccountStore.forget(other.id);
        _otherAccounts = AccountStore.list();
      }
    }
    _config = cfg;
    _configCorrupt = false;
    _credentialsUnavailable = false;
    notifyListeners();
  }

  /// Whole-snapshot replacement is reserved for explicit backup restore.
  Future<void> savePrefs(UiPrefs prefs) => _enqueuePrefs((_) => prefs);

  /// Evaluate UI mutations against the latest persisted snapshot, not a stale
  /// build() capture. Read cursors merge monotonically across concurrent chats.
  Future<void> updatePrefs(UiPrefs Function(UiPrefs) change) =>
      _enqueuePrefs((current) {
        final next = change(current);
        int latest(int a, int b) => a > b ? a : b;
        final threads = Map<String, int>.from(current.chatThreadSeenMs);
        next.chatThreadSeenMs.forEach((id, value) {
          threads[id] = latest(threads[id] ?? 0, value);
        });
        return next.copyWith(
          lastChatSeenMs: latest(current.lastChatSeenMs, next.lastChatSeenMs),
          lastNotificationsSeenMs: latest(
              current.lastNotificationsSeenMs, next.lastNotificationsSeenMs),
          chatThreadSeenMs: threads,
        );
      });

  Future<void> _enqueuePrefs(UiPrefs Function(UiPrefs) change) {
    final operation = _prefsWrites.then((_) async {
      final prev = _prefs;
      final next = change(prev);
      await PrefsStore.write(next);
      _prefs = next;
      MediaUploadService.quality = next.mediaQuality;
      _prefsCorrupt = false;
      if (next.differsOnlyInReadPositions(prev)) {
        _notifyUnread();
      } else {
        notifyListeners();
      }
      if ((prev.telemetryEnabled || prev.clientMonitoringEnabled) &&
          !(next.telemetryEnabled || next.clientMonitoringEnabled)) {
        await TelemetryService.clear();
      }
    });
    _prefsWrites =
        operation.then<void>((_) {}, onError: (Object _, StackTrace __) {});
    return operation;
  }

  // ---------------------------------------------------------------------------
  // Core lifecycle (AP-01..06, P0-12/D3).
  // ---------------------------------------------------------------------------

  /// Points the core data directory at a writable app-private path.
  /// Only needed on platforms that expose no HOME (Android).
  void useCoreDataDirBase(String? path) => _coreDataDirBase = path;

  /// Background suspension hold: an active call keeps the core alive even
  /// when the UI leaves the foreground, because call signaling runs in it.
  int _coreHold = 0;
  bool get coreHeld => _coreHold > 0;

  /// In the background of Android the service starts and stops the core. The
  /// hidden app must not start its own: both would ring for the same call.
  bool get leftToService => AppActivity.shouldStopCore(
      platform: defaultTargetPlatform, coreHeld: coreHeld);
  void holdCore() => _coreHold++;
  void releaseCore() {
    if (_coreHold > 0) _coreHold--;
  }

  /// Starts the core. The FFI contract guarantees that a normal return means
  /// the server is listening, so the handle is stored only after that.
  /// The core refused a login because the data directory of that username
  /// holds another identity (see `set_aside_other_identity` in the core).
  static bool isOtherIdentityError(Object? error) {
    final text = '$error';
    return text.contains('belongs to a different identity') ||
        text.contains('existing account identity differs');
  }

  bool _setAsideOtherIdentity = false;

  /// [setAsideOtherIdentity] is for the person's retry after such a refusal:
  /// the next start renames the old data instead of refusing. One start only.
  Future<void> startCore({bool setAsideOtherIdentity = false}) async {
    _setAsideOtherIdentity = setAsideOtherIdentity;
    try {
      await _startCore();
    } finally {
      _setAsideOtherIdentity = false;
    }
  }

  Future<void> _startCore() async {
    // The files on disk are changing owner: the new account starts its core.
    if (_switchingAccount) return;
    final stopping = _stopFuture;
    if (stopping != null) await stopping;
    if (_config == null || _switchingAccount) return;

    // AP-06: one FFI call at a time. A start already in flight keeps running
    // with the configuration captured when it began, so wait for it and then
    // re-read the configuration before trusting the running handle.
    final pending = _starting;
    if (pending != null) await pending;
    if (_config == null || _switchingAccount) return;

    var cfg = _config!;
    if (_coreHandle != null) {
      final active = _activeConfig;
      if (active != null &&
          jsonEncode(active.toCoreStartJson()) ==
              jsonEncode(cfg.toCoreStartJson())) {
        return;
      }
      // The watchdog can restart the core while replaceConfig is still saving
      // the new configuration, leaving the old one live. Replace it.
      await stopCore();
      final current = _config;
      if (current == null) return;
      cfg = current;
    }
    if (!_restarting) {
      _restartAttempt = 0;
      _restartAfter = null;
    }

    final future = _startCoreInternal(cfg);
    _starting = future;
    try {
      await future;
    } finally {
      _starting = null;
    }
  }

  Future<void> _startCoreInternal(CoreConfig cfg) async {
    _lastError = null;
    try {
      var effective = cfg;

      String normalizeRelayWs(String v) {
        var s = v.trim().replaceAll(RegExp(r'/+$'), '');
        if (s.startsWith('https://')) {
          return 'wss://${s.substring('https://'.length)}';
        }
        if (s.startsWith('http://')) {
          return 'ws://${s.substring('http://'.length)}';
        }
        if (s.startsWith('ws://')) {
          final pb = effective.publicBaseUrl.trim();
          if (pb.startsWith('https://')) {
            return 'wss://${s.substring('ws://'.length)}';
          }
        }
        return s;
      }

      final normalizedRelayWs = normalizeRelayWs(effective.relayWs);
      if (normalizedRelayWs != effective.relayWs.trim()) {
        effective = effective.copyWith(relayWs: normalizedRelayWs);
        await saveConfig(effective);
      }

      if (!(effective.relayWs.startsWith('ws://') ||
          effective.relayWs.startsWith('wss://'))) {
        throw StateError(
            'Relay WS must start with ws:// or wss:// (got: ${effective.relayWs})');
      }

      if (effective.relayToken.trim().length < 16) {
        final prev = effective.relayToken.trim();
        effective = effective.copyWith(
          relayToken: CoreConfig.randomToken(),
          previousRelayToken:
              prev.isEmpty ? effective.previousRelayToken : prev,
        );
        await saveConfig(effective);
      }
      if (effective.internalToken.trim().isEmpty) {
        effective = effective.copyWith(internalToken: CoreConfig.randomToken());
        await saveConfig(effective);
      }

      final payload = effective.toCoreStartJson();
      final dataDirBase = _coreDataDirBase?.trim();
      if (dataDirBase != null && dataDirBase.isNotEmpty) {
        payload['data_dir_base'] = dataDirBase.replaceAll(RegExp(r'/+$'), '');
      }
      // Never saved with the configuration: the core encrypts the account
      // key on disk with it. Throws when the key exists but is locked.
      final storageKey = await DeviceKey.forCoreStart();
      if (storageKey != null) payload['storage_key_b64'] = storageKey;
      if (_setAsideOtherIdentity) {
        _setAsideOtherIdentity = false;
        payload['set_aside_other_identity'] = true;
      }
      final handle = _runtime.startJson(jsonEncode(payload));
      if (handle <= 0) {
        throw StateError('core start returned invalid handle ($handle)');
      }
      _coreHandle = handle;
      _activeConfig = effective;
      _relayRefused = false;
      _nextRelayCheck = null;
      _restartAttempt = 0;
      _startWatchdog();
    } catch (e) {
      // AP-02/P0-10: never keep a stale handle when FFI throws.
      _coreHandle = null;
      _activeConfig = null;
      _lastError = e.toString();
      debugPrint('[core] not started: $e');
      TelemetryService.record(
          'core_start_failed', _lastError ?? 'unknown error');
      _startWatchdog();
    }
    notifyListeners();
  }

  bool _accountProfileRefreshing = false;
  Future<void> refreshAccountProfile() async {
    final cfg = _config;
    if (!isRunning || cfg == null || _accountProfileRefreshing) {
      return;
    }
    _accountProfileRefreshing = true;
    try {
      final result = await CoreApi(config: cfg).fetchAccountProfile();
      if (!identical(cfg, _config) || !isRunning || result['profile'] is! Map) {
        return;
      }
      final p = Map<String, dynamic>.from(result['profile'] as Map);
      List<String> strings(String key) =>
          (p[key] as List? ?? []).map((v) => v.toString()).toList();
      final updated = cfg.copyWith(
          displayName: p['display_name'] as String? ?? '',
          summary: ProfileContent.toPlainText(p['summary'] as String? ?? ''),
          iconUrl: p['icon_url'] as String? ?? '',
          iconMediaType: p['icon_media_type'] as String? ?? '',
          imageUrl: p['image_url'] as String? ?? '',
          imageMediaType: p['image_media_type'] as String? ?? '',
          backgroundUrl: p['background_url'] as String? ?? '',
          backgroundMediaType: p['background_media_type'] as String? ?? '',
          profileStyle: ProfileStyle.entries(p['profile_style']),
          profileFields: (p['profile_fields'] as List? ?? [])
              .whereType<Map>()
              .map((v) => ProfileFieldKV(
                  name: v['name']?.toString() ?? '',
                  value:
                      ProfileContent.toPlainText(v['value']?.toString() ?? '')))
              .toList(),
          manuallyApprovesFollowers: p['manually_approves_followers'] == true,
          blockedDomains: strings('blocked_domains'),
          blockedActors: strings('blocked_actors'));
      if (jsonEncode(cfg.toJson()) != jsonEncode(updated.toJson())) {
        await saveConfig(updated);
        if (identical(_config, updated)) _activeConfig = updated;
      }
    } catch (_) {/* Offline cores retain the last known profile. */} finally {
      _accountProfileRefreshing = false;
    }
  }

  Future<void> stopCore() async {
    final current = _stopFuture;
    if (current != null) return current;
    final operation = _stopCoreInner();
    _stopFuture = operation;
    try {
      await operation;
    } finally {
      _stopFuture = null;
    }
  }

  Future<void> _stopCoreInner() async {
    final handle = _coreHandle;
    _coreHandle = null;
    _activeConfig = null;
    _stopWatchdog();
    _lastError = null;
    if (handle == null) {
      _coreHandle = null;
      CoreHttp.dropConnections();
      notifyListeners();
      return;
    }
    try {
      await _releaseHandle(handle);
    } catch (e) {
      _lastError = e.toString();
      TelemetryService.record(
          'core_stop_failed', _lastError ?? 'unknown error');
    } finally {
      // AP-03: the handle is always cleared, even if the native stop failed.
      _coreHandle = null;
      // The core binds the same port when it restarts: pooled keep-alive
      // sockets point at the dead process and would fail the next request.
      CoreHttp.dropConnections();
    }
    notifyListeners();
  }

  /// P0-12/D3/AP-05: stop → persist → start. On failure the previous config is
  /// restored and the core is restarted, so the UI never stays empty.
  Future<bool> replaceConfig(
    CoreConfig cfg, {
    bool setAsideOtherIdentity = false,
  }) async {
    final previous = _config;
    await stopCore();
    await saveConfig(cfg);
    await startCore(setAsideOtherIdentity: setAsideOtherIdentity);
    if (_coreHandle != null) return true;

    final failure = _lastError ?? 'core failed to start';
    if (previous != null) {
      try {
        await saveConfig(previous);
        await startCore();
      } catch (e) {
        _lastError = '$failure; rollback failed: $e';
      }
    }
    throw StateError(_lastError ?? failure);
  }

  // ---------------------------------------------------------------------------
  // Watchdog (C12/H-51/AP-04).
  // ---------------------------------------------------------------------------

  void _startWatchdog() {
    _stopWatchdog();
    if (!_watchdogEnabled || _watchdogInterval == null) return;
    _scheduleWatchdog();
  }

  /// Health probing is a loopback HTTP request. Keep the 5 s cadence while the
  /// UI is visible; once it is gone, four times the interval is plenty to
  /// notice a dead core without waking the CPU as often.
  void _scheduleWatchdog() {
    _watchdog?.cancel();
    _watchdog = null;
    final base = _watchdogInterval;
    if (!_watchdogEnabled || base == null || _disposed) return;
    final interval = AppActivity.foreground ? base : base * 4;
    _watchdog = Timer(interval, () {
      unawaited(runWatchdogOnce());
      _scheduleWatchdog();
    });
  }

  void _stopWatchdog() {
    _watchdog?.cancel();
    _watchdog = null;
  }

  Future<bool> _probeHealth(CoreConfig cfg) async {
    final check = _healthCheck;
    if (check != null) {
      try {
        return await check(cfg);
      } catch (_) {
        return false;
      }
    }
    return CoreApi(config: cfg).pingHealth();
  }

  /// One watchdog tick. Exposed so tests can drive it deterministically.
  @visibleForTesting
  Future<void> runWatchdogOnce() async {
    if (_disposed) return;
    final cfg = _config;
    if (cfg == null) return;

    if (_coreHandle == null) {
      await _attemptRestart();
      return;
    }
    final healthy = await _probeHealth(cfg);
    if (healthy) {
      _restartAttempt = 0;
      final due = _nextRelayCheck;
      if (AppActivity.foreground &&
          (due == null || !DateTime.now().isBefore(due))) {
        await checkRelayToken();
      }
      return;
    }
    markCoreDead('core health check failed');
    await _attemptRestart();
  }

  static Future<bool?> _askRelay(CoreConfig cfg) async {
    if (cfg.relayToken.trim().isEmpty || cfg.publicBaseUrl.trim().isEmpty) {
      return null;
    }
    try {
      final me = await CoreApi(config: cfg).fetchRelayMe();
      // An unknown or disabled account is a different problem.
      if (me['known'] != true || me['enabled'] != true) return null;
      return switch (me['token_ok']) { final bool ok => ok, _ => null };
    } catch (_) {
      return null;
    }
  }

  /// Updates [relayRefused]. Without a clear answer the last one stays.
  Future<bool> checkRelayToken() async {
    final cfg = _config;
    if (cfg == null || !isRunning) return false;
    // Set before asking, so that a slow relay is not asked twice.
    _nextRelayCheck = DateTime.now().add(const Duration(minutes: 1));
    final accepted = await _relayTokenCheck(cfg);
    if (_disposed ||
        accepted == null ||
        _config?.relayToken != cfg.relayToken ||
        _config?.username != cfg.username ||
        _config?.publicBaseUrl != cfg.publicBaseUrl) {
      return relayRefused;
    }
    if (accepted) {
      _nextRelayCheck = DateTime.now().add(const Duration(minutes: 10));
    }
    if (_relayRefused == accepted) {
      _relayRefused = !accepted;
      notifyListeners();
    }
    return relayRefused;
  }

  /// Whether [error] comes from a relay that refuses the token. The core
  /// reports the 401 of the relay inside an error of its own.
  Future<bool> isRelayRefusal(Object error) async =>
      error is CoreApiException &&
      (error.isAuth || error.message.contains('401')) &&
      await checkRelayToken();

  Future<void> _attemptRestart() async {
    if (_disposed || !_watchdogEnabled || _restarting || leftToService) return;
    if (_config == null) return;
    if (_restartAttempt >= _restartMaxAttempts) {
      _restartAfter ??= DateTime.now().add(const Duration(minutes: 5));
      if (DateTime.now().isBefore(_restartAfter!)) return;
      _restartAttempt = 0;
      _restartAfter = null;
    }

    _restarting = true;
    try {
      final attempt = _restartAttempt + 1;
      _restartAttempt = attempt;
      final multiplier = 1 << (attempt - 1);
      final delay = _restartBaseDelay * multiplier;
      if (delay > Duration.zero) {
        await Future<void>.delayed(delay);
      }
      if (_disposed || leftToService) return;
      await startCore();
    } finally {
      _restarting = false;
    }
  }

  @override
  void dispose() {
    final handle = _coreHandle;
    _coreHandle = null;
    _activeConfig = null;
    if (handle != null) {
      unawaited(_releaseHandle(handle).catchError((Object e) {
        TelemetryService.record('core_stop_failed', e.toString());
      }));
    }
    _disposed = true;
    _stopWatchdog();
    _unreadChanges.dispose();
    super.dispose();
  }
}

class _Signal extends ChangeNotifier {
  void notify() => notifyListeners();
}
