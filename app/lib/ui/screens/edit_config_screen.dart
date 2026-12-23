/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/relay_directory.dart';
import '../../services/call_ice_config.dart';
import '../../services/relay_directory_service.dart';
import '../../state/app_state.dart';
import '../widgets/relay_latency_badge.dart';
import '../widgets/settings_group.dart';

class EditConfigScreen extends StatefulWidget {
  const EditConfigScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<EditConfigScreen> createState() => _EditConfigScreenState();
}

class _EditConfigScreenState extends State<EditConfigScreen> {
  late final TextEditingController _username;
  late final TextEditingController _domain;
  late final TextEditingController _publicBaseUrl;
  late final TextEditingController _relayWs;
  late final TextEditingController _relayToken;
  late final TextEditingController _bind;
  late final TextEditingController _internalToken;
  late final TextEditingController _p2pRelayReserve;
  late final TextEditingController _webrtcIceUrls;
  late final TextEditingController _webrtcIceUsername;
  late final TextEditingController _webrtcIceCredential;
  bool _p2pEnable = false;
  bool _webrtcEnable = false;
  bool _conferenceEnable = false;
  String _postDeliveryMode = CoreConfig.postDeliveryP2pRelay;
  bool _customRelay = false;
  bool _discovering = false;
  String? _relayDiscoveryError;
  final List<_RelayOption> _relayOptions = [];
  _RelayOption? _selectedRelay;

  @override
  void initState() {
    super.initState();
    final cfg = widget.appState.config!;
    _username = TextEditingController(text: cfg.username);
    _domain = TextEditingController(text: cfg.domain);
    _publicBaseUrl = TextEditingController(text: cfg.publicBaseUrl);
    _relayWs = TextEditingController(text: cfg.relayWs);
    _relayToken = TextEditingController(text: cfg.relayToken);
    _bind = TextEditingController(text: cfg.bind);
    _internalToken = TextEditingController(text: cfg.internalToken);
    _p2pRelayReserve =
        TextEditingController(text: cfg.p2pRelayReserve.join('\n'));
    _p2pEnable = cfg.p2pEnable;
    _webrtcIceUrls = TextEditingController(text: cfg.webrtcIceUrls.join('\n'));
    _webrtcIceUsername =
        TextEditingController(text: cfg.webrtcIceUsername ?? '');
    _webrtcIceCredential =
        TextEditingController(text: cfg.webrtcIceCredential ?? '');
    _webrtcEnable = cfg.webrtcEnable;
    _conferenceEnable = cfg.conferenceEnable;
    _postDeliveryMode = cfg.postDeliveryMode;
    _seedRelayOptions(cfg.publicBaseUrl, cfg.relayWs);
  }

