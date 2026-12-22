/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/status_avatar.dart';
import 'profile_screen.dart';

/// Blocked accounts, muted accounts and blocked servers, each with the button
/// that takes the choice back.
class ModerationSettingsScreen extends StatefulWidget {
  const ModerationSettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<ModerationSettingsScreen> createState() =>
      _ModerationSettingsScreenState();
}

class _ModerationSettingsScreenState extends State<ModerationSettingsScreen> {
  final _store = ModerationStore.instance;
  bool _loading = false;
  String? _error;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    if (widget.appState.isRunning) _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      await _adoptConfigLists();
      await _store.load(_api);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  /// Older versions kept the blocks in the configuration file. The core keeps
  /// them now, where the menus of posts and profiles can change them.
  Future<void> _adoptConfigLists() async {
    final config = widget.appState.config!;
    if (config.blockedActors.isEmpty && config.blockedDomains.isEmpty) return;
    for (final actor in config.blockedActors) {
      await _api.setBlocked(ModerationStore.normalize(actor), true);
    }
    for (final domain in config.blockedDomains) {
      await _api.setDomainBlocked(domain, true);
    }
    await widget.appState.replaceConfig(
        config.copyWith(blockedActors: const [], blockedDomains: const []));
  }

  Future<void> _run(Future<void> Function() change) async {
    try {
      await change();
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.err('$e'))));
    }
  }

  Future<void> _addServer() async {
    final domain = await showDialog<String>(
      context: context,
      builder: (_) => const _AddServerDialog(),
    );
    if (domain == null || domain.trim().isEmpty) return;
    await _run(() => _store.setDomainBlocked(_api, domain.trim(), true));
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final running = widget.appState.isRunning;
    return Scaffold(
      appBar: AppBar(title: Text(l.moderationTitle)),
      body: !running
          ? EmptyState(
              icon: Icons.cloud_off_rounded,
              title: l.moderationCoreStopped,
            )
          : ListenableBuilder(
              listenable: _store,
              builder: (context, _) => RefreshIndicator(
                onRefresh: _load,
                child: Center(
                  child: SizedBox(
                    width: UiTokens.contentMaxWidth,
                    child: ListView(
                      padding: EdgeInsets.fromLTRB(20, 12, 20,
                          24 + MediaQuery.paddingOf(context).bottom),
                      children: [
                        if (_loading) const LinearProgressIndicator(),
                        if (_error != null)
                          NetworkErrorCard(
                              message: _error, onRetry: _load, compact: true),
                        Padding(
                          padding: const EdgeInsets.fromLTRB(4, 8, 4, 0),
                          child: Text(l.moderationIntro,
                              style: TextStyle(
                                  color: Theme.of(context)
                                      .colorScheme
                                      .onSurfaceVariant)),
                        ),
                        _section(l.moderationBlockedAccounts),
                        _accounts(
                          _store.blocked,
                          empty: l.moderationNoBlockedAccounts,
                          action: l.accountUnblockAction,
                          onRemove: (actor) =>
                              _store.setBlocked(_api, actor, false),
                        ),
                        _section(l.moderationMutedAccounts),
                        _accounts(
                          _store.muted,
                          empty: l.moderationNoMutedAccounts,
                          action: l.accountUnmuteAction,
                          onRemove: (actor) =>
                              _store.setMuted(_api, actor, false),
                        ),
                        _section(l.moderationBlockedServers),
                        _servers(),
                      ],
                    ),
                  ),
                ),
              ),
            ),
    );
  }

  Widget _section(String title) => Padding(
        padding: const EdgeInsets.fromLTRB(4, 22, 4, 8),
        child: Text(
          title.toUpperCase(),
          style: Theme.of(context).textTheme.labelSmall?.copyWith(
                letterSpacing: 1.1,
                fontWeight: FontWeight.w800,
                color: Theme.of(context).colorScheme.onSurfaceVariant,
              ),
        ),
      );

  Widget _empty(String text) => Padding(
        padding: const EdgeInsets.all(16),
        child: Text(text,
            style: TextStyle(
                color: Theme.of(context).colorScheme.onSurfaceVariant)),
      );

  Widget _accounts(
    List<String> actors, {
    required String empty,
    required String action,
    required Future<void> Function(String actor) onRemove,
  }) =>
      GlassPanel(
        padding: EdgeInsets.zero,
        child: actors.isEmpty
            ? _empty(empty)
            : Column(
                children: [
                  for (final actor in actors)
                    _AccountRow(
                      key: ValueKey(actor),
                      actor: actor,
                      action: action,
                      onAction: () => _run(() => onRemove(actor)),
                      onOpen: () =>
                          Navigator.of(context).push(MaterialPageRoute<void>(
                        builder: (_) => ProfileScreen(
                            appState: widget.appState, actorUrl: actor),
                      )),
                    ),
                ],
              ),
      );

  Widget _servers() => GlassPanel(
        padding: EdgeInsets.zero,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (_store.domains.isEmpty)
              _empty(context.l10n.moderationNoBlockedServers),
            for (final domain in _store.domains)
              ListTile(
                leading: const Icon(Icons.dns_outlined),
                title: Text(domain),
                trailing: OutlinedButton(
                  onPressed: () =>
                      _run(() => _store.setDomainBlocked(_api, domain, false)),
                  child: Text(context.l10n.accountUnblockAction),
                ),
              ),
            const Divider(height: 1),
            ListTile(
              leading: const Icon(Icons.add_rounded),
              title: Text(context.l10n.moderationAddServer),
              onTap: _addServer,
            ),
          ],
        ),
      );
}

