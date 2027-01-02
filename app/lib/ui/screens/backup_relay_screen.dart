/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/relay_directory.dart';
import '../../services/relay_capabilities.dart';
import '../../services/relay_directory_service.dart';
import '../../services/relay_resilience.dart';
import '../../state/app_state.dart';
import '../utils/time_ago.dart';
import '../theme/ui_tokens.dart';
import '../widgets/settings_group.dart';

/// Asks whether a relay would create an account; tests replace it.
typedef RegistrationProbe = Future<RegistrationRefusal?> Function(
    String relayBase, String username);

/// Loads the resilience status of the running core; tests replace it.
typedef ResilienceLoader = Future<ResilienceStatus> Function(CoreConfig config);

Future<ResilienceStatus> loadResilience(CoreConfig config) =>
    ResilienceStatus.load(CoreApi(config: config));

/// "@name@host" as other people write it.
String accountHandle(String username, String urlOrHost) {
  final host = Uri.tryParse(urlOrHost)?.host ?? '';
  return '@$username@${host.isEmpty ? urlOrHost : host}';
}

/// Confirms and moves the account to its backup relay. Returns true when the
/// account moved. Shared by this screen and by the outage card.
Future<bool> confirmMoveToBackupRelay(
    BuildContext context, AppState appState) async {
  final cfg = appState.config!;
  final moved = cfg.movedToBackupRelay();
  if (moved == null) return false;
  final l10n = context.l10n;
  final host = Uri.tryParse(moved.publicBaseUrl)?.host ?? moved.publicBaseUrl;
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (ctx) => AlertDialog(
      title: Text(l10n.backupRelaySwitchTitle(host)),
      content: Text(cfg.hasOwnDomain
          ? l10n.backupRelaySwitchBodyOwnDomain(
              accountHandle(cfg.username, cfg.domain))
          : l10n.backupRelaySwitchBody(accountHandle(cfg.username, host))),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(ctx).pop(false),
          child: Text(l10n.cancel),
        ),
        FilledButton(
          key: const Key('confirmMoveToBackup'),
          onPressed: () => Navigator.of(ctx).pop(true),
          child: Text(l10n.migrateConfirmAction),
        ),
      ],
    ),
  );
  if (confirmed != true || !context.mounted) return false;
  final messenger = ScaffoldMessenger.of(context);
  try {
    await appState.replaceConfig(moved);
  } catch (e) {
    messenger.showSnackBar(
        SnackBar(content: Text(l10n.migrateFailed(e.toString()))));
    return false;
  }
  messenger.showSnackBar(SnackBar(content: Text(l10n.migrateDone(host))));
  return true;
}

/// Chooses the relay that takes over when the current one disappears, shows
/// whether the name is reserved there, and moves to it on request.
class BackupRelayScreen extends StatefulWidget {
  const BackupRelayScreen({
    super.key,
    required this.appState,
    this.probe = RelayCapabilities.registrationRefusal,
    this.loader = loadResilience,
  });

  final AppState appState;
  final RegistrationProbe probe;
  final ResilienceLoader loader;

  @override
  State<BackupRelayScreen> createState() => _BackupRelayScreenState();
}

class _BackupRelayScreenState extends State<BackupRelayScreen> {
  final _url = TextEditingController();
  final _token = TextEditingController(text: CoreConfig.randomToken());
  List<RelayDirectoryEntry> _relays = const [];
  RelayDirectoryEntry? _selected;
  String? _error;
  bool _busy = false;
  BackupRelayStatus? _status;
  Timer? _poll;

  CoreConfig get _cfg => widget.appState.config!;

  String _host(String url) => Uri.tryParse(url.trim())?.host ?? '';

  @override
  void initState() {
    super.initState();
    _loadDirectory();
    _refreshStatus();
  }

  @override
  void dispose() {
    _poll?.cancel();
    _url.dispose();
    _token.dispose();
    super.dispose();
  }

  Future<void> _loadDirectory() async {
    final snapshot = await RelayDirectoryService.cachedOrBundled();
    if (snapshot == null || !mounted) return;
    final current = _host(_cfg.publicBaseUrl);
    setState(() => _relays = snapshot.entries
        .where((e) => _host(e.url) != current)
        .toList(growable: false));
  }

