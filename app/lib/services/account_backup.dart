/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../core/core_api.dart';
import '../model/core_config.dart';
import '../state/app_state.dart';
import 'backup_codec.dart';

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
    if (hasIdentity(bundle.config)) return false;
    final current = app.config;
    return current == null ||
        current.username != bundle.config.username ||
        current.publicBaseUrl != bundle.config.publicBaseUrl;
  }

  /// Applies [bundle], or puts the previous account back when it fails.
  static Future<void> restore(AppState app, BackupBundle bundle) async {
    final previous = app.config;
    final previousPrefs = app.prefs;
    // The address of the core, its password and the audio devices belong to
    // each device.
    await app.replaceConfig(bundle.config.copyWith(
      bind: previous?.bind ?? CoreConfig.defaultBind,
      internalToken: previous?.internalToken ?? CoreConfig.randomToken(),
    ));
    try {
      await app.savePrefs(bundle.prefs.copyWith(
        audioInputDeviceId: previousPrefs.audioInputDeviceId,
        audioOutputDeviceId: previousPrefs.audioOutputDeviceId,
      ));
    } catch (_) {
      await app.savePrefs(previousPrefs);
      if (previous != null) await app.replaceConfig(previous);
      rethrow;
    }
  }
}
