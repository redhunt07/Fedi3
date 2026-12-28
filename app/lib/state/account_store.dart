/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../model/core_config.dart';
import 'config_store.dart';

/// What the account switcher shows of an account that is not the open one.
/// Nothing here is secret: the credentials stay sealed in the system vault.
class AccountSummary {
  const AccountSummary({
    required this.id,
    required this.username,
    required this.domain,
    this.displayName = '',
    this.iconUrl = '',
  });

  /// Names the folder that keeps the account while another one is open.
  final String id;
  final String username;
  final String domain;
  final String displayName;
  final String iconUrl;

  String get handle => '@$username@$domain';
  String get title => displayName.trim().isEmpty ? username : displayName;

  bool isSameAccount(String username, String domain) =>
      this.username == username.toLowerCase() &&
      this.domain.toLowerCase() == domain.toLowerCase();

  factory AccountSummary.of(CoreConfig config, {String? id}) => AccountSummary(
        id: id ?? CoreConfig.randomToken(),
        username: config.username,
        domain: config.domain,
        displayName: config.displayName,
        iconUrl: config.iconUrl,
      );

  static AccountSummary? fromJson(Object? raw) {
    if (raw is! Map) return null;
    final id = raw['id'];
    final username = raw['username'];
    final domain = raw['domain'];
    if (id is! String || !_validId.hasMatch(id)) return null;
    if (username is! String || domain is! String) return null;
    return AccountSummary(
      id: id,
      username: username,
      domain: domain,
      displayName: raw['displayName'] is String ? raw['displayName'] : '',
      iconUrl: raw['iconUrl'] is String ? raw['iconUrl'] : '',
    );
  }

  Map<String, dynamic> toJson() => {
        'id': id,
        'username': username,
        'domain': domain,
        'displayName': displayName,
        'iconUrl': iconUrl,
      };

  /// The id becomes a folder name, so it never holds a path separator.
  static final _validId = RegExp(r'^[A-Za-z0-9_-]{8,64}$');
}

/// Keeps the accounts of this device apart.
///
/// Only one account is open at a time. Every store of the app, the Rust core
/// and the Android keep-alive service read the same files as before, which
/// always belong to the open account. The other accounts wait in a folder of
/// their own, `accounts/<id>/`, and a switch moves one set of files out and
/// the other in. Nothing reads two accounts at once, so keys, tokens and
/// local data cannot mix.
///
/// A switch that is interrupted (crash, power loss) is finished by [recover]
/// at the next start, before anything reads the configuration.
class AccountStore {
  AccountStore._();

  /// Files next to the configuration that belong to the open account.
  static const _configFiles = [
    'config.json.bak',
    'config.json',
    'background_config.json',
    accountPrefsName,
  ];

  /// Files of the open account in the app support directory. Drafts and the
  /// relay cursor already carry the account in their name and stay there.
  static const _supportFiles = [
    'saved_notes.json',
    'note_flags.json',
    'search_history.json',
    'direct_recipients.json',
    'chat_status.json',
    'rung_call',
    'settled_calls',
  ];

  /// The preferences that belong to an account (read cursors, pinned chats)
  /// travel with it in this file; the look of the app stays with the device.
  static const accountPrefsName = 'account_prefs.json';

  static Directory? _supportOverride;

  /// Tests point the store at a temp directory (path_provider is unavailable).
  @visibleForTesting
  static void useSupportDirectoryForTesting(Directory? dir) =>
      _supportOverride = dir;

  static Future<Directory> _support() async =>
      _supportOverride ?? await getApplicationSupportDirectory();

  static Directory get _root =>
      Directory(ConfigStore.siblingFile('accounts').path);
  static File get _index => _in(_root, 'index.json');
  static File get _journal => _in(_root, 'switch.json');
  static Directory _slot(String id) =>
      Directory('${_root.path}${Platform.pathSeparator}$id');
  static File _in(Directory dir, String name) =>
      File('${dir.path}${Platform.pathSeparator}$name');

  static Object? _readJson(File file) {
    try {
      return jsonDecode(file.readAsStringSync());
    } catch (_) {
      return null;
    }
  }

  /// The accounts that wait while another one is open, oldest first.
  static List<AccountSummary> list() {
    final raw = _readJson(_index);
    if (raw is! List) return const [];
    return [
      for (final entry in raw)
        if (AccountSummary.fromJson(entry) case final account?) account,
    ];
  }

  static void _writeList(List<AccountSummary> accounts) =>
      ConfigStore.writePrivateFile(
          _index, jsonEncode([for (final a in accounts) a.toJson()]));

  /// Puts the open account aside, when [park] describes it, and opens the one
  /// named [open], when given. With neither a parked account nor one to open
  /// the device is left without an open account, ready for a new sign-in.
  ///
  /// [accountPrefs] are the preferences that leave with the parked account.
  static Future<void> swap({
    AccountSummary? park,
    Map<String, dynamic> accountPrefs = const {},
    String? open,
  }) async {
    if (open != null && !list().any((a) => a.id == open)) {
      throw StateError('unknown account');
    }
    ConfigStore.writePrivateFile(
      _journal,
      jsonEncode({
        'phase': 'park',
        if (park != null) 'park': park.toJson(),
        if (park != null) 'prefs': accountPrefs,
        if (open != null) 'open': open,
      }),
    );
    await _finish();
  }

