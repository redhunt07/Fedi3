/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'follow_import_screen.dart';
import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/invite_link.dart';
import '../../services/starter_pack_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/settings_group.dart';

/// Suggests accounts to follow: who sent the invitation, people on the same
/// relay and the starter packs. Nothing is followed until the user confirms.
class StarterPacksScreen extends StatefulWidget {
  const StarterPacksScreen({super.key, required this.appState, this.inviter});

  final AppState appState;

  /// Who invited this new account; selected from the start.
  final InviteLink? inviter;

  @override
  State<StarterPacksScreen> createState() => _StarterPacksScreenState();
}

class _StarterPacksScreenState extends State<StarterPacksScreen> {
  List<StarterPack> _packs = const [];
  List<String> _relayPeople = const [];
  bool _loading = true;
  bool _following = false;
  String? _error;
  final Set<String> _selected = {};
  final Set<String> _followed = {};

  String? get _inviterAccount => widget.inviter?.handle.substring(1);

  @override
  void initState() {
    super.initState();
    final inviter = _inviterAccount;
    if (inviter != null) _selected.add(inviter);
    unawaited(_load());
  }

  Future<void> _load() async {
    final config = widget.appState.config;
    final packs = StarterPackService.load()
        .catchError((Object _) => const <StarterPack>[]);
    final people = config == null
        ? Future.value(const <String>[])
        : StarterPackService.relayPeople(config);
    final loadedPacks = await packs;
    final loadedPeople = await people;
    if (!mounted) return;
    setState(() {
      _packs = loadedPacks;
      _relayPeople =
          loadedPeople.where((account) => account != _inviterAccount).toList();
      _loading = false;
    });
  }

  Future<void> _follow() async {
    final config = widget.appState.config;
    if (config == null) return;
    setState(() {
      _following = true;
      _error = null;
    });
    final api = CoreApi(config: config);
    final pending = _selected.toList();
    final failed = <String>[];
    Future<void> worker() async {
      while (pending.isNotEmpty) {
        final account = pending.removeAt(0);
        // The inviter's address is known: no WebFinger lookup is needed.
        final target =
            account == _inviterAccount ? widget.inviter!.actorUrl : '@$account';
        try {
          await api.follow(target);
          _followed.add(account);
          _selected.remove(account);
        } catch (_) {
          failed.add(account);
        }
      }
    }

    await Future.wait(List.generate(3, (_) => worker()));
    if (!mounted) return;
    if (failed.isEmpty) {
      final messenger = ScaffoldMessenger.of(context);
      final done = context.l10n.starterFollowed(_followed.length);
      Navigator.of(context).pop();
      messenger.showSnackBar(SnackBar(content: Text(done)));
      return;
    }
    setState(() {
      _following = false;
      _error = context.l10n
          .starterFollowFailed(failed.map((account) => '@$account').join(', '));
    });
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final language = Localizations.localeOf(context).languageCode;
    final inviter = _inviterAccount;
    return Scaffold(
      appBar: AppBar(title: Text(l10n.starterTitle)),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: ListView(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            children: [
              Text(l10n.starterHint,
                  style: TextStyle(color: scheme.onSurfaceVariant)),
              const SizedBox(height: 16),
              // Who arrives from another server already knows whom to follow.
              SettingsGroup(
                children: [
                  SettingsRow(
                    icon: Icons.playlist_add_rounded,
                    title: l10n.followImportTitle,
                    subtitle: l10n.followImportTileHint,
                    onTap: _following
                        ? null
                        : () => Navigator.of(context).push(
                            MaterialPageRoute<void>(
                                builder: (_) => FollowImportScreen(
                                    appState: widget.appState))),
                  ),
                ],
              ),
              if (inviter != null) _group(l10n.starterInvitedBy, '', [inviter]),
              if (_loading)
                const Padding(
                  padding: EdgeInsets.all(24),
                  child: Center(child: CircularProgressIndicator()),
                ),
              if (_relayPeople.isNotEmpty)
                _group(l10n.starterRelayPeople, l10n.starterRelayPeopleHint,
                    _relayPeople),
              for (final pack in _packs)
                _group(pack.title(language), pack.description(language),
                    pack.accounts),
            ],
          ),
        ),
      ),
      bottomNavigationBar: SafeArea(
        child: Align(
            heightFactor: 1,
            child: Container(
              constraints:
                  const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (_error != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 8),
                      child:
                          Text(_error!, style: TextStyle(color: scheme.error)),
                    ),
                  Row(
                    children: [
                      TextButton(
                        onPressed: _following
                            ? null
                            : () => Navigator.of(context).pop(),
                        child: Text(l10n.starterSkip),
                      ),
                      const SizedBox(width: 12),
                      Expanded(
                        child: FilledButton(
                          onPressed:
                              _following || _selected.isEmpty ? null : _follow,
                          child: _following
                              ? const SizedBox(
                                  width: 18,
                                  height: 18,
                                  child:
                                      CircularProgressIndicator(strokeWidth: 2),
                                )
                              : Text(l10n.starterFollow(_selected.length)),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            )),
      ),
    );
  }

  Widget _group(String title, String description, List<String> accounts) {
    final l10n = context.l10n;
    final open =
        accounts.where((account) => !_followed.contains(account)).toList();
    final allSelected = open.isNotEmpty && open.every(_selected.contains);
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: GlassPanel(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Expanded(
                  child: Text(title,
                      style: Theme.of(context).textTheme.titleMedium),
                ),
                if (accounts.length > 1)
                  TextButton(
                    onPressed: _following || open.isEmpty
                        ? null
                        : () => setState(() => allSelected
                            ? _selected.removeAll(open)
                            : _selected.addAll(open)),
                    child: Text(allSelected
                        ? l10n.starterSelectNone
                        : l10n.starterSelectAll),
                  ),
              ],
            ),
            if (description.isNotEmpty)
              Text(
                description,
                style: TextStyle(
                    color: Theme.of(context).colorScheme.onSurfaceVariant),
              ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final account in accounts)
                  FilterChip(
                    label: Text('@$account', overflow: TextOverflow.ellipsis),
                    selected: _selected.contains(account) ||
                        _followed.contains(account),
                    onSelected: _following || _followed.contains(account)
                        ? null
                        : (value) => setState(() => value
                            ? _selected.add(account)
                            : _selected.remove(account)),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
