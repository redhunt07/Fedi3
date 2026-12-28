/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/core_config.dart';
import '../state/app_state.dart';

/// Reads the list of followed accounts that Mastodon exports
/// (`following_accounts.csv`), and the same list from servers that export one
/// address per line (Misskey, Pleroma, Akkoma, GoToSocial).
class FollowList {
  FollowList._();

  /// A larger file is not a list of follows.
  static const maxBytes = 2 * 1024 * 1024;

  /// Accounts read from one file. Mastodon itself stops well below this.
  static const maxAccounts = 10000;

  // A real host name only: an address or `localhost` in a file must not make
  // the app contact a machine of the local network.
  static final _account = RegExp(
      r'^([a-z0-9_]([a-z0-9_.-]{0,62}[a-z0-9_])?)@((?:[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{1,62})$');
  static final _profileUrl = RegExp(
      r'^https://((?:[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{1,62})/(?:@|users/)([a-z0-9_.-]+)/?$');

  /// The accounts of [text] as `user@host`, lower case, each once and in the
  /// order of the file. Lines that are not an account are skipped.
  static List<String> parse(String text) {
    final seen = <String>{};
    for (final line in text.split(RegExp(r'[\r\n]+'))) {
      if (seen.length >= maxAccounts) break;
      // Only the first column is the address; the others are options.
      final cell = line.split(RegExp(r'[,;\t]')).first;
      final account = normalize(cell);
      if (account != null) seen.add(account);
    }
    return seen.toList();
  }

  /// `user@host` for an address typed as `@user@host`, `user@host` or the
  /// link of a profile; null for anything else.
  static String? normalize(String raw) {
    var value = raw.trim().toLowerCase();
    if (value.length >= 2 && value.startsWith('"') && value.endsWith('"')) {
      value = value.substring(1, value.length - 1).trim();
    }
    final url = _profileUrl.firstMatch(value);
    if (url != null) value = '${url.group(3)}@${url.group(1)}';
    if (value.startsWith('@')) value = value.substring(1);
    if (value.startsWith('acct:')) value = value.substring(5);
    return _account.hasMatch(value) ? value : null;
  }
}

/// How one account of the list ended.
enum FollowImportOutcome { followed, already, failed }

/// What the import needs from the core. Tests replace it.
abstract class FollowImportApi {
  Future<String> resolve(String account);
  Future<String> status(String actorUrl);
  Future<void> follow(String actorUrl);
}

class _CoreFollowImportApi implements FollowImportApi {
  _CoreFollowImportApi(CoreConfig config) : _api = CoreApi(config: config);
  final CoreApi _api;

  @override
  Future<String> resolve(String account) => _api.resolveActorInput('@$account');
  @override
  Future<String> status(String actorUrl) => _api.fetchFollowingStatus(actorUrl);
  @override
  Future<void> follow(String actorUrl) => _api.follow(actorUrl);
}

/// Follows a list of accounts a few at a time, and goes on while the person
/// uses the rest of the app. It belongs to the account that started it: when
/// another account is opened, or the core stops, it pauses where it is.
class FollowImport extends ChangeNotifier {
  FollowImport({
    FollowImportApi Function(CoreConfig config)? api,
    this.pause = const Duration(milliseconds: 400),
    this.workers = 2,
  }) : _apiFor = api ?? _CoreFollowImportApi.new;

  /// The import of the app. One at a time is enough.
  static final FollowImport instance = FollowImport();

  final FollowImportApi Function(CoreConfig config) _apiFor;

  /// Between two accounts of the same worker: other servers and the relay
  /// receive the requests at a pace they accept.
  final Duration pause;
  final int workers;

  AppState? _app;
  String _owner = '';
  final List<String> _pending = [];
  final List<String> _failed = [];
  int _total = 0;
  int _followed = 0;
  int _already = 0;
  bool _running = false;
  int _run = 0;

