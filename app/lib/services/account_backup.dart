/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';
import '../model/core_config.dart';
import '../state/app_state.dart';
import 'backup_codec.dart';
import 'initial_sync.dart';

/// The keys of the account cannot be read, so a backup would not open it.
class BackupIdentityUnavailable implements Exception {
  const BackupIdentityUnavailable();
}

/// Moves an account between devices through an encrypted file.
class AccountBackup {
  AccountBackup._();

  /// The encrypted backup of the account in use. The keys live in the core, not
  /// in the configuration: without them another device could not sign in.
  static Future<String> export(AppState app, String passphrase) async {
    final config = app.config;
    if (config == null) throw const BackupIdentityUnavailable();
    var full = config;
    if (app.isRunning) {
      final keys = await CoreApi(config: config).exportIdentity();
      String? key(String name) {
        final value = keys[name]?.toString().trim() ?? '';
        return value.isEmpty ? null : value;
      }

      full = config.copyWith(
        identityPrivateKeyPem:
            key('private_key_pem') ?? config.identityPrivateKeyPem,
        chatIdentityPublicB64:
            key('chat_identity_public_b64') ?? config.chatIdentityPublicB64,
        chatIdentitySecretB64:
            key('chat_identity_secret_b64') ?? config.chatIdentitySecretB64,
      );
    }
    if (!hasIdentity(full)) throw const BackupIdentityUnavailable();
    return BackupCodec.encodeEncrypted(
        config: full, prefs: app.prefs, passphrase: passphrase);
  }

  static bool hasIdentity(CoreConfig config) =>
      (config.identityPrivateKeyPem?.trim() ?? '').isNotEmpty;

  /// Backups written up to 0.12.13 hold no keys: they only open an account whose
  /// keys are already on this device.
  static bool needsLocalKeys(AppState app, BackupBundle bundle) {
    return !hasIdentity(bundle.config) && _isNewHere(app, bundle);
  }

  static bool _isNewHere(AppState app, BackupBundle bundle) {
    final current = app.config;
    return current == null ||
        current.username != bundle.config.username ||
        current.publicBaseUrl != bundle.config.publicBaseUrl;
  }

  /// Applies [bundle], or puts the previous account back when it fails.
  static Future<void> restore(AppState app, BackupBundle bundle) async {
    final previous = app.config;
    final previousPrefs = app.prefs;
    try {
      var prefs = bundle.prefs.copyWith(
        audioInputDeviceId: previousPrefs.audioInputDeviceId,
        audioOutputDeviceId: previousPrefs.audioOutputDeviceId,
        deviceSyncPending: false,
      );
      if (_isNewHere(app, bundle)) {
        // Before the core starts: the app shows the copy of the account.
        await InitialSync.begin(app, InitialSync.chatsRead(bundle.prefs));
        prefs = prefs.copyWith(
          deviceSyncPending: true,
          lastChatSeenMs: app.prefs.lastChatSeenMs,
          lastNotificationsSeenMs: app.prefs.lastNotificationsSeenMs,
          chatThreadSeenMs: app.prefs.chatThreadSeenMs,
          chatSeenBaselineMs: app.prefs.chatSeenBaselineMs,
        );
      }
      await app.savePrefs(prefs);
      // The address of the core and its password belong to each device.
      await app.replaceConfig(bundle.config.copyWith(
        bind: previous?.bind ?? CoreConfig.defaultBind,
        internalToken: previous?.internalToken ?? CoreConfig.randomToken(),
      ));
    } catch (_) {
      // replaceConfig puts the previous account back by itself.
      await app.savePrefs(previousPrefs);
      rethrow;
    }
  }
}