  @override
  void dispose() {
    _username.dispose();
    _domain.dispose();
    _publicBaseUrl.dispose();
    _relayWs.dispose();
    _relayToken.dispose();
    _bind.dispose();
    _internalToken.dispose();
    _p2pRelayReserve.dispose();
    _webrtcIceUrls.dispose();
    _webrtcIceUsername.dispose();
    _webrtcIceCredential.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final running = widget.appState.isRunning;
    return Scaffold(
      appBar: AppBar(
        title: Text(context.l10n.editAccountTitle),
        actions: [
          TextButton(
            onPressed: () => _save(context),
            child: Text(context.l10n.editAccountSave),
          ),
        ],
      ),
      body: SettingsPage(
        children: [
          if (running)
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 0, 4, 16),
              child: Text(
                context.l10n.editAccountCoreRunningWarning,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ),
          SettingsGroup(
            title: context.l10n.settingsAccount,
            children: [
              SettingsBody(
                child: _fields([
                  _field(context.l10n.onboardingUsername, _username),
                  _field(context.l10n.onboardingRelayToken, _relayToken,
                      secret: true),
                ]),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.onboardingRelaySelect,
            hint: context.l10n.relayDirectoryHint,
            children: [
              SettingsBody(child: _relayPicker(context)),
              SettingsSwitch(
                title: context.l10n.onboardingRelayCustom,
                value: _customRelay,
                onChanged: (v) => setState(() => _customRelay = v),
              ),
              if (_customRelay)
                SettingsBody(
                  child: _fields([
                    _field(context.l10n.onboardingDomain, _domain),
                    _field(
                        context.l10n.editAccountRelayPublicUrl, _publicBaseUrl),
                    _field(context.l10n.editAccountRelayWs, _relayWs),
                  ]),
                ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.networkingTitle,
            children: [
              SettingsSwitch(
                title: context.l10n.onboardingEnableP2p,
                value: _p2pEnable,
                onChanged: (v) => setState(() => _p2pEnable = v),
              ),
              SettingsChoice<String>(
                title: context.l10n.postDeliveryModeLabel,
                value: _postDeliveryMode,
                options: {
                  CoreConfig.postDeliveryP2pRelay:
                      context.l10n.postDeliveryP2pRelay,
                  CoreConfig.postDeliveryP2pOnly:
                      context.l10n.postDeliveryP2pOnly,
                },
                onChanged: (v) => setState(() => _postDeliveryMode = v),
              ),
              SettingsBody(
                child: _field(
                    context.l10n.p2pRelayReserveLabel, _p2pRelayReserve,
                    maxLines: 3),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.webrtcSectionTitle,
            children: [
              SettingsSwitch(
                title: context.l10n.webrtcSectionTitle,
                subtitle: context.l10n.webrtcSectionHint,
                value: _webrtcEnable,
                onChanged: (v) => setState(() => _webrtcEnable = v),
              ),
              SettingsSwitch(
                title: context.l10n.conferenceSectionTitle,
                subtitle: context.l10n.conferenceSectionHint,
                value: _conferenceEnable,
                onChanged: (v) => setState(() => _conferenceEnable = v),
              ),
              SettingsBody(
                child: _fields([
                  _field(context.l10n.webrtcIceUrlsLabel, _webrtcIceUrls,
                      maxLines: 3),
                  _field(
                      context.l10n.webrtcIceUsernameLabel, _webrtcIceUsername),
                  _field(context.l10n.webrtcIceCredentialLabel,
                      _webrtcIceCredential,
                      secret: true),
                ]),
              ),
              SettingsRow(
                icon: Icons.bolt_rounded,
                title: context.l10n.webrtcAutofill,
                onTap: () =>
                    setState(() => _autofillNetworkingDefaults(force: true)),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.settingsAdvanced,
            children: [
              SettingsBody(
                child: _fields([
                  _field(context.l10n.onboardingBind, _bind),
                  _field(context.l10n.onboardingInternalToken, _internalToken,
                      secret: true),
                ]),
              ),
              SettingsRow(
                icon: Icons.autorenew_rounded,
                title: context.l10n.editAccountRegenerateInternal,
                onTap: () => setState(
                    () => _internalToken.text = CoreConfig.randomToken()),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _fields(List<Widget> fields) => Column(
        children: [
          for (final (i, field) in fields.indexed) ...[
            if (i > 0) const SizedBox(height: 12),
            field,
          ],
        ],
      );

  Widget _field(String label, TextEditingController controller,
          {int maxLines = 1, bool secret = false}) =>
      _ConfigField(
        label: label,
        controller: controller,
        maxLines: maxLines,
        secret: secret,
      );

  Widget _relayPicker(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DropdownButtonFormField<_RelayOption>(
          isExpanded: true,
          initialValue: _selectedRelay,
          items: _relayOptions
              .map((r) => DropdownMenuItem(
                    value: r,
                    child: Text(r.label, overflow: TextOverflow.ellipsis),
                  ))
              .toList(),
          onChanged: _discovering
              ? null
              : (value) {
                  setState(() => _selectedRelay = value);
                  if (value != null) {
                    _applyRelayOption(value);
                  }
                },
          decoration: InputDecoration(
            hintText: context.l10n.onboardingRelayPick,
          ),
        ),
        const SizedBox(height: 12),
        OutlinedButton.icon(
          onPressed: _discovering ? null : _discoverRelays,
          icon: _discovering
              ? const SizedBox(
                  width: 16,
                  height: 16,
                  child: CircularProgressIndicator(strokeWidth: 2))
              : const Icon(Icons.public),
          label: Text(_discovering
              ? context.l10n.onboardingRelayDiscovering
              : context.l10n.onboardingRelayDiscover),
        ),
        if (_relayDiscoveryError != null) ...[
          const SizedBox(height: 6),
          Text(
            _relayDiscoveryError!,
            style: TextStyle(
                color: Theme.of(context).colorScheme.error, fontSize: 12),
          ),
        ],
      ],
    );
  }

  /// Opening the page changes nothing: a relay or a TURN server set by hand
  /// stays until the user picks another one.
  void _seedRelayOptions(String current, String relayWs) {
    final set = <String>{};
    final currentOpt = _relayOptionFromUrl(current, wsUrl: relayWs);
    if (currentOpt != null) {
      _relayOptions.add(currentOpt);
      set.add(currentOpt.publicUrl);
      _selectedRelay = currentOpt;
    }
    _loadDirectoryOptions(set);
  }

  Future<void> _loadDirectoryOptions(Set<String> seen) async {
    final snapshot = await RelayDirectoryService.cachedOrBundled();
    if (snapshot == null || !mounted) return;
    final options = snapshot.entries
        .map(_relayOptionFromEntry)
        .where((opt) => seen.add(opt.publicUrl))
        .toList(growable: false);
    if (options.isEmpty) return;
    setState(() => _relayOptions.addAll(options));
  }

  Future<void> _discoverRelays() async {
    setState(() {
      _discovering = true;
      _relayDiscoveryError = null;
    });
    try {
      final snapshot = await RelayDirectoryService.fetch();
      final latencies = await RelayDirectoryService.probeAll(snapshot.entries);
      final found = <_RelayOption>[];
      for (var i = 0; i < latencies.length; i++) {
        found.add(_relayOptionFromLatency(latencies[i], rank: i + 1));
      }
      if (found.isEmpty) {
        if (!mounted) return;
        setState(() => _relayDiscoveryError = context.l10n.relayDirectoryEmpty);
        return;
      }
      if (!mounted) return;
      setState(() {
        // The account lives on its relay: a faster one is only offered.
        final current = _selectedRelay;
        final listed =
            found.where((r) => r.publicUrl == current?.publicUrl).firstOrNull;
        _relayOptions
          ..clear()
          ..addAll([
            if (current != null && listed == null) current,
            ...found,
          ]);
        _selectedRelay = listed ?? current;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _relayDiscoveryError = e.toString());
    } finally {
      if (mounted) setState(() => _discovering = false);
    }
  }

  _RelayOption _relayOptionFromEntry(RelayDirectoryEntry entry) {
    return _RelayOption(
      publicUrl: entry.url,
      wsUrl: entry.ws,
      domain: entry.host,
      label: entry.name,
    );
  }

  _RelayOption _relayOptionFromLatency(RelayLatency latency, {int? rank}) {
    final entry = latency.entry;
    final suffix = relayLatencyLabel(context, latency);
    return _RelayOption(
      publicUrl: entry.url,
      wsUrl: entry.ws,
      domain: entry.host,
      label: rank == null
          ? '${entry.host} — $suffix'
          : '#$rank ${entry.host} — $suffix',
      latencyMs: latency.latencyMs,
      failure: latency.failure,
      rank: rank,
    );
  }

  void _applyRelayOption(_RelayOption relay) {
    _publicBaseUrl.text = relay.publicUrl;
    _relayWs.text = relay.wsUrl;
    _domain.text = relay.domain;
    _customRelay = false;
    _autofillNetworkingDefaults(force: true);
  }

  _RelayOption? _relayOptionFromUrl(String url, {String? wsUrl}) {
    final uri = Uri.tryParse(url);
    if (uri == null || uri.host.isEmpty) return null;
    final scheme = uri.scheme.isEmpty ? 'https' : uri.scheme;
    final publicUrl = uri
        .replace(scheme: scheme)
        .toString()
        .trim()
        .replaceAll(RegExp(r'/$'), '');
    final wsScheme = scheme == 'https' ? 'wss' : 'ws';
    final derivedWs = uri
        .replace(scheme: wsScheme)
        .toString()
        .trim()
        .replaceAll(RegExp(r'/$'), '');
    final domain = uri.host;
    return _RelayOption(
      publicUrl: publicUrl,
      wsUrl: (wsUrl ?? '').trim().isEmpty ? derivedWs : wsUrl!.trim(),
      domain: domain,
      label: uri.host,
    );
  }

  void _autofillNetworkingDefaults({required bool force}) {
    if (_webrtcEnable == false && _p2pEnable) {
      _webrtcEnable = true;
    }
    if (force || _webrtcIceUrls.text.trim().isEmpty) {
      _webrtcIceUrls.text = defaultCallIceUrls.join('\n');
    }
  }

  Future<void> _save(BuildContext context) async {
    final relayToken = _relayToken.text.trim();
    if (relayToken.length < 16) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.onboardingRelayTokenTooShort)),
      );
      return;
    }
    final cfg = widget.appState.config!.copyWith(
      username: _username.text.trim(),
      domain: _domain.text.trim(),
      publicBaseUrl: _publicBaseUrl.text.trim(),
      relayWs: _relayWs.text.trim(),
      relayToken: relayToken,
      bind: _bind.text.trim(),
      internalToken: _internalToken.text.trim(),
      p2pEnable: _p2pEnable,
      p2pRelayReserve: _p2pRelayReserve.text
          .split('\n')
          .map((s) => s.trim())
          .where((s) => s.isNotEmpty)
          .toList(),
      webrtcEnable: _webrtcEnable,
      conferenceEnable: _conferenceEnable,
      webrtcIceUrls: _webrtcIceUrls.text
          .split('\n')
          .map((s) => s.trim())
          .where((s) => s.isNotEmpty)
          .toList(),
      webrtcIceUsername: _webrtcIceUsername.text.trim().isEmpty
          ? null
          : _webrtcIceUsername.text.trim(),
      webrtcIceCredential: _webrtcIceCredential.text.trim().isEmpty
          ? null
          : _webrtcIceCredential.text.trim(),
      postDeliveryMode: _postDeliveryMode,
    );

    try {
      await widget.appState.replaceConfig(cfg);
    } catch (e) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.err(e.toString()))),
      );
      return;
    }
    if (!context.mounted) return;
    Navigator.of(context).pop();
  }
}

/// A value of the configuration; a secret is covered until it is asked for.
class _ConfigField extends StatefulWidget {
  const _ConfigField({
    required this.label,
    required this.controller,
    required this.maxLines,
    required this.secret,
  });

  final String label;
  final TextEditingController controller;
  final int maxLines;
  final bool secret;

  @override
  State<_ConfigField> createState() => _ConfigFieldState();
}

class _ConfigFieldState extends State<_ConfigField> {
  late bool _hidden = widget.secret;

  @override
  Widget build(BuildContext context) => TextField(
        controller: widget.controller,
        maxLines: widget.maxLines,
        obscureText: _hidden,
        autocorrect: false,
        enableSuggestions: false,
        decoration: InputDecoration(
          labelText: widget.label,
          suffixIcon: !widget.secret
              ? null
              : IconButton(
                  tooltip: _hidden
                      ? context.l10n.noteShowContent
                      : context.l10n.noteHideContent,
                  onPressed: () => setState(() => _hidden = !_hidden),
                  icon: Icon(_hidden
                      ? Icons.visibility_outlined
                      : Icons.visibility_off_outlined),
                ),
        ),
      );
}

class _RelayOption {
  _RelayOption({
    required this.publicUrl,
    required this.wsUrl,
    required this.domain,
    required this.label,
    this.latencyMs,
    this.failure,
    this.rank,
  });

  final String publicUrl;
  final String wsUrl;
  final String domain;
  final String label;
  final int? latencyMs;
  final RelayProbeFailure? failure;
  final int? rank;
}
