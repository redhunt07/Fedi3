import '../utils/visible_polling.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';
import 'package:http/http.dart' as http;

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../../model/core_config.dart';
import '../../model/peer_account.dart';
import '../../services/relay_resilience.dart';
import 'backup_relay_screen.dart';
import 'profile_screen.dart';
import 'relay_migration_screen.dart';
import '../utils/time_ago.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/network_error_card.dart';
import '../widgets/settings_group.dart';
import '../widgets/skeleton.dart';
import '../theme/ui_tokens.dart';

class RelaysScreen extends StatefulWidget {
  const RelaysScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<RelaysScreen> createState() => _RelaysScreenState();
}

class _RelaysScreenState extends State<RelaysScreen> with VisiblePolling {
  @override
  void onVisibleAgain() {
    _refreshPeers();
  }

  bool _loading = false;
  String? _error;
  bool _refused = false;
  Map<String, dynamic>? _stats;
  Map<String, dynamic>? _coverage;
  List<dynamic>? _relays;
  List<dynamic>? _peers;
  String _peerQuery = '';
  final Map<String, int> _relayLatencyMs = {};
  String? _recommendedRelay;
  Timer? _peerRefresh;
  bool _loadingPeers = false;
  bool _rawTelemetryOpen = false;
  ResilienceStatus? _resilience;

  @override
  void initState() {
    super.initState();
    _refresh();
    _peerRefresh = visiblePeriodic(const Duration(seconds: 10), () async {
      // The card about a silent relay must leave as soon as the relay is back.
      unawaited(_refreshResilience());
      await _refreshPeers();
    });
  }

  @override
  void dispose() {
    _peerRefresh?.cancel();
    super.dispose();
  }

