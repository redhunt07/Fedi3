/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/relay_admin_api.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/network_error_card.dart';
import '../widgets/relay_moderation_tabs.dart';
import '../widgets/settings_group.dart';
import '../widgets/skeleton.dart';
import 'profile_screen.dart';
import '../widgets/fedi3_ui.dart';

class RelayAdminScreen extends StatefulWidget {
  const RelayAdminScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<RelayAdminScreen> createState() => _RelayAdminScreenState();
}

class _RelayAdminScreenState extends State<RelayAdminScreen>
    with SingleTickerProviderStateMixin {
  late final TabController _tabs = TabController(length: 5, vsync: this)
    ..addListener(() {
      // The actions of the title bar depend on the tab.
      if (!_tabs.indexIsChanging) setState(() {});
    });
  bool _editToken = false;
  bool _loading = false;
  String? _error;
  List<Map<String, dynamic>> _users = const [];
  List<Map<String, dynamic>> _audit = const [];
  String _userQuery = '';
  int _usersOffset = 0;
  int _auditOffset = 0;
  String _auditQuery = '';
  bool _auditOnlyFailed = false;
  bool _auditReverse = false;
  final TextEditingController _adminToken = TextEditingController();
  final TextEditingController _newUser = TextEditingController();
  final TextEditingController _newToken = TextEditingController();

  RelayAdminApi? _api;

  @override
  void initState() {
    super.initState();
    _adminToken.text = widget.appState.prefs.relayAdminToken;
    _reloadApi();
    _refreshUsers(reset: true);
    _refreshAudit(reset: true);
  }

  @override
  void dispose() {
    _tabs.dispose();
    _adminToken.dispose();
    _newUser.dispose();
    _newToken.dispose();
    super.dispose();
  }

  void _reloadApi() {
    final token = _adminToken.text.trim();
    if (token.isEmpty) {
      _api = null;
      return;
    }
    _api = RelayAdminApi(
      relayWs: widget.appState.config!.relayWs,
      adminToken: token,
    );
  }

  Future<void> _saveToken() async {
    await widget.appState.updatePrefs(
      (current) => current.copyWith(relayAdminToken: _adminToken.text.trim()),
    );
    _reloadApi();
    if (!mounted) return;
    setState(() => _editToken = false);
    await Future.wait([_refreshUsers(reset: true), _refreshAudit(reset: true)]);
  }

  Future<void> _refreshUsers({required bool reset}) async {
    final api = _api;
    if (api == null) return;
    setState(() {
      _loading = true;
      _error = null;
      if (reset) {
        _usersOffset = 0;
      }
    });
    try {
      final items = await api.listUsers(limit: 200, offset: _usersOffset);
      if (!mounted) return;
      setState(() {
        _users = reset ? items : [..._users, ...items];
        if (items.isNotEmpty) {
          _usersOffset += items.length;
        }
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _refreshAudit({required bool reset}) async {
    final api = _api;
    if (api == null) return;
    setState(() {
      _loading = true;
      _error = null;
      if (reset) {
        _auditOffset = 0;
      }
    });
    try {
      final items = await api.listAudit(limit: 200, offset: _auditOffset);
      if (!mounted) return;
      setState(() {
        _audit = reset ? items : [..._audit, ...items];
        if (items.isNotEmpty) {
          _auditOffset += items.length;
        }
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _exportAudit() async {
    if (_audit.isEmpty) return;
    final dir = await getTemporaryDirectory();
    final ts = DateTime.now().toUtc().toIso8601String().replaceAll(':', '-');
    final file =
        File('${dir.path}${Platform.pathSeparator}fedi3-relay-audit-$ts.json');
    await file.writeAsString(jsonEncode(_audit));
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.relayAdminAuditExported(file.path))),
    );
  }

  Future<void> _toggleDisable(Map<String, dynamic> user, bool disabled) async {
    final api = _api;
    if (api == null) return;
    final username = user['username']?.toString() ?? '';
    if (username.isEmpty) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      if (disabled) {
        await api.disableUser(username);
      } else {
        await api.enableUser(username);
      }
      await _refreshUsers(reset: true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _rotateToken(Map<String, dynamic> user) async {
    final api = _api;
    if (api == null) return;
    final username = user['username']?.toString() ?? '';
    if (username.isEmpty) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final token = await api.rotateToken(username);
      if (!mounted) return;
      await showDialog<void>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(context.l10n.relayAdminRotate),
          content: SelectableText(token),
          actions: [
            TextButton(
                onPressed: () => Navigator.pop(context),
                child: Text(context.l10n.ok)),
          ],
        ),
      );
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _deleteUser(Map<String, dynamic> user) async {
    final api = _api;
    if (api == null) return;
    final username = user['username']?.toString() ?? '';
    if (username.isEmpty) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.relayAdminDelete),
        content: Text(context.l10n.relayAdminDeleteConfirm(username)),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context, false),
              child: Text(context.l10n.cancel)),
          FilledButton(
              onPressed: () => Navigator.pop(context, true),
              child: Text(context.l10n.relayAdminDelete)),
        ],
      ),
    );
    if (confirmed != true) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      await api.deleteUser(username);
      await _refreshUsers(reset: true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _registerUser() async {
    final api = _api;
    if (api == null) return;
    final username = _newUser.text.trim();
    final token = _newToken.text.trim();
    if (username.isEmpty || token.isEmpty) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      await api.registerUser(username, token);
      _newUser.clear();
      _newToken.clear();
      await _refreshUsers(reset: true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  void _generateToken() {
    final rand = Random.secure();
    final bytes = List<int>.generate(24, (_) => rand.nextInt(256));
    _newToken.text =
        bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();
    setState(() {});
  }

  Future<void> _reload() async {
    if (_tabs.index == 0) await _refreshUsers(reset: true);
    if (_tabs.index == 3) await _refreshAudit(reset: true);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final api = _api;
    if (api == null || _editToken) return _tokenPage(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(l10n.relayAdminTitle),
        bottom: TabBar(
          controller: _tabs,
          isScrollable: true,
          tabAlignment: TabAlignment.start,
          tabs: [
            Tab(text: l10n.relayAdminUsers),
            Tab(text: l10n.relayAdminReports),
            Tab(text: l10n.relayAdminBlocks),
            Tab(text: l10n.relayAdminAudit),
            Tab(text: l10n.relayAdminRegister),
          ],
        ),
        actions: [
          if (_tabs.index == 3)
            IconButton(
              tooltip: l10n.relayAdminAuditExport,
              onPressed: _loading ? null : _exportAudit,
              icon: const Icon(Icons.upload_file_outlined),
            ),
          if (_tabs.index == 0 || _tabs.index == 3)
            IconButton(
              tooltip: l10n.telemetryRefresh,
              onPressed: _loading ? null : _reload,
              icon: const Icon(Icons.refresh_rounded),
            ),
          IconButton(
            tooltip: l10n.relayAdminTokenLabel,
            onPressed: () => setState(() => _editToken = true),
            icon: const Icon(Icons.key_outlined),
          ),
        ],
      ),
      body: Column(
        children: [
          SizedBox(
            height: 2,
            child: _loading ? const LinearProgressIndicator() : null,
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 12, 16, 0),
              child: NetworkErrorCard(
                  message: _error, compact: true, onRetry: _reload),
            ),
          Expanded(
            child: TabBarView(
              controller: _tabs,
              children: [
                _buildUsersTab(context),
                _reportsTab(api),
                _blocksTab(api),
                _buildAuditTab(context),
                _buildRegisterTab(context),
              ],
            ),
          ),
        ],
      ),
    );
  }

  /// The key to the relay: asked first, and changed from the title bar.
  Widget _tokenPage(BuildContext context) {
    final l10n = context.l10n;
    return PopScope(
      canPop: !_editToken,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) setState(() => _editToken = false);
      },
      child: Scaffold(
        appBar: AppBar(title: Text(l10n.relayAdminTitle)),
        body: SettingsPage(
          children: [
            SettingsGroup(
              hint: _api == null ? l10n.relayAdminTokenMissing : null,
              children: [
                SettingsRow(
                  icon: Icons.dns_outlined,
                  title: l10n.relayAdminRelayWsLabel,
                  subtitle: widget.appState.config?.relayWs ?? '',
                ),
                SettingsBody(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      TextField(
                        controller: _adminToken,
                        obscureText: true,
                        enableSuggestions: false,
                        autocorrect: false,
                        decoration: InputDecoration(
                          labelText: l10n.relayAdminTokenLabel,
                          hintText: l10n.relayAdminTokenHint,
                        ),
                        onSubmitted: (_) => _saveToken(),
                      ),
                      const SizedBox(height: 12),
                      FilledButton(
                        onPressed: _saveToken,
                        child: Text(l10n.save),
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

  Widget _reportsTab(RelayAdminApi api) => RelayReportsTab(
        key: ObjectKey(api),
        api: api,
        onOpenProfile: (actor) => Navigator.of(context).push(
          MaterialPageRoute<void>(
            builder: (_) =>
                ProfileScreen(appState: widget.appState, actorUrl: actor),
          ),
        ),
      );

  Widget _blocksTab(RelayAdminApi api) =>
      RelayBlocksTab(key: ObjectKey(api), api: api);

  /// One line per value instead of a raw map.
  Widget _details(Map<String, dynamic> values) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final MapEntry(:key, :value) in values.entries)
            if (value != null && value != '')
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(
                  '${key.replaceAll('_ms', '').replaceAll('_', ' ')}: '
                  '${key.endsWith('_ms') && value is num ? _time(value) : value is Map ? value.entries.map((e) => '${e.key} ${e.value}').join(', ') : value}',
                ),
              ),
        ],
      );

  static String _time(num ms) => DateTime.fromMillisecondsSinceEpoch(ms.toInt())
      .toString()
      .split('.')
      .first;

  /// Scrolling rows in one readable column, with a button for older ones.
  Widget _rows({
    required Widget header,
    required int count,
    required IndexedWidgetBuilder row,
    required VoidCallback onMore,
  }) =>
      LayoutBuilder(
        builder: (context, box) => ListView.builder(
          padding: EdgeInsets.symmetric(
            vertical: 12,
            horizontal: max(0, (box.maxWidth - UiTokens.contentMaxWidth) / 2),
          ),
          itemCount: count + 2,
          itemBuilder: (context, index) {
            if (index == 0) {
              return Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: header,
              );
            }
            if (index <= count) return row(context, index - 1);
            return Padding(
              padding: const EdgeInsets.all(16),
              child: Center(
                child: OutlinedButton(
                  onPressed: _loading ? null : onMore,
                  child: Text(context.l10n.listLoadMore),
                ),
              ),
            );
          },
        ),
      );

  Widget _buildUsersTab(BuildContext context) {
    final l10n = context.l10n;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    if (_loading && _users.isEmpty) return Skeleton.rows();
    final q = _userQuery.trim();
    final users = [
      for (final user in _users)
        if (user['username']?.toString().contains(q) ?? false) user,
    ];
    final disabled = _users.where((u) => u['disabled'] == true).length;
    final lastAudit = _audit.isEmpty ? null : _audit.first['created_at_ms'];
    return _rows(
      header: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          TextField(
            decoration: InputDecoration(
              prefixIcon: const Icon(Icons.search_rounded),
              hintText: l10n.relayAdminUserSearchHint,
            ),
            onChanged: (v) => setState(() => _userQuery = v),
          ),
          const SizedBox(height: 10),
          Text(
            [
              l10n.relayAdminUsersCount(_users.length),
              l10n.relayAdminUsersDisabledCount(disabled),
              if (lastAudit is num)
                '${l10n.relayAdminAuditLast}: ${_time(lastAudit)}',
            ].join(' · '),
            style: TextStyle(fontSize: UiTokens.textMeta, color: muted),
          ),
        ],
      ),
      count: users.length,
      onMore: () => _refreshUsers(reset: false),
      row: (context, index) {
        final user = users[index];
        final username = user['username']?.toString() ?? '';
        final disabled = user['disabled'] == true;
        return Opacity(
          opacity: disabled ? 0.6 : 1,
          child: ListTile(
            leading: ChatAvatar(name: username, size: 40),
            title: Text(username,
                style: const TextStyle(fontWeight: FontWeight.w600)),
            subtitle: Text(disabled
                ? l10n.relayAdminUserDisabled
                : l10n.relayAdminUserEnabled),
            trailing: PopupMenuButton<VoidCallback>(
              enabled: !_loading,
              onSelected: (action) => action(),
              itemBuilder: (context) => [
                PopupMenuItem(
                  value: () => _rotateToken(user),
                  child: MenuRow(
                      icon: Icons.key_outlined, label: l10n.relayAdminRotate),
                ),
                PopupMenuItem(
                  value: () => _toggleDisable(user, !disabled),
                  child: MenuRow(
                      icon: disabled
                          ? Icons.check_circle_outline_rounded
                          : Icons.block_rounded,
                      label: disabled
                          ? l10n.relayAdminEnable
                          : l10n.relayAdminDisable),
                ),
                PopupMenuItem(
                  value: () => _deleteUser(user),
                  child: MenuRow(
                      icon: Icons.delete_outline_rounded,
                      label: l10n.relayAdminDelete,
                      danger: true),
                ),
              ],
            ),
            onTap: _loading ? null : () => _showUser(username),
          ),
        );
      },
    );
  }

  Future<void> _showUser(String username) async {
    final api = _api;
    if (api == null) return;
    final Map<String, dynamic> detail;
    try {
      detail = await api.getUser(username);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
      return;
    }
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(username),
        content: SingleChildScrollView(child: _details(detail)),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(context.l10n.ok)),
        ],
      ),
    );
  }

  Widget _buildAuditTab(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    if (_loading && _audit.isEmpty) return Skeleton.rows();
    var events = _audit;
    final q = _auditQuery.trim().toLowerCase();
    if (q.isNotEmpty) {
      events = events.where((ev) {
        final hay = [
          ev['action'],
          ev['username'],
          ev['actor'],
          ev['ip'],
          ev['detail'],
        ].whereType<Object>().map((v) => v.toString().toLowerCase());
        return hay.any((v) => v.contains(q));
      }).toList();
    }
    if (_auditOnlyFailed) {
      events = events.where((ev) => ev['ok'] != true).toList();
    }
    if (_auditReverse) {
      events = events.reversed.toList();
    }
    return _rows(
      header: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          TextField(
            decoration: InputDecoration(
              prefixIcon: const Icon(Icons.search_rounded),
              hintText: l10n.relayAdminAuditSearchHint,
            ),
            onChanged: (v) => setState(() => _auditQuery = v),
          ),
          const SizedBox(height: 10),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilterChip(
                label: Text(l10n.relayAdminAuditFailedOnly),
                selected: _auditOnlyFailed,
                onSelected: (v) => setState(() => _auditOnlyFailed = v),
              ),
              FilterChip(
                label: Text(l10n.relayAdminAuditReverse),
                selected: _auditReverse,
                onSelected: (v) => setState(() => _auditReverse = v),
              ),
            ],
          ),
        ],
      ),
      count: events.length,
      onMore: () => _refreshAudit(reset: false),
      row: (context, index) {
        final ev = events[index];
        final ok = ev['ok'] == true;
        return ListTile(
          leading: Icon(
            ok
                ? Icons.check_circle_outline_rounded
                : Icons.error_outline_rounded,
            color: ok ? const Color(UiTokens.online) : scheme.error,
            semanticLabel: ok ? l10n.ok : l10n.relayAdminAuditFailed,
          ),
          title: Text('${ev['action']}',
              style: const TextStyle(fontWeight: FontWeight.w600)),
          subtitle: _details({...ev}
            ..remove('action')
            ..remove('ok')
            ..remove('id')),
        );
      },
    );
  }

  Widget _buildRegisterTab(BuildContext context) {
    final l10n = context.l10n;
    return SettingsPage(
      children: [
        SettingsGroup(
          children: [
            SettingsBody(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  TextField(
                    controller: _newUser,
                    autocorrect: false,
                    decoration: InputDecoration(
                      labelText: l10n.relayAdminUsername,
                      hintText: l10n.relayAdminRegisterHint,
                    ),
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _newToken,
                    autocorrect: false,
                    decoration: InputDecoration(
                      labelText: l10n.onboardingRelayToken,
                      suffixIcon: IconButton(
                        tooltip: l10n.relayAdminGenerateToken,
                        onPressed: _generateToken,
                        icon: const Icon(Icons.autorenew_rounded),
                      ),
                    ),
                  ),
                  const SizedBox(height: 16),
                  FilledButton(
                    onPressed: _loading ? null : _registerUser,
                    child: Text(l10n.relayAdminRegister),
                  ),
                ],
              ),
            ),
          ],
        ),
      ],
    );
  }
}
