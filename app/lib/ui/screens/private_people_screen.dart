/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/private_post.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/person_tile.dart';
import '../widgets/status_avatar.dart';

String _handle(String actorUrl, ActorProfile? profile) {
  final uri = Uri.tryParse(actorUrl);
  final user = profile?.preferredUsername ??
      (uri == null || uri.pathSegments.isEmpty ? '' : uri.pathSegments.last);
  return '@$user@${uri?.host ?? ''}';
}

Future<ActorProfile?> _profile(String actorUrl) async {
  try {
    return await ActorRepository.instance.getActor(actorUrl);
  } catch (_) {
    // The address is shown instead of the name.
    return null;
  }
}

Widget _page(Widget child) => Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
        child: child,
      ),
    );

void _snack(BuildContext context, String text) =>
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

/// Chooses people among those who follow this account. A private post reaches
/// only who follows its author, and only who uses Fedi3 can read it: the
/// others are not listed.
class PeoplePickerScreen extends StatefulWidget {
  const PeoplePickerScreen({
    super.key,
    required this.appState,
    required this.title,
    required this.confirm,
    this.exclude = const {},
    this.anyone = false,
  });

  final AppState appState;
  final String title;

  /// Label of the button that confirms the choice.
  final String confirm;

  /// Accounts already in the list.
  final Set<String> exclude;

  /// The field also finds people who do not follow this account.
  final bool anyone;

  @override
  State<PeoplePickerScreen> createState() => _PeoplePickerScreenState();
}

class _PeoplePickerScreenState extends State<PeoplePickerScreen> {
  final _selected = <String>{};
  List<ActorProfile> _people = const [];
  List<ActorProfile> _found = const [];
  Timer? _searchDelay;
  bool _loading = true;
  String? _error;
  String _query = '';

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final base = cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
      final user = Uri.encodeComponent(cfg.username.trim());
      final followers = await ActorRepository.instance
          .fetchCollectionItems('$base/users/$user/followers');
      final profiles = await Future.wait([
        for (final id in followers)
          if (!widget.exclude.contains(id)) _profile(id),
      ]);
      if (!mounted) return;
      setState(() {
        _people = [
          for (final p in profiles)
            if (p != null && p.isFedi3) p,
        ]..sort((a, b) =>
            a.displayName.toLowerCase().compareTo(b.displayName.toLowerCase()));
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = e.toString();
        _loading = false;
      });
    }
  }

  @override
  void dispose() {
    _searchDelay?.cancel();
    super.dispose();
  }

  void _onQuery(String value) {
    setState(() => _query = value);
    _searchDelay?.cancel();
    final query = value.trim();
    if (!widget.anyone || query.length < 2) return;
    _searchDelay = Timer(const Duration(milliseconds: 300), () => _find(query));
  }

  Future<void> _find(String query) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final found = <ActorProfile>[];
    try {
      final resp = await api.searchUsers(
          query: query, source: 'all', consistency: 'best', limit: 20);
      for (final item
          in (resp['items'] as List? ?? const []).whereType<Map>()) {
        final profile = ActorProfile.tryParse(item.cast<String, dynamic>());
        if (profile != null && profile.isFedi3) found.add(profile);
      }
    } catch (_) {
      // A full address is still looked up.
    }
    if (found.isEmpty &&
        RegExp(r'^(https?://|@?[^@\s]+@\S+\.)').hasMatch(query)) {
      try {
        final profile = await _profile(await api.resolveActorInput(query));
        if (profile != null && profile.isFedi3) found.add(profile);
      } catch (_) {
        // Nobody has that address.
      }
    }
    if (mounted && query == _query.trim()) setState(() => _found = found);
  }

  /// Somebody found by searching stays in the list once chosen.
  void _pick(ActorProfile person, bool on) => setState(() {
        if (!on) {
          _selected.remove(person.id);
          return;
        }
        _selected.add(person.id);
        if (!_people.any((p) => p.id == person.id)) {
          _people = [person, ..._people];
        }
      });

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final query = _query.trim().toLowerCase();
    final known = {for (final p in _people) p.id, ...widget.exclude};
    final shown = [
      for (final p in _people)
        if (query.isEmpty ||
            p.displayName.toLowerCase().contains(query) ||
            p.preferredUsername.toLowerCase().contains(query))
          p,
      if (query.isNotEmpty)
        for (final p in _found)
          if (!known.contains(p.id)) p,
    ];
    Widget body;
    if (_loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_error != null && _people.isEmpty && !widget.anyone) {
      body = Padding(
        padding: const EdgeInsets.all(16),
        child: NetworkErrorCard(message: _error!, onRetry: _load),
      );
    } else if (_people.isEmpty && !widget.anyone) {
      body = EmptyState(
        icon: Icons.people_outline_rounded,
        title: l.privatePickEmpty,
        message: l.privatePickEmptyHint,
      );
    } else {
      body = Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
            child: TextField(
              decoration: InputDecoration(
                hintText:
                    widget.anyone ? l.groupAddSearch : l.privatePickSearch,
                prefixIcon: const Icon(Icons.search_rounded),
                isDense: true,
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(UiTokens.radiusInput),
                ),
              ),
              onChanged: _onQuery,
            ),
          ),
          if (!widget.anyone)
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 4, 20, 4),
              child: Text(
                l.privatePickHint,
                style: TextStyle(
                    color: Theme.of(context).colorScheme.onSurfaceVariant,
                    fontSize: UiTokens.textMeta),
              ),
            ),
          Expanded(
            child: shown.isEmpty
                ? Center(child: Text(query.isEmpty ? '' : l.groupAddNobody))
                : ListView.builder(
                    padding: const EdgeInsets.fromLTRB(8, 0, 8, 16),
                    itemCount: shown.length,
                    itemBuilder: (context, index) {
                      final p = shown[index];
                      return CheckboxListTile(
                        value: _selected.contains(p.id),
                        onChanged: (on) => _pick(p, on == true),
                        secondary: StatusAvatar(
                            imageUrl: p.iconUrl,
                            size: 38,
                            showStatus: true,
                            statusKey: p.statusKey),
                        title: Text(p.displayName,
                            maxLines: 1, overflow: TextOverflow.ellipsis),
                        subtitle: Text(_handle(p.id, p),
                            maxLines: 1, overflow: TextOverflow.ellipsis),
                      );
                    },
                  ),
          ),
          SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      l.chatNewSelectedCount(_selected.length),
                      style: TextStyle(
                          color:
                              Theme.of(context).colorScheme.onSurfaceVariant),
                    ),
                  ),
                  FilledButton(
                    onPressed: _selected.isEmpty
                        ? null
                        : () => Navigator.of(context).pop(_selected.toList()),
                    child: Text(widget.confirm),
                  ),
                ],
              ),
            ),
          ),
        ],
      );
    }
    return Scaffold(
      appBar: AppBar(title: Text(widget.title)),
      body: _page(body),
    );
  }
}

