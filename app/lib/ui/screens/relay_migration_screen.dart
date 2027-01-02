/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/relay_directory.dart';
import '../../services/relay_capabilities.dart';
import '../../services/relay_directory_service.dart';
import '../../state/app_state.dart';
import '../widgets/relay_latency_badge.dart';
import '../widgets/settings_group.dart';
import '../theme/ui_tokens.dart';

/// Guided "move my account to another relay" flow.
///
/// The Rust core already performs the migration (ActivityPub `Move` +
/// `alsoKnownAs`, a signed MoveNotice to both relays and a `movedTo` mapping on
/// the old relay) whenever it starts with `previous_public_base_url` /
/// `previous_relay_token` set and a changed `public_base_url`. This screen is
/// the simple, clear path that drives it: pick a destination, verify it, and
/// apply the configuration so the core runs the move once on restart.
class RelayMigrationScreen extends StatefulWidget {
  const RelayMigrationScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<RelayMigrationScreen> createState() => _RelayMigrationScreenState();
}

class _RelayMigrationScreenState extends State<RelayMigrationScreen> {
  final TextEditingController _address = TextEditingController();
  final TextEditingController _token = TextEditingController();

  /// An open relay accepts a token chosen by the client; only an invite-only
  /// relay asks the user for the one its operator issued.
  final String _generatedToken = CoreConfig.randomToken();

  List<RelayDirectoryEntry> _entries = const [];
  final Map<String, RelayLatency> _latency = {};
  String? _selectedUrl;
  bool _custom = false;

  bool _verifying = false;
  int _verifySeq = 0;
  _VerifyResult? _verifyResult;
  String? _verifyDetail;

  bool _migrating = false;
  String? _error;
  int? _followers;

  @override
  void initState() {
    super.initState();
    _token.addListener(() => setState(() {}));
    _loadRelays();
    _loadStatus();
  }

  @override
  void dispose() {
    _address.dispose();
    _token.dispose();
    super.dispose();
  }

  CoreConfig get _cfg => widget.appState.config!;

  String get _currentBase =>
      _cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');

  String _host(String url) {
    final host = Uri.tryParse(url)?.host ?? '';
    return host.isEmpty ? url : host;
  }

  Future<void> _loadStatus() async {
    try {
      final status = await CoreApi(config: _cfg).fetchMigrationStatus();
      if (!mounted) return;
      setState(() => _followers = (status['followers_count'] as num?)?.toInt());
    } catch (_) {
      // Best-effort: the count is informational only.
    }
  }

  /// The known relays appear at once from the copy on the device; the list is
  /// then refreshed and every relay is measured from here.
  Future<void> _loadRelays() async {
    void show(RelayDirectorySnapshot? snapshot) {
      if (snapshot == null || !mounted) return;
      final entries = snapshot.entries
          // This screen moves away from the relay the account lives on.
          .where((e) => e.host != _host(_currentBase))
          .toList(growable: false);
      setState(() => _entries = entries);
    }

    show(await RelayDirectoryService.cachedOrBundled());
    show(await RelayDirectoryService.refreshOrFallback());
    if (!mounted || _entries.isEmpty) return;
    final probes = await RelayDirectoryService.probeAll(_entries);
    if (!mounted) return;
    setState(() {
      _entries = [for (final probe in probes) probe.entry];
      for (final probe in probes) {
        _latency[probe.entry.url] = probe;
      }
    });
  }

