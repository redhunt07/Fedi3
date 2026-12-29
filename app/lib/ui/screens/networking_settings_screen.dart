/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/relay_directory.dart';
import '../../services/relay_directory_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/network_error_card.dart';
import '../widgets/settings_group.dart';
import '../widgets/relay_latency_badge.dart';
import 'relay_admin_screen.dart';
import 'edit_config_screen.dart';

class NetworkingSettingsScreen extends StatefulWidget {
  const NetworkingSettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<NetworkingSettingsScreen> createState() =>
      _NetworkingSettingsScreenState();
}

class _NetworkingSettingsScreenState extends State<NetworkingSettingsScreen> {
  Map<String, dynamic>? _accountSync;
  bool _loadingRelays = false;
  Object? _relayError;
  List<Map<String, dynamic>> _relays = const [];

  bool _loadingDirectory = false;
  String? _directoryError;
  List<RelayLatency> _directoryLatencies = const [];
  DateTime? _directoryMeasuredAt;

  late final TextEditingController _bootstrap;
  late bool _publicDiscovery;
  late bool _peerExchange;
  late bool _deviceSync;
  bool _savingDiscovery = false;
  String? _discoveryStatus;

  @override
  void initState() {
    super.initState();
    final cfg = widget.appState.config;
    _bootstrap =
        TextEditingController(text: cfg?.p2pBootstrap.join('\n') ?? '');
    _publicDiscovery = cfg?.p2pPublicDiscovery ?? true;
    _peerExchange = cfg?.p2pPeerExchange ?? true;
    _deviceSync = cfg?.deviceSyncEnable ?? true;
    _loadRelays();
    CoreApi(config: widget.appState.config!)
        .fetchAccountProfile()
        .then((value) {
      if (mounted) {
        setState(() => _accountSync = value);
      }
    }).catchError((Object _) {});
    _loadDirectory();
  }

  @override
  void dispose() {
    _bootstrap.dispose();
    super.dispose();
  }