/// The friends of this account: who reads the posts written "for friends".
/// Nobody else sees the list, not even the friends.
class FriendsScreen extends StatefulWidget {
  const FriendsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<FriendsScreen> createState() => _FriendsScreenState();
}

class _FriendsScreenState extends State<FriendsScreen> {
  FriendsList? _list;
  String? _error;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _run((api) => api.fetchFriends());
  }

  Future<void> _run(Future<FriendsList> Function(CoreApi api) action) async {
    final cfg = widget.appState.config;
    if (cfg == null || _busy) return;
    setState(() => _busy = true);
    try {
      final list = await action(CoreApi(config: cfg));
      if (!mounted) return;
      setState(() {
        _list = list;
        _error = null;
      });
      if (list.unreachable.isNotEmpty) {
        _snack(context,
            context.l10n.privateFriendsUnreachable(list.unreachable.length));
      }
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
      if (_list != null) _snack(context, context.l10n.composeErrGeneric('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _add() async {
    final l = context.l10n;
    final picked = await Navigator.of(context).push(
      MaterialPageRoute<List<String>>(
        builder: (_) => PeoplePickerScreen(
          appState: widget.appState,
          title: l.privateFriendsAdd,
          confirm: l.privateFriendsAdd,
          exclude: {...?_list?.friends},
        ),
      ),
    );
    if (picked == null || picked.isEmpty) return;
    await _run((api) => api.updateFriends(add: picked));
  }

  Future<void> _leave(String actor) async {
    await _run((api) async {
      await api.leaveFriendsOf(actor);
      return api.fetchFriends();
    });
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final list = _list;
    Widget body;
    if (list == null) {
      body = _error == null
          ? const Center(child: CircularProgressIndicator())
          : Padding(
              padding: const EdgeInsets.all(16),
              child: NetworkErrorCard(
                  message: _error!,
                  onRetry: () => _run((api) => api.fetchFriends())),
            );
    } else {
      Widget section(String title) => Padding(
            padding: const EdgeInsets.fromLTRB(16, 20, 16, 4),
            child: Text(title,
                style: Theme.of(context).textTheme.labelLarge?.copyWith(
                    color: scheme.onSurfaceVariant,
                    fontWeight: FontWeight.w700)),
          );
      body = ListView(
        padding: const EdgeInsets.only(bottom: 96),
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 16, 16, 0),
            child: Text(l.privateFriendsExplain,
                style: TextStyle(color: scheme.onSurfaceVariant)),
          ),
          section(l.privateFriendsCount(list.friends.length)),
          if (list.friends.isEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 16, 0),
              child: Text(l.privateFriendsEmpty),
            ),
          for (final actor in list.friends)
            PersonTile(
              appState: widget.appState,
              actorUrl: actor,
              trailing: IconButton(
                tooltip: l.privateFriendsRemove,
                icon: const Icon(Icons.person_remove_outlined),
                onPressed: _busy
                    ? null
                    : () => _run((api) => api.updateFriends(remove: [actor])),
              ),
            ),
          if (list.friendOf.isNotEmpty) ...[
            section(l.privateFriendOf),
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 4),
              child: Text(l.privateFriendOfHint,
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textMeta)),
            ),
            for (final actor in list.friendOf)
              PersonTile(
                appState: widget.appState,
                actorUrl: actor,
                trailing: TextButton(
                  onPressed: _busy ? null : () => _leave(actor),
                  child: Text(l.privateFriendOfLeave),
                ),
              ),
          ],
        ],
      );
    }
    return Scaffold(
      appBar: AppBar(
        title: Text(l.privateFriendsTitle),
        bottom: _busy && list != null
            ? const PreferredSize(
                preferredSize: Size.fromHeight(2),
                child: LinearProgressIndicator(minHeight: 2))
            : null,
      ),
      floatingActionButton: list == null
          ? null
          : FloatingActionButton.extended(
              onPressed: _busy ? null : _add,
              icon: const Icon(Icons.person_add_alt_1_rounded),
              label: Text(l.privateFriendsAdd),
            ),
      body: _page(body),
    );
  }
}