  /// The chosen destination; null when nothing usable is chosen yet.
  _Destination? _destination() {
    if (!_custom) {
      final entry = _entries.where((e) => e.url == _selectedUrl).firstOrNull;
      return entry == null
          ? null
          : _Destination(
              publicUrl: entry.url, wsUrl: entry.ws, host: entry.host);
    }
    var raw = _address.text.trim();
    if (raw.isEmpty) return null;
    if (!raw.contains('://')) raw = 'https://$raw';
    final base = Uri.tryParse(raw);
    if (base == null ||
        base.host.isEmpty ||
        (base.scheme != 'http' && base.scheme != 'https')) {
      return null;
    }
    String clean(Uri uri) => uri
        .replace(path: '', query: '', fragment: '')
        .toString()
        .replaceAll(RegExp(r'[/?#]+$'), '');
    return _Destination(
      publicUrl: clean(base),
      wsUrl: clean(base.replace(scheme: base.scheme == 'https' ? 'wss' : 'ws')),
      host: base.host,
    );
  }

  String get _effectiveToken {
    final typed = _token.text.trim();
    return typed.isEmpty ? _generatedToken : typed;
  }

  bool get _canMove {
    if (_migrating || _verifying) return false;
    return switch (_verifyResult) {
      _VerifyResult.ready => true,
      _VerifyResult.closed => _token.text.trim().length >= 16,
      _ => false,
    };
  }

  void _select(String? url, {required bool custom}) {
    setState(() {
      _custom = custom;
      _selectedUrl = url;
      _verifyResult = null;
      _verifyDetail = null;
      _error = null;
      _verifySeq++;
      _verifying = false;
    });
    if (!custom) _verify();
  }

  /// Checks the destination as soon as it is chosen: reachable, open to new
  /// accounts, name free.
  Future<void> _verify() async {
    final dest = _destination();
    if (dest == null) {
      setState(() => _error = context.l10n.migrateErrInvalidRelay);
      return;
    }
    if (dest.host == _host(_currentBase)) {
      setState(() => _error = context.l10n.migrateErrSameRelay);
      return;
    }
    final seq = ++_verifySeq;
    setState(() {
      _verifying = true;
      _error = null;
      _verifyResult = null;
      _verifyDetail = null;
    });
    _VerifyResult result;
    String? detail;
    try {
      final known = _custom ? null : _latency[dest.publicUrl];
      final probe = known ??
          await RelayDirectoryService.probeOne(RelayDirectoryEntry(
            url: dest.publicUrl,
            ws: dest.wsUrl,
            name: dest.host,
            operator: '',
            contact: '',
            region: null,
            added: '',
          ));
      if (!mounted || seq != _verifySeq) return;
      if (!probe.reachable) {
        result = _VerifyResult.unreachable;
        detail = relayLatencyLabel(context, probe);
      } else {
        final refusal = await RelayCapabilities.registrationRefusal(
            dest.publicUrl, _cfg.username.trim().toLowerCase());
        result = switch (refusal) {
          null => _VerifyResult.ready,
          RegistrationRefusal.closed => _VerifyResult.closed,
          RegistrationRefusal.usernameTaken => _VerifyResult.usernameTaken,
        };
      }
    } catch (e) {
      result = _VerifyResult.unreachable;
      detail = e.toString();
    }
    if (!mounted || seq != _verifySeq) return;
    setState(() {
      _verifying = false;
      _verifyResult = result;
      _verifyDetail = detail;
    });
  }