class _AccountRow extends StatefulWidget {
  const _AccountRow({
    super.key,
    required this.actor,
    required this.action,
    required this.onAction,
    required this.onOpen,
  });

  final String actor;
  final String action;
  final VoidCallback onAction;
  final VoidCallback onOpen;

  @override
  State<_AccountRow> createState() => _AccountRowState();
}

class _AccountRowState extends State<_AccountRow> {
  ActorProfile? _profile;

  @override
  void initState() {
    super.initState();
    ActorRepository.instance.getActor(widget.actor).then((profile) {
      if (mounted) setState(() => _profile = profile);
    }).catchError((Object _) {});
  }

  @override
  Widget build(BuildContext context) {
    final uri = Uri.tryParse(widget.actor);
    final user = uri == null || uri.pathSegments.isEmpty
        ? widget.actor
        : uri.pathSegments.last;
    final handle = uri == null || uri.host.isEmpty
        ? widget.actor
        : '@${user.replaceFirst('@', '')}@${uri.host}';
    return ListTile(
      leading: StatusAvatar(imageUrl: _profile?.iconUrl ?? '', size: 40),
      title: Text(_profile?.displayName ?? user,
          maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: Text(handle, maxLines: 1, overflow: TextOverflow.ellipsis),
      onTap: widget.onOpen,
      trailing: OutlinedButton(
        onPressed: widget.onAction,
        child: Text(widget.action),
      ),
    );
  }
}

class _AddServerDialog extends StatefulWidget {
  const _AddServerDialog();

  @override
  State<_AddServerDialog> createState() => _AddServerDialogState();
}

class _AddServerDialogState extends State<_AddServerDialog> {
  final _domain = TextEditingController();

  @override
  void dispose() {
    _domain.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    void submit() => Navigator.of(context).pop(_domain.text);
    return AlertDialog(
      title: Text(l.moderationAddServer),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(l.moderationAddServerHint),
          const SizedBox(height: 14),
          TextField(
            controller: _domain,
            autofocus: true,
            keyboardType: TextInputType.url,
            autocorrect: false,
            decoration: InputDecoration(hintText: l.moderationServerField),
            onSubmitted: (_) => submit(),
          ),
        ],
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.cancel)),
        FilledButton(onPressed: submit, child: Text(l.accountBlockAction)),
      ],
    );
  }
}