  bool get running => _running;
  int get total => _total;
  int get followed => _followed;
  int get already => _already;
  List<String> get failed => List.unmodifiable(_failed);
  int get remaining => _pending.length;
  int get done => _total - _pending.length - _inFlight;
  int _inFlight = 0;

  /// There is a list, finished or not, to show.
  bool get hasList => _total > 0;
  bool get finished => hasList && !_running && _pending.isEmpty;

  /// Whether the list on screen belongs to the account that is open now.
  bool belongsTo(CoreConfig? config) =>
      config != null && _owner == _ownerOf(config);

  static String _ownerOf(CoreConfig config) =>
      '${config.username}@${config.domain}'.toLowerCase();

  /// Starts following [accounts] for the open account of [app].
  void start(AppState app, List<String> accounts) {
    final config = app.config;
    if (config == null || _running) return;
    final self = _ownerOf(config);
    _app = app;
    _owner = self;
    _pending
      ..clear()
      ..addAll(accounts.where((account) => account != self));
    _failed.clear();
    _total = _pending.length;
    _followed = 0;
    _already = 0;
    _launch(config);
  }

  /// Tries again the accounts that failed, after what was left.
  void retryFailed() {
    final config = _app?.config;
    if (_running || !belongsTo(config)) return;
    _pending.addAll(_failed);
    _failed.clear();
    _launch(config!);
  }

  /// Goes on with what was left when the import paused.
  void resume() {
    final config = _app?.config;
    if (_running || _pending.isEmpty || !belongsTo(config)) return;
    _launch(config!);
  }

  /// Stops after the accounts that are being followed right now.
  void stop() {
    if (!_running) return;
    _run++;
    _running = false;
    notifyListeners();
  }

  /// Forgets the list, for example when the person closes the result.
  void clear() {
    _run++;
    _running = false;
    _pending.clear();
    _failed.clear();
    _total = 0;
    _followed = 0;
    _already = 0;
    _owner = '';
    notifyListeners();
  }

  void _launch(CoreConfig config) {
    if (_pending.isEmpty) {
      notifyListeners();
      return;
    }
    final run = ++_run;
    _running = true;
    notifyListeners();
    final api = _apiFor(config);
    unawaited(Future.wait([
      for (var i = 0; i < workers; i++) _work(run, api),
    ]).whenComplete(() {
      if (run != _run) return;
      _running = false;
      notifyListeners();
    }));
  }

  bool _mayContinue(int run) {
    final app = _app;
    return run == _run && app != null && app.isRunning && belongsTo(app.config);
  }

  Future<void> _work(int run, FollowImportApi api) async {
    while (_mayContinue(run) && _pending.isNotEmpty) {
      final account = _pending.removeAt(0);
      _inFlight++;
      FollowImportOutcome outcome;
      try {
        outcome = await _followOne(run, api, account);
      } catch (_) {
        outcome = FollowImportOutcome.failed;
      }
      _inFlight--;
      if (outcome == FollowImportOutcome.failed && !_mayContinue(run)) {
        // Stopped, core gone (app in the background) or another account
        // opened while it was asked: not a failure of that account. It waits
        // for the next resume.
        if (_owner.isNotEmpty) _pending.insert(0, account);
        break;
      }
      switch (outcome) {
        case FollowImportOutcome.followed:
          _followed++;
        case FollowImportOutcome.already:
          _already++;
        case FollowImportOutcome.failed:
          _failed.add(account);
      }
      notifyListeners();
      if (pause > Duration.zero) await Future<void>.delayed(pause);
    }
  }

  Future<FollowImportOutcome> _followOne(
      int run, FollowImportApi api, String account) async {
    final actor = await api.resolve(account);
    // The answer of another server can take long: ask again whose import
    // this is before anything is sent in the name of the account.
    if (!_mayContinue(run)) throw StateError('interrupted');
    if (await api.status(actor) != 'none') return FollowImportOutcome.already;
    if (!_mayContinue(run)) throw StateError('interrupted');
    await api.follow(actor);
    return FollowImportOutcome.followed;
  }
}