  /// The core reserves the name a few seconds after it starts: ask until it
  /// has an answer, then stop.
  Future<void> _refreshStatus({int attempts = 8}) async {
    _poll?.cancel();
    if (!_cfg.hasBackupRelay) {
      if (mounted) setState(() => _status = null);
      return;
    }
    try {
      final status = await widget.loader(_cfg);
      if (!mounted) return;
      setState(() => _status = status.backup);
    } catch (_) {
      // The core may still be starting.
    }
    if (!mounted) return;
    if ((_status == null || _status!.state == 'unknown') && attempts > 0) {
      _poll = Timer(const Duration(seconds: 3),
          () => _refreshStatus(attempts: attempts - 1));
    }
  }

  Future<void> _save() async {
    final l10n = context.l10n;
    final raw = _url.text.trim();
    final base = Uri.tryParse(raw.contains('://') ? raw : 'https://$raw');
    if (raw.isEmpty ||
        base == null ||
        base.host.isEmpty ||
        (base.scheme != 'https' && base.scheme != 'http')) {
      setState(() => _error = l10n.migrateErrInvalidRelay);
      return;
    }
    if (base.host == _host(_cfg.publicBaseUrl)) {
      setState(() => _error = l10n.migrateErrSameRelay);
      return;
    }
    final token = _token.text.trim();
    if (token.length < 16) {
      setState(() => _error = l10n.onboardingRelayTokenTooShort);
      return;
    }
    final publicUrl = base
        .replace(path: '', query: '', fragment: '')
        .toString()
        .replaceAll(RegExp(r'[/?#]+$'), '');
    final ws = _selected != null && _host(_selected!.url) == base.host
        ? _selected!.ws
        : base
            .replace(
                scheme: base.scheme == 'http' ? 'ws' : 'wss',
                path: '',
                query: '',
                fragment: '')
            .toString()
            .replaceAll(RegExp(r'[/?#]+$'), '');
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      // A name already in use there would only show up on the day it is needed.
      final sameAsBefore = _host(_cfg.backupRelayUrl ?? '') == base.host &&
          _cfg.backupRelayToken == token;
      final refusal = sameAsBefore
          ? null
          : await widget.probe(publicUrl, _cfg.username.trim().toLowerCase());
      if (!mounted) return;
      if (refusal == RegistrationRefusal.usernameTaken) {
        setState(() => _error = l10n.backupRelayStateTaken);
        return;
      }
      await widget.appState.replaceConfig(_cfg.copyWith(
        backupRelayUrl: publicUrl,
        backupRelayWs: ws,
        backupRelayToken: token,
      ));
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l10n.backupRelaySaved)));
      setState(() {
        _status = null;
        _url.clear();
        _selected = null;
        _token.text = CoreConfig.randomToken();
      });
      unawaited(_refreshStatus());
    } catch (e) {
      if (mounted) setState(() => _error = l10n.migrateFailed(e.toString()));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _remove() async {
    final l10n = context.l10n;
    setState(() => _busy = true);
    try {
      await widget.appState.replaceConfig(_cfg.copyWith(
        backupRelayUrl: null,
        backupRelayWs: null,
        backupRelayToken: null,
      ));
      if (!mounted) return;
      _poll?.cancel();
      setState(() => _status = null);
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l10n.backupRelayRemoved)));
    } catch (e) {
      if (mounted) setState(() => _error = l10n.migrateFailed(e.toString()));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _moveNow() async {
    final moved = await confirmMoveToBackupRelay(context, widget.appState);
    if (moved && mounted) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final has = _cfg.hasBackupRelay;
    return Scaffold(
      appBar: AppBar(title: Text(l10n.backupRelayTitle)),
      body: AbsorbPointer(
        absorbing: _busy,
        child: SettingsPage(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 0, 4, 18),
              child: Text(l10n.backupRelayExplain,
                  style: TextStyle(
                      fontSize: UiTokens.textLabel,
                      height: 1.4,
                      color: scheme.onSurfaceVariant)),
            ),
            if (has)
              SettingsGroup(
                title: l10n.backupRelayCurrent,
                children: [
                  SettingsRow(
                    key: const Key('backupRelayCurrent'),
                    icon: Icons.shield_outlined,
                    title: _host(_cfg.backupRelayUrl!),
                    subtitle: _stateText(context),
                    trailing: _stateIcon(context),
                  ),
                  SettingsRow(
                    key: const Key('backupRelayMoveNow'),
                    icon: Icons.swap_horiz_rounded,
                    title: l10n.backupRelaySwitchNow,
                    onTap: _moveNow,
                  ),
                  SettingsRow(
                    key: const Key('backupRelayRemove'),
                    icon: Icons.delete_outline_rounded,
                    title: l10n.backupRelayRemove,
                    danger: true,
                    onTap: _remove,
                  ),
                ],
              ),
            SettingsGroup(
              title: has ? l10n.backupRelayChange : l10n.backupRelayChoose,
              children: [
                SettingsBody(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (_relays.isNotEmpty) ...[
                        DropdownButtonFormField<RelayDirectoryEntry>(
                          borderRadius:
                              BorderRadius.circular(UiTokens.radiusCardSm),
                          dropdownColor: Theme.of(context)
                              .colorScheme
                              .surfaceContainerHigh,
                          icon: const Icon(Icons.expand_more_rounded),
                          key: const Key('backupRelayPicker'),
                          isExpanded: true,
                          initialValue: _selected,
                          items: _relays
                              .map((r) => DropdownMenuItem(
                                    value: r,
                                    child: Text(
                                        r.name.isEmpty ? _host(r.url) : r.name,
                                        overflow: TextOverflow.ellipsis),
                                  ))
                              .toList(),
                          onChanged: (value) => setState(() {
                            _selected = value;
                            _error = null;
                            if (value != null) _url.text = value.url;
                          }),
                          decoration: InputDecoration(
                              hintText: l10n.onboardingRelayPick),
                        ),
                        const SizedBox(height: 4),
                      ],
                      Theme(
                        data: Theme.of(context)
                            .copyWith(dividerColor: Colors.transparent),
                        child: ExpansionTile(
                          key: const Key('backupRelayOther'),
                          tilePadding: EdgeInsets.zero,
                          childrenPadding: const EdgeInsets.only(bottom: 8),
                          initiallyExpanded: _relays.isEmpty,
                          title: Text(l10n.backupRelayOther,
                              style: const TextStyle(
                                  fontSize: UiTokens.textLabel)),
                          children: [
                            TextField(
                              key: const Key('backupRelayUrl'),
                              controller: _url,
                              keyboardType: TextInputType.url,
                              autocorrect: false,
                              enableSuggestions: false,
                              onChanged: (_) {
                                if (_error != null) {
                                  setState(() => _error = null);
                                }
                              },
                              decoration: InputDecoration(
                                  labelText: l10n.editAccountRelayPublicUrl,
                                  hintText: 'https://relay.example'),
                            ),
                            const SizedBox(height: 12),
                            TextField(
                              key: const Key('backupRelayToken'),
                              controller: _token,
                              obscureText: true,
                              autocorrect: false,
                              enableSuggestions: false,
                              decoration: InputDecoration(
                                  labelText: l10n.onboardingRelayToken,
                                  helperText: l10n.backupRelayTokenHint,
                                  helperMaxLines: 4),
                            ),
                          ],
                        ),
                      ),
                      if (_error != null) ...[
                        const SizedBox(height: 8),
                        Text(_error!,
                            key: const Key('backupRelayError'),
                            style: TextStyle(
                                color: scheme.error,
                                fontSize: UiTokens.textMeta)),
                      ],
                      const SizedBox(height: 12),
                      FilledButton.icon(
                        key: const Key('backupRelaySave'),
                        onPressed: _busy ? null : _save,
                        icon: _busy
                            ? const SizedBox(
                                width: 16,
                                height: 16,
                                child:
                                    CircularProgressIndicator(strokeWidth: 2))
                            : const Icon(Icons.verified_outlined),
                        label: Text(l10n.backupRelaySave),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  String _stateText(BuildContext context) {
    final l10n = context.l10n;
    final status = _status;
    final text = switch (status?.state) {
      'reserved' => l10n.backupRelayStateReserved,
      'taken' => l10n.backupRelayStateTaken,
      'closed' => l10n.backupRelayStateClosed,
      'unreachable' => l10n.backupRelayStateUnreachable,
      _ => l10n.backupRelayStateUnknown,
    };
    final at = status?.checkedAt;
    if (at == null || status?.state != 'reserved') return text;
    return '$text · ${l10n.backupRelayLastCheck(formatTimeAgo(context, at))}';
  }

  Widget _stateIcon(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return switch (_status?.state) {
      'reserved' => const Icon(Icons.check_circle_rounded,
          color: Color(UiTokens.online), size: 22),
      'taken' ||
      'closed' =>
        Icon(Icons.error_outline_rounded, color: scheme.error, size: 22),
      'unreachable' =>
        Icon(Icons.cloud_off_rounded, color: scheme.tertiary, size: 22),
      _ => const SizedBox(
          width: 18,
          height: 18,
          child: CircularProgressIndicator(strokeWidth: 2)),
    };
  }
}