  Future<void> _migrate() async {
    final dest = _destination();
    if (dest == null) {
      setState(() => _error = context.l10n.migrateErrInvalidRelay);
      return;
    }
    final confirmed = await _confirm(dest);
    if (confirmed != true || !mounted) return;

    setState(() {
      _migrating = true;
      _error = null;
    });

    // Nothing is changed until the new relay has taken the account.
    final claim = await RelayCapabilities.claimAccount(
        dest.publicUrl, _cfg.username.trim().toLowerCase(), _effectiveToken);
    if (!mounted) return;
    if (claim != AccountClaim.accepted) {
      setState(() {
        _migrating = false;
        _error = claim == AccountClaim.refused
            ? context.l10n.migrateRefused
            : context.l10n.migrateUnreachable;
      });
      return;
    }

    // The current relay becomes the "previous" one, so the core announces the
    // move instead of switching silently.
    final cfg = _cfg.movedToRelay(
      publicUrl: dest.publicUrl,
      wsUrl: dest.wsUrl,
      token: _effectiveToken,
    );

    try {
      await widget.appState.replaceConfig(cfg);
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _migrating = false;
        _error = context.l10n.migrateFailed(e.toString());
      });
      return;
    }
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.migrateDone(dest.host))),
    );
    Navigator.of(context).pop();
  }

  Future<bool?> _confirm(_Destination dest) {
    return showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text(ctx.l10n.migrateConfirmTitle),
        content:
            Text(ctx.l10n.migrateConfirmBody(_host(_currentBase), dest.host)),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: Text(ctx.l10n.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            child: Text(ctx.l10n.migrateConfirmAction),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final dest = _destination();
    final anchored = (_cfg.anchorActorUrl ?? '').trim().isNotEmpty;
    final handleLine = anchored
        ? l10n.migrateStepHandleKept('@${_cfg.username}@${_cfg.domain}')
        : dest == null
            ? l10n.migrateStepHandleUnknown
            : l10n.migrateStepHandle('@${_cfg.username}@${dest.host}');
    return Scaffold(
      appBar: AppBar(title: Text(l10n.migrateTitle)),
      bottomNavigationBar: SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
          child: Center(
            heightFactor: 1,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 560),
              child: SizedBox(
                width: double.infinity,
                height: 50,
                child: FilledButton.icon(
                  onPressed: _canMove ? _migrate : null,
                  icon: _migrating
                      ? const SizedBox(
                          width: 16,
                          height: 16,
                          child: CircularProgressIndicator(strokeWidth: 2))
                      : const Icon(Icons.swap_horiz_rounded),
                  label: Text(
                      _migrating ? l10n.migrateInProgress : l10n.migrateAction),
                ),
              ),
            ),
          ),
        ),
      ),
      body: AbsorbPointer(
        absorbing: _migrating,
        child: SettingsPage(
          children: [
            SettingsGroup(
              title: l10n.migrateAccountGroup,
              children: [
                SettingsRow(
                  icon: Icons.person_outline_rounded,
                  title: '@${_cfg.username}@${_cfg.domain}',
                  subtitle: l10n.migrateOnRelay(_host(_currentBase)),
                ),
              ],
            ),
            SettingsGroup(
              title: l10n.migrateChoose,
              children: [
                for (final entry in _entries) _relayTile(context, entry),
                _choiceTile(
                  context,
                  selected: _custom,
                  title: l10n.migrateOther,
                  onTap: () => _select(null, custom: true),
                ),
                if (_custom)
                  SettingsBody(
                    child: Row(
                      children: [
                        Expanded(
                          child: TextField(
                            controller: _address,
                            autocorrect: false,
                            enableSuggestions: false,
                            keyboardType: TextInputType.url,
                            textInputAction: TextInputAction.done,
                            onSubmitted: (_) => _verify(),
                            decoration: InputDecoration(
                                labelText: l10n.migrateOtherField),
                          ),
                        ),
                        const SizedBox(width: 12),
                        OutlinedButton(
                          onPressed: _verifying ? null : _verify,
                          child: Text(l10n.migrateVerify),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
            if (_verifying)
              _banner(
                  context, scheme.onSurfaceVariant, null, l10n.migrateChecking),
            if (_verifyResult != null) _verifyBanner(context, _verifyResult!),
            if (_verifyResult == _VerifyResult.closed)
              Padding(
                padding: const EdgeInsets.fromLTRB(4, 0, 4, 16),
                child: TextField(
                  controller: _token,
                  autocorrect: false,
                  enableSuggestions: false,
                  decoration:
                      InputDecoration(labelText: l10n.migrateTokenField),
                ),
              ),
            if (_error != null)
              _banner(
                  context, scheme.error, Icons.error_outline_rounded, _error!),
            SettingsGroup(
              title: l10n.migrateWhatHappens,
              children: [
                SettingsRow(
                  icon: Icons.group_outlined,
                  title: (_followers ?? 0) > 0
                      ? l10n.migrateStepFollowersCount(_followers!)
                      : l10n.migrateStepFollowers,
                ),
                SettingsRow(
                  icon: Icons.alternate_email_rounded,
                  title: handleLine,
                ),
                SettingsRow(
                  icon: Icons.inventory_2_outlined,
                  title: l10n.migrateStepData,
                ),
                SettingsRow(
                  icon: Icons.undo_rounded,
                  title: l10n.migrateStepSafe,
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _relayTile(BuildContext context, RelayDirectoryEntry entry) {
    final probe = _latency[entry.url];
    return _choiceTile(
      context,
      selected: !_custom && _selectedUrl == entry.url,
      title: entry.host,
      subtitle: entry.name == entry.host ? null : entry.name,
      trailing: probe == null
          ? const SizedBox(
              width: 14,
              height: 14,
              child: CircularProgressIndicator(strokeWidth: 2))
          : RelayLatencyBadge(latency: probe),
      onTap: () => _select(entry.url, custom: false),
    );
  }

  Widget _choiceTile(
    BuildContext context, {
    required bool selected,
    required String title,
    required VoidCallback onTap,
    String? subtitle,
    Widget? trailing,
  }) {
    final scheme = Theme.of(context).colorScheme;
    return ListTile(
      minTileHeight: 56,
      contentPadding: const EdgeInsets.symmetric(horizontal: 16),
      horizontalTitleGap: 14,
      leading: Icon(
        selected
            ? Icons.radio_button_checked_rounded
            : Icons.radio_button_unchecked_rounded,
        color: selected ? scheme.primary : scheme.onSurfaceVariant,
      ),
      title: Text(title,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(
              fontSize: UiTokens.textTitle, fontWeight: FontWeight.w500)),
      subtitle: subtitle == null
          ? null
          : Text(subtitle,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                  fontSize: UiTokens.textMeta, color: scheme.onSurfaceVariant)),
      trailing: trailing,
      selected: selected,
      onTap: onTap,
    );
  }

  Widget _verifyBanner(BuildContext context, _VerifyResult result) {
    final scheme = Theme.of(context).colorScheme;
    final l10n = context.l10n;
    return switch (result) {
      _VerifyResult.ready => _banner(context, const Color(UiTokens.online),
          Icons.check_circle_outline_rounded, l10n.migrateVerifyReady),
      _VerifyResult.closed => _banner(context, const Color(UiTokens.warning),
          Icons.lock_outline_rounded, l10n.migrateVerifyClosed),
      _VerifyResult.usernameTaken => _banner(context, scheme.error,
          Icons.error_outline_rounded, l10n.migrateVerifyTaken),
      _VerifyResult.unreachable => _banner(
          context,
          scheme.error,
          Icons.cloud_off_rounded,
          l10n.migrateVerifyUnreachable(_verifyDetail ?? '')),
    };
  }

  /// A coloured note under the choice; without an icon it shows a spinner.
  Widget _banner(
      BuildContext context, Color color, IconData? icon, String text) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(4, 0, 4, 16),
      child: Container(
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(
          color: color.withAlpha(24),
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        ),
        child: Row(
          children: [
            if (icon == null)
              SizedBox(
                  width: 18,
                  height: 18,
                  child:
                      CircularProgressIndicator(strokeWidth: 2, color: color))
            else
              Icon(icon, size: 20, color: color),
            const SizedBox(width: 10),
            Expanded(
                child: Text(text,
                    style: const TextStyle(
                        fontSize: UiTokens.textLabel, height: 1.35))),
          ],
        ),
      ),
    );
  }
}

enum _VerifyResult { ready, closed, usernameTaken, unreachable }

class _Destination {
  const _Destination(
      {required this.publicUrl, required this.wsUrl, required this.host});

  final String publicUrl;
  final String wsUrl;
  final String host;
}