/// The members of a community. Everybody invites and leaves; its creator and
/// the admins remove people, as in a chat group.
class CommunityMembersScreen extends StatefulWidget {
  const CommunityMembersScreen({
    super.key,
    required this.appState,
    required this.community,
  });

  final AppState appState;
  final Community community;

  @override
  State<CommunityMembersScreen> createState() => _CommunityMembersScreenState();
}

class _CommunityMembersScreenState extends State<CommunityMembersScreen> {
  /// Actor and role, oldest member first.
  List<(String, String)>? _members;
  String? _error;
  bool _busy = false;

  String get _me {
    final cfg = widget.appState.config!;
    final base = cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    return '$base/users/${cfg.username.trim()}';
  }

  @override
  void initState() {
    super.initState();
    _run((_) async {});
  }

  /// Runs [change], then reads the members again.
  Future<void> _run(Future<void> Function(CoreApi api) change) async {
    final cfg = widget.appState.config;
    if (cfg == null || _busy) return;
    setState(() => _busy = true);
    final api = CoreApi(config: cfg);
    try {
      await change(api);
      final resp =
          await api.fetchChatMembers(threadId: widget.community.threadId);
      if (!mounted) return;
      setState(() {
        _members = [
          if (resp['items'] case final List items)
            for (final item in items.whereType<Map>())
              (
                item['actor_id']?.toString() ?? '',
                item['role']?.toString() ?? 'member'
              ),
        ];
        _error = null;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
      if (_members != null) {
        _snack(context, context.l10n.composeErrGeneric('$e'));
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _invite() async {
    final l = context.l10n;
    final picked = await Navigator.of(context).push(
      MaterialPageRoute<List<String>>(
        builder: (_) => PeoplePickerScreen(
          appState: widget.appState,
          title: l.privateCommunityInvite,
          confirm: l.privateCommunityInvite,
          exclude: {...?_members?.map((member) => member.$1)},
        ),
      ),
    );
    if (picked == null || picked.isEmpty) return;
    await _run((api) => api.updateChatThreadMembers(
        threadId: widget.community.threadId, add: picked));
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final members = _members;
    final me = _me;
    final mayRemove = members != null &&
        members.any((m) => m.$1 == me && (m.$2 == 'owner' || m.$2 == 'admin'));
    Widget body;
    if (members == null) {
      body = _error == null
          ? const Center(child: CircularProgressIndicator())
          : Padding(
              padding: const EdgeInsets.all(16),
              child: NetworkErrorCard(
                  message: _error!, onRetry: () => _run((_) async {})),
            );
    } else {
      body = ListView(
        padding: const EdgeInsets.only(top: 8, bottom: 96),
        children: [
          for (final (actor, role) in members)
            PersonTile(
              appState: widget.appState,
              actorUrl: actor,
              subtitle: role == 'owner' ? l.privateCommunityOwner : null,
              trailing: mayRemove && actor != me && role != 'owner'
                  ? IconButton(
                      tooltip: l.privateCommunityRemove,
                      icon: const Icon(Icons.person_remove_outlined),
                      onPressed: _busy
                          ? null
                          : () => _run((api) => api.updateChatThreadMembers(
                              threadId: widget.community.threadId,
                              remove: [actor])),
                    )
                  : null,
            ),
        ],
      );
    }
    return Scaffold(
      appBar: AppBar(title: Text(l.chatMembers)),
      floatingActionButton: members == null
          ? null
          : FloatingActionButton.extended(
              onPressed: _busy ? null : _invite,
              icon: const Icon(Icons.person_add_alt_1_rounded),
              label: Text(l.privateCommunityInvite),
            ),
      body: _page(body),
    );
  }
}