  /// Finishes a switch that the last run of the app left halfway.
  static Future<void> recover() async {
    if (_journal.existsSync()) await _finish();
  }

  static Future<void> _finish() async {
    final journal = _readJson(_journal);
    if (journal is! Map) {
      // Written in one step, so an unreadable journal never started moving.
      _delete(_journal);
      return;
    }
    final support = await _support();
    final active = ConfigStore.configFile().parent;
    final open = journal['open'] is String ? journal['open'] as String : null;

    if (journal['phase'] == 'park') {
      final park = AccountSummary.fromJson(journal['park']);
      if (park != null) {
        // Listed first: files already moved are then never without an owner.
        _writeList([...list().where((a) => a.id != park.id), park]);
        final slot = _slot(park.id)..createSync(recursive: true);
        _restrict(slot);
        for (final name in _configFiles) {
          _move(_in(active, name), _in(slot, name));
        }
        for (final name in _supportFiles) {
          _move(_in(support, name), _in(slot, name));
        }
        final prefs = journal['prefs'];
        if (prefs is Map) {
          ConfigStore.writePrivateFile(
              _in(slot, accountPrefsName), jsonEncode(prefs));
        }
      }
      ConfigStore.writePrivateFile(_journal,
          jsonEncode({'phase': 'open', if (open != null) 'open': open}));
    }

    if (open != null) {
      final slot = _slot(open);
      if (slot.existsSync()) {
        // The configuration goes last: once it is in place the account is open.
        for (final name in _supportFiles) {
          _move(_in(slot, name), _in(support, name));
        }
        for (final name in _configFiles.reversed) {
          _move(_in(slot, name), _in(active, name));
        }
      }
      _writeList([...list().where((a) => a.id != open)]);
      _deleteDir(slot);
    } else if (!_in(active, accountPrefsName).existsSync()) {
      // A new account starts with clean read cursors, not the previous ones.
      ConfigStore.writePrivateFile(_in(active, accountPrefsName), '{}');
    }
    _delete(_journal);
  }

  /// The account preferences that arrived with the last switch, once. The
  /// caller applies them to the preferences of the device.
  static Map<String, dynamic>? takeAccountPrefs() {
    final file = ConfigStore.siblingFile(accountPrefsName);
    if (!file.existsSync()) return null;
    final raw = _readJson(file);
    return raw is Map ? raw.cast<String, dynamic>() : <String, dynamic>{};
  }

  /// Called once [takeAccountPrefs] has been stored with the preferences.
  static void dropAccountPrefs() =>
      _delete(ConfigStore.siblingFile(accountPrefsName));

  /// Removes the local data of the open account that lives outside the
  /// configuration, so that the next account does not find it.
  static Future<void> clearOpenAccountFiles() async {
    final support = await _support();
    for (final name in _supportFiles) {
      _delete(_in(support, name));
    }
    dropAccountPrefs();
  }

  /// Removes a waiting account from this device, with its sealed credentials.
  static Future<void> forget(String id) async {
    final slot = _slot(id);
    for (final name in ['config.json', 'config.json.bak']) {
      final raw = _readJson(_in(slot, name));
      final ref = raw is Map ? raw['_secretRef'] : null;
      if (ref is String) await ConfigStore.deleteVaultEntry(ref);
    }
    _writeList([...list().where((a) => a.id != id)]);
    _deleteDir(slot);
  }

  /// Refreshes the name and picture shown for a waiting account.
  static void update(AccountSummary account) {
    final accounts = list();
    final at = accounts.indexWhere((a) => a.id == account.id);
    if (at < 0) return;
    accounts[at] = account;
    _writeList(accounts);
  }

  /// Moves [from] to [to], replacing it. A missing source is not an error:
  /// either the account never had that file or an earlier attempt moved it.
  static void _move(File from, File to) {
    if (!from.existsSync()) return;
    to.parent.createSync(recursive: true);
    try {
      from.renameSync(to.path);
    } on FileSystemException {
      // The two directories can be on different volumes on a computer.
      from.copySync('${to.path}.tmp');
      File('${to.path}.tmp').renameSync(to.path);
      from.deleteSync();
    }
  }

  static void _delete(File file) {
    try {
      if (file.existsSync()) file.deleteSync();
    } catch (_) {
      // Left behind, it is ignored by the next reader.
    }
  }

  static void _deleteDir(Directory dir) {
    try {
      if (dir.existsSync()) dir.deleteSync(recursive: true);
    } catch (_) {}
  }

  static void _restrict(Directory dir) {
    if (Platform.isWindows) return;
    try {
      Process.runSync('chmod', ['700', dir.path]);
    } catch (_) {}
  }
}