  Future<void> _saveDiscovery() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    setState(() {
      _savingDiscovery = true;
      _discoveryStatus = null;
    });
    try {
      await widget.appState.replaceConfig(cfg.copyWith(
        p2pBootstrap: _bootstrap.text
            .split('\n')
            .map((s) => s.trim())
            .where((s) => s.isNotEmpty)
            .toSet()
            .toList(),
        p2pPublicDiscovery: _publicDiscovery,
        p2pPeerExchange: _peerExchange,
        deviceSyncEnable: _deviceSync,
      ));
      if (mounted) setState(() => _discoveryStatus = context.l10n.ok);
    } catch (e) {
      if (mounted) {
        setState(() => _discoveryStatus = context.l10n.err(e.toString()));
      }
    } finally {
      if (mounted) setState(() => _savingDiscovery = false);
    }
  }

  Future<void> _loadRelays() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    setState(() {
      _loadingRelays = true;
      _relayError = null;
    });
    try {
      final api = CoreApi(config: cfg);
      final resp = await api.fetchRelays();
      final items = <Map<String, dynamic>>[];
      final raw = resp['items'];
      if (raw is List) {
        for (final it in raw) {
          if (it is Map) items.add(it.cast<String, dynamic>());
        }
      }
      if (mounted) setState(() => _relays = items);
    } catch (e) {
      if (mounted) setState(() => _relayError = e);
    } finally {
      if (mounted) setState(() => _loadingRelays = false);
    }
  }

  Future<void> _refreshRelays() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      await CoreApi(config: cfg).refreshRelays();
      await _loadRelays();
    } catch (e) {
      if (mounted) setState(() => _relayError = e);
    }
  }

  Future<void> _loadDirectory() async {
    setState(() {
      _loadingDirectory = true;
      _directoryError = null;
    });
    try {
      final snapshot = await RelayDirectoryService.refreshOrFallback();
      final latencies = await RelayDirectoryService.probeAll(snapshot.entries);
      if (!mounted) return;
      setState(() {
        _directoryLatencies = latencies;
        _directoryMeasuredAt = DateTime.now();
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _directoryError = e.toString());
    } finally {
      if (mounted) setState(() => _loadingDirectory = false);
    }
  }

  Widget _directorySection(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (_directoryError != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: NetworkErrorCard(
              message: context.l10n.relayDirectoryError(_directoryError!),
              onRetry: _loadDirectory,
              compact: true,
            ),
          ),
        SettingsGroup(
          title: context.l10n.networkingRelayDirectoryTitle,
          hint: [
            context.l10n.networkingRelayDirectoryHint,
            if (_directoryMeasuredAt != null)
              context.l10n
                  .relayLatencyMeasuredAt(_formatClock(_directoryMeasuredAt!)),
          ].join('\n'),
          children: [
            SettingsRow(
              icon: Icons.speed_rounded,
              title: _directoryLatencies.isEmpty
                  ? context.l10n.relayDirectoryEmpty
                  : context.l10n
                      .networkingRelaysCount(_directoryLatencies.length),
              trailing: IconButton(
                tooltip: context.l10n.relayDirectoryRefresh,
                onPressed: _loadingDirectory ? null : _loadDirectory,
                icon: _loadingDirectory
                    ? const Icon(Icons.hourglass_top)
                    : const Icon(Icons.speed),
              ),
            ),
            for (var i = 0; i < _directoryLatencies.length; i++)
              ListTile(
                contentPadding: const EdgeInsets.symmetric(horizontal: 16),
                leading: SizedBox(
                  width: 24,
                  child: Text('#${i + 1}',
                      style: TextStyle(
                          color: scheme.onSurfaceVariant,
                          fontSize: UiTokens.textCaption,
                          fontWeight: FontWeight.w700)),
                ),
                title: Text(_directoryLatencies[i].entry.name,
                    maxLines: 1, overflow: TextOverflow.ellipsis),
                subtitle: Text(_directoryLatencies[i].entry.host,
                    maxLines: 1, overflow: TextOverflow.ellipsis),
                trailing: RelayLatencyBadge(latency: _directoryLatencies[i]),
              ),
            SettingsRow(
              icon: Icons.add_rounded,
              title: context.l10n.relayDirectoryAddYours,
              trailing: const Icon(Icons.open_in_new_rounded, size: 18),
              onTap: () => launchUrl(Uri.parse(RelayDirectory.submitUrl),
                  mode: LaunchMode.externalApplication),
            ),
          ],
        ),
      ],
    );
  }

  String _formatClock(DateTime value) {
    String two(int n) => n.toString().padLeft(2, '0');
    return '${two(value.hour)}:${two(value.minute)}:${two(value.second)}';
  }

  @override
  Widget build(BuildContext context) {
    final cfg = widget.appState.config!;
    final italian = Localizations.localeOf(context).languageCode == 'it';
    final syncError = _accountSync?['error']?.toString() ?? '';
    final authError = _relayError is CoreApiException &&
        (_relayError as CoreApiException).isAuth;
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.networkingTitle)),
      body: SettingsPage(
        children: [
          SettingsGroup(
            children: [
              SettingsRow(
                icon: syncError.isNotEmpty ? Icons.sync_problem : Icons.sync,
                title: italian
                    ? 'Sincronizzazione account'
                    : 'Account synchronization',
                subtitle: syncError.isNotEmpty
                    ? syncError
                    : (_accountSync?['last_ok'] == null
                        ? (italian
                            ? 'In attesa della prima sincronizzazione'
                            : 'Waiting for initial synchronization')
                        : (italian
                            ? 'Profilo, follower, seguiti e post sincronizzati'
                            : 'Profile, followers, following and posts synchronized')),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.networkingTitle,
            hint: context.l10n.networkingHint,
            children: [
              SettingsRow(
                icon: Icons.public_rounded,
                title: context.l10n.networkingRelay,
                subtitle: cfg.publicBaseUrl,
              ),
              SettingsRow(
                icon: Icons.cable_rounded,
                title: context.l10n.networkingRelayWs,
                subtitle: cfg.relayWs,
              ),
              SettingsRow(
                icon: Icons.settings_ethernet_rounded,
                title: context.l10n.networkingBind,
                subtitle: cfg.bind,
              ),
              SettingsRow(
                icon: Icons.hub_outlined,
                title: context.l10n.networkingP2p,
                value: cfg.p2pEnable
                    ? context.l10n.enabled
                    : context.l10n.disabled,
              ),
              SettingsRow(
                icon: Icons.tune,
                title: context.l10n.networkingEditAccount,
                onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
                    builder: (_) =>
                        EditConfigScreen(appState: widget.appState))),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.networkingDiscoveryTitle,
            hint: _discoveryStatus,
            children: [
              SettingsSwitch(
                title: context.l10n.networkingPublicDiscovery,
                subtitle: context.l10n.networkingPublicDiscoveryHint,
                value: _publicDiscovery,
                onChanged: _savingDiscovery
                    ? null
                    : (v) => setState(() => _publicDiscovery = v),
              ),
              SettingsSwitch(
                title: context.l10n.networkingPeerExchange,
                subtitle: context.l10n.networkingPeerExchangeHint,
                value: _peerExchange,
                onChanged: _savingDiscovery
                    ? null
                    : (v) => setState(() => _peerExchange = v),
              ),
              SettingsSwitch(
                key: const Key('deviceSyncToggle'),
                title: context.l10n.networkingDeviceSync,
                subtitle: context.l10n.networkingDeviceSyncHint,
                value: _deviceSync,
                onChanged: _savingDiscovery
                    ? null
                    : (v) => setState(() => _deviceSync = v),
              ),
              SettingsBody(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    TextField(
                      key: const Key('p2pBootstrapField'),
                      controller: _bootstrap,
                      enabled: !_savingDiscovery,
                      minLines: 2,
                      maxLines: 5,
                      decoration: InputDecoration(
                          labelText: context.l10n.networkingBootstrapLabel,
                          helperText: context.l10n.networkingBootstrapHint,
                          helperMaxLines: 3),
                    ),
                    const SizedBox(height: 12),
                    FilledButton(
                        key: const Key('saveDiscoveryButton'),
                        onPressed: _savingDiscovery ? null : _saveDiscovery,
                        child: Text(context.l10n.save)),
                  ],
                ),
              ),
            ],
          ),
          _directorySection(context),
          if (_relayError != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: NetworkErrorCard(
                title: authError ? context.l10n.coreAuthErrorTitle : null,
                hint: authError ? context.l10n.coreAuthErrorHint : null,
                message: _relayError?.toString() ??
                    context.l10n.networkingRelaysError,
                onRetry: _refreshRelays,
                compact: true,
              ),
            ),
          SettingsGroup(
            title: context.l10n.networkingRelaysTitle,
            hint: _relays.isEmpty && !_loadingRelays
                ? context.l10n.networkingRelaysEmpty
                : null,
            children: [
              SettingsRow(
                icon: Icons.dns_outlined,
                title: context.l10n.networkingRelaysCount(_relays.length),
                trailing: IconButton(
                  onPressed: _loadingRelays ? null : _refreshRelays,
                  icon: _loadingRelays
                      ? const SizedBox(
                          width: 16,
                          height: 16,
                          child: CircularProgressIndicator(strokeWidth: 2))
                      : const Icon(Icons.refresh),
                ),
              ),
              for (final r in _relays)
                SettingsRow(
                  title:
                      (r['relay_base_url'] ?? r['relay_url'] ?? '').toString(),
                  subtitle:
                      (r['relay_ws_url'] ?? r['relay_ws'] ?? '').toString(),
                ),
              SettingsRow(
                icon: Icons.admin_panel_settings_outlined,
                title: context.l10n.relayAdminTitle,
                subtitle: context.l10n.relayAdminHint,
                onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
                    builder: (_) =>
                        RelayAdminScreen(appState: widget.appState))),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.networkingApRelays,
            children: [
              if (cfg.apRelays.isEmpty)
                SettingsBody(
                  child: Text(
                    context.l10n.networkingApRelaysEmpty,
                    style: TextStyle(
                        color: Theme.of(context).colorScheme.onSurfaceVariant),
                  ),
                )
              else
                for (final r in cfg.apRelays) SettingsRow(title: r),
            ],
          ),
        ],
      ),
    );
  }
}