  /// Independent of the relay statistics: it must show exactly when the
  /// relay does not answer.
  Future<void> _refreshResilience() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final status = await ResilienceStatus.load(CoreApi(config: cfg));
      if (mounted) setState(() => _resilience = status);
    } catch (_) {
      // The core may be restarting; the rows still open their screens.
    }
  }

  Future<void> _open(Widget screen) async {
    await Navigator.of(context)
        .push(MaterialPageRoute<void>(builder: (_) => screen));
    if (mounted) await _refresh();
  }

  Future<void> _refresh() async {
    final cfg = widget.appState.config!;
    final api = CoreApi(config: cfg);
    unawaited(_refreshResilience());
    setState(() {
      _loading = true;
      _error = null;
      _refused = false;
    });
    try {
      final stats = await api.fetchRelayStats();
      final list = await api.fetchRelayList();
      final coverage = await api.fetchRelayCoverage();
      final peers = await api.fetchRelayPeers(query: _peerQuery);
      final relays = (list['relays'] as List<dynamic>? ?? []);
      final latency = await _measureRelayLatency(relays);
      if (!mounted) return;
      setState(() {
        _stats = stats;
        _relays = relays;
        _coverage = coverage;
        _peers = (peers['items'] as List<dynamic>? ?? []);
        _relayLatencyMs
          ..clear()
          ..addAll(latency);
        _recommendedRelay = _pickRecommendedRelay(latency);
      });
    } catch (e) {
      if (!mounted) return;
      final refused = await widget.appState.isRelayRefusal(e);
      if (!mounted) return;
      setState(() {
        _error = e.toString();
        _refused = refused;
      });
    } finally {
      if (mounted) {
        setState(() => _loading = false);
      }
    }
  }

  Future<void> _refreshPeers({bool showLoading = false}) async {
    if (_loadingPeers) return;
    if (!mounted) return;
    final cfg = widget.appState.config!;
    final api = CoreApi(config: cfg);
    _loadingPeers = true;
    if (showLoading) {
      setState(() {});
    }
    try {
      final peers = await api.fetchRelayPeers(query: _peerQuery);
      if (!mounted) return;
      setState(() {
        _peers = (peers['items'] as List<dynamic>? ?? []);
      });
    } catch (_) {
      // Best-effort: keep existing list if refresh fails.
    } finally {
      _loadingPeers = false;
      if (showLoading && mounted) {
        setState(() {});
      }
    }
  }

  String _duration(BuildContext context, Duration d) {
    final l10n = context.l10n;
    if (d.inHours < 1) return l10n.resilMinutes(d.inMinutes);
    if (d.inDays < 2) return l10n.resilHours(d.inHours);
    return l10n.resilDays(d.inDays);
  }

  /// The relay has been silent for a while: say so, and offer the way out.
  Widget _outageCard(BuildContext context, ResilienceStatus status) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final backup = status.backup;
    final backupHost = backup == null ? '' : _host(backup.base);
    final text = backup == null
        ? l10n.resilOutageNoBackup
        : status.shouldOfferBackup
            ? l10n.resilOutageBackup(backupHost)
            : backup.reachableNow == false
                ? l10n.resilOutageBackupDown(backupHost)
                : l10n.resilOutageNoBackup;
    return Padding(
      key: const Key('relayOutageCard'),
      padding: const EdgeInsets.fromLTRB(4, 0, 4, 18),
      child: Container(
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(
          color: scheme.error.withAlpha(22),
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Icon(Icons.cloud_off_rounded, size: 20, color: scheme.error),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                      l10n.resilOutageTitle(_host(status.primaryBase),
                          _duration(context, status.downFor!)),
                      style: const TextStyle(
                          fontSize: UiTokens.textBody,
                          fontWeight: FontWeight.w600)),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Text(text,
                style:
                    const TextStyle(fontSize: UiTokens.textMeta, height: 1.4)),
            if (status.shouldOfferBackup) ...[
              const SizedBox(height: 12),
              FilledButton.icon(
                key: const Key('relayOutageMove'),
                onPressed: () async {
                  final moved =
                      await confirmMoveToBackupRelay(context, widget.appState);
                  if (moved && mounted) await _refresh();
                },
                icon: const Icon(Icons.swap_horiz_rounded),
                label: Text(l10n.backupRelaySwitchNow),
              ),
            ],
          ],
        ),
      ),
    );
  }

  /// The two things that keep the account when the relay is gone.
  Widget _resilienceGroup(BuildContext context, CoreConfig cfg) {
    final l10n = context.l10n;
    final status = _resilience;
    final pending = status?.oldRelayPending;
    return SettingsGroup(
      title: l10n.resilTitle,
      hint: pending != null
          ? l10n.resilOldRelayPending(_host(pending))
          : l10n.resilHint,
      children: [
        SettingsRow(
          key: const Key('backupRelayRow'),
          icon: Icons.shield_outlined,
          title: l10n.backupRelayTitle,
          value: cfg.hasBackupRelay
              ? _host(cfg.backupRelayUrl!)
              : l10n.backupRelayNone,
          onTap: () => _open(BackupRelayScreen(appState: widget.appState)),
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final cfg = widget.appState.config!;
    final relays = [...?_relays?.whereType<Map>()];
    final peers = groupPeersByAccount(_peers ?? const []);
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return Scaffold(
      appBar: AppBar(
        title: Text(l10n.relaysTitle),
        actions: [
          IconButton(
              tooltip: l10n.migrateTitle,
              onPressed: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                      builder: (_) =>
                          RelayMigrationScreen(appState: widget.appState))),
              icon: const Icon(Icons.swap_horiz_rounded)),
          IconButton(
              tooltip: l10n.telemetryRefresh,
              onPressed: _loading ? null : _refresh,
              icon: const Icon(Icons.refresh_rounded)),
        ],
      ),
      body: RefreshIndicator(
        onRefresh: _refresh,
        child: SettingsPage(
          children: [
            SettingsGroup(
              title: l10n.relaysCurrent,
              children: [
                SettingsRow(
                  icon: Icons.hub_outlined,
                  title: _host(cfg.publicBaseUrl),
                  subtitle: _relayDetails(context, cfg.publicBaseUrl),
                ),
                SettingsRow(
                  icon: Icons.swap_horiz_rounded,
                  title: l10n.migrateTitle,
                  subtitle: l10n.migrateSubtitle,
                  onTap: () => Navigator.of(context).push(
                      MaterialPageRoute<void>(
                          builder: (_) =>
                              RelayMigrationScreen(appState: widget.appState))),
                ),
              ],
            ),
            if (_resilience?.relayLooksGone ?? false)
              _outageCard(context, _resilience!),
            _resilienceGroup(context, cfg),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(bottom: 16),
                child: NetworkErrorCard(
                  title: _refused ? l10n.relayRefusedTitle : null,
                  hint: _refused ? l10n.relayRefusedHint : null,
                  message: _refused ? null : _error,
                  onRetry: _refresh,
                  compact: true,
                ),
              ),
            if (_loading && _stats == null && _error == null) Skeleton.rows(),
            if (_stats != null) _telemetryGroup(context, _stats!),
            if (_coverage != null) _coverageGroup(context, _coverage!),
            if (relays.isNotEmpty)
              SettingsGroup(
                title: l10n.relaysKnown,
                children: [for (final r in relays) _relayRow(context, r)],
              ),
            SettingsGroup(
              title: l10n.relaysPeersTitle,
              children: [
                SettingsBody(
                  child: TextField(
                    decoration: InputDecoration(
                      prefixIcon: const Icon(Icons.search_rounded),
                      hintText: l10n.relaysPeersSearchHint,
                      suffixIcon: _loadingPeers
                          ? const Padding(
                              padding: EdgeInsets.all(14),
                              child: SizedBox.square(
                                dimension: 18,
                                child:
                                    CircularProgressIndicator(strokeWidth: 2),
                              ),
                            )
                          : null,
                    ),
                    onChanged: (value) {
                      _peerQuery = value;
                      if (!_loading) {
                        _refreshPeers(showLoading: true);
                      }
                    },
                  ),
                ),
                if (!_loading && !_loadingPeers && peers.isEmpty)
                  Padding(
                    padding: const EdgeInsets.all(16),
                    child: Text(l10n.relaysPeersEmpty,
                        style: TextStyle(color: muted)),
                  ),
                for (final p in peers) _peerRow(context, p),
              ],
            ),
          ],
        ),
      ),
    );
  }

  static String _host(String url) {
    final host = Uri.tryParse(url)?.host ?? '';
    return host.isEmpty ? url : host;
  }

  /// When a relay was seen, how fast it answers and how much it can search.
  String? _relayDetails(BuildContext context, String url, [Map? relay]) {
    final lastSeenMs = (relay?['last_seen_ms'] as num?)?.toInt();
    final latency = _relayLatencyMs[url];
    final coverage = _coverageFromTelemetry(context, relay?['telemetry']);
    final lines = [
      if (lastSeenMs != null)
        context.l10n.relaysLastSeenLabel(formatTimeAgo(
            context, DateTime.fromMillisecondsSinceEpoch(lastSeenMs))),
      if (latency != null) context.l10n.relaysLatency(latency),
      if (coverage != null) coverage,
    ];
    return lines.isEmpty ? null : lines.join('\n');
  }

  Widget _relayRow(BuildContext context, Map relay) {
    final url = relay['relay_url']?.toString() ?? '';
    final scheme = Theme.of(context).colorScheme;
    return SettingsRow(
      icon: Icons.dns_outlined,
      title: _host(url),
      subtitle: _relayDetails(context, url, relay),
      trailing: _recommendedRelay != url
          ? null
          : Container(
              padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
              decoration: BoxDecoration(
                color: scheme.primary.withAlpha(30),
                borderRadius: BorderRadius.circular(UiTokens.radiusSm),
              ),
              child: Text(context.l10n.relaysRecommended,
                  style: TextStyle(
                      fontSize: UiTokens.textCaption,
                      fontWeight: FontWeight.w600,
                      color: scheme.primary)),
            ),
    );
  }

  Widget _peerRow(BuildContext context, Map<String, dynamic> p) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final actor = p['actor_url'] as String;
    final name = p['username'] as String;
    final devices = p['devices'] as List<Map<String, dynamic>>;
    return ExpansionTile(
      shape: const Border(),
      collapsedShape: const Border(),
      leading: _peerAvatar(context, name, p['online'] == true),
      title: Text(name,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(fontWeight: FontWeight.w600)),
      subtitle: Text(
        [
          if (_host(actor).isNotEmpty) _host(actor),
          context.l10n.relaysDevices(devices.length),
        ].join(' · '),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: TextStyle(fontSize: UiTokens.textMeta, color: muted),
      ),
      children: [
        for (final device in devices)
          ListTile(
            dense: true,
            leading: Icon(Icons.devices_rounded, size: 20, color: muted),
            title: Text(device['peer_id']?.toString() ?? '',
                maxLines: 1, overflow: TextOverflow.ellipsis),
            subtitle: Text(device['online'] == true
                ? context.l10n.presenceOnline
                : context.l10n.presenceOffline),
          ),
        if (actor.isNotEmpty)
          SettingsRow(
            icon: Icons.person_outline_rounded,
            title: context.l10n.reelsViewProfile,
            onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
                builder: (_) =>
                    ProfileScreen(appState: widget.appState, actorUrl: actor))),
          ),
      ],
    );
  }

  Widget _peerAvatar(BuildContext context, String username, bool online) =>
      Stack(
        clipBehavior: Clip.none,
        children: [
          ChatAvatar(name: username, size: 40),
          Positioned(
            right: -1,
            bottom: -1,
            child: Container(
              width: 13,
              height: 13,
              decoration: BoxDecoration(
                color: online ? const Color(UiTokens.online) : Colors.grey,
                shape: BoxShape.circle,
                border: Border.all(
                    color: Theme.of(context).colorScheme.surface, width: 2),
              ),
            ),
          ),
        ],
      );

  Widget _telemetryGroup(BuildContext context, Map<String, dynamic> stats) {
    // The core returns the telemetry object at the top level; older payloads
    // nested it under "telemetry".
    final telemetry = stats['telemetry'] is Map
        ? (stats['telemetry'] as Map).cast<String, dynamic>()
        : stats;
    int? count(String key) => (telemetry[key] as num?)?.toInt();
    final relays = telemetry['relays'];
    final relayCount = relays is List ? relays.length : null;
    final measured = count('timestamp_ms');
    final scheme = Theme.of(context).colorScheme;

    final metrics = <(String, String)>[
      if (count('online_users') != null)
        (context.l10n.relaysOnlineUsers, '${count('online_users')}'),
      if (count('online_peers') != null)
        (context.l10n.relaysOnlinePeers, '${count('online_peers')}'),
      if (count('total_users') != null)
        (context.l10n.relaysTotalUsers, '${count('total_users')}'),
      if (count('total_peers_seen') != null)
        (context.l10n.relaysPeersSeen, '${count('total_peers_seen')}'),
      if (relayCount != null) (context.l10n.relaysRelayCount, '$relayCount'),
    ];

    return SettingsGroup(
      title: context.l10n.relaysTelemetry,
      hint: measured == null
          ? null
          : formatTimeAgo(
              context, DateTime.fromMillisecondsSinceEpoch(measured)),
      children: [
        for (final (label, value) in metrics)
          SettingsRow(title: label, value: value),
        SettingsRow(
          icon: Icons.data_object_rounded,
          title: context.l10n.relaysViewRaw,
          trailing: Icon(
              _rawTelemetryOpen
                  ? Icons.expand_less_rounded
                  : Icons.expand_more_rounded,
              color: scheme.onSurfaceVariant),
          onTap: () => setState(() => _rawTelemetryOpen = !_rawTelemetryOpen),
        ),
        if (_rawTelemetryOpen)
          SettingsBody(
            child: SelectableText(
              const JsonEncoder.withIndent('  ').convert(telemetry),
              style:
                  const TextStyle(fontSize: UiTokens.textCaption, height: 1.35),
            ),
          ),
      ],
    );
  }

  String _relativeMs(BuildContext context, Object? raw) {
    final ms = (raw as num?)?.toInt();
    if (ms == null || ms <= 0) return '-';
    return formatTimeAgo(context, DateTime.fromMillisecondsSinceEpoch(ms));
  }

  String? _coverageFromTelemetry(BuildContext context, Object? telemetry) {
    if (telemetry is! Map) return null;
    final indexed = (telemetry['search_indexed_users'] as num?)?.toInt();
    final total = (telemetry['search_total_users'] as num?)?.toInt();
    if (indexed == null || total == null) return null;
    return context.l10n.relaysCoverageUsers(indexed, total);
  }

  Widget _coverageGroup(BuildContext context, Map<String, dynamic> coverage) {
    final total = (coverage['total_users'] as num?)?.toDouble() ?? 0;
    final indexed = (coverage['indexed_users'] as num?)?.toDouble() ?? 0;
    final ratio = total <= 0 ? 0.0 : (indexed / total).clamp(0.0, 1.0);
    return SettingsGroup(
      title: context.l10n.relaysCoverageTitle,
      hint: context.l10n
          .relaysCoverageLast(_relativeMs(context, coverage['last_index_ms'])),
      children: [
        SettingsBody(
          title:
              context.l10n.relaysCoverageUsers(indexed.toInt(), total.toInt()),
          child: LinearProgressIndicator(
            value: ratio,
            minHeight: 6,
            borderRadius: BorderRadius.circular(3),
          ),
        ),
      ],
    );
  }

  String? _pickRecommendedRelay(Map<String, int> latency) {
    if (latency.isEmpty) return null;
    String? best;
    int? bestMs;
    latency.forEach((url, ms) {
      if (bestMs == null || ms < bestMs!) {
        best = url;
        bestMs = ms;
      }
    });
    return best;
  }

  Future<Map<String, int>> _measureRelayLatency(List<dynamic> relays) async {
    final tasks = <Future<MapEntry<String, int>?>>[];
    for (final r in relays) {
      if (r is! Map) continue;
      final url = r['relay_url']?.toString();
      if (url == null || url.isEmpty) continue;
      tasks.add(_pingRelay(url));
    }
    final entries = await Future.wait(tasks);
    final out = <String, int>{};
    for (final entry in entries) {
      if (entry != null) {
        out[entry.key] = entry.value;
      }
    }
    return out;
  }

  Future<MapEntry<String, int>?> _pingRelay(String url) async {
    final uri = Uri.tryParse(url);
    if (uri == null) return null;
    final pingUri = uri.replace(path: '/healthz');
    final sw = Stopwatch()..start();
    try {
      final resp = await http.get(pingUri).timeout(const Duration(seconds: 3));
      sw.stop();
      if (resp.statusCode >= 200 && resp.statusCode < 300) {
        return MapEntry(url, sw.elapsedMilliseconds);
      }
    } catch (_) {
      sw.stop();
    }
    return null;
  }
}
