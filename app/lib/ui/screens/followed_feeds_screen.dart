/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../../state/followed_feeds.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/followed_feeds_actions.dart';
import '../widgets/network_error_card.dart';
import '../widgets/settings_group.dart';
import '../widgets/status_avatar.dart';
import 'profile_screen.dart';
import 'search_screen.dart';

/// Followed hashtags and lists: follow, create, rename and delete them.
class FollowedFeedsScreen extends StatefulWidget {
  const FollowedFeedsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<FollowedFeedsScreen> createState() => _FollowedFeedsScreenState();
}

class _FollowedFeedsScreenState extends State<FollowedFeedsScreen> {
  final _store = FollowedFeeds.instance;
  final _tag = TextEditingController();
  String? _error;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    if (widget.appState.isRunning) _load();
  }

  @override
  void dispose() {
    _tag.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      await _store.load(_api);
      if (mounted) setState(() => _error = null);
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  Future<void> _followTyped() async {
    final typed = _tag.text;
    if (typed.trim().isEmpty) return;
    await setTagFollowed(context, widget.appState, typed, true);
    if (mounted && _store.follows(typed)) _tag.clear();
  }

  Future<void> _rename(ActorList list) async {
    final title = await askListName(context, initial: list.title);
    if (title == null || title == list.title || !mounted) return;
    await runFeedsChange(
        context, () => _store.renameList(_api, list.id, title));
  }

  Future<void> _delete(ActorList list) async {
    final l = context.l10n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.feedsListDeleteTitle(list.title)),
        content: Text(l.feedsListDeleteBody),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: MenuRow(
                  icon: Icons.delete_outline_rounded,
                  label: l.feedsListDelete,
                  danger: true)),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    await runFeedsChange(context, () => _store.deleteList(_api, list.id));
  }

  void _open(ActorList list) => Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) =>
              ActorListScreen(appState: widget.appState, listId: list.id),
        ),
      );

  Future<void> _create() async {
    final id = await createListFlow(context, widget.appState);
    if (id == null || !mounted) return;
    // A new list is empty: go straight to where people are added.
    final list = _store.lists.where((list) => list.id == id).firstOrNull;
    if (list != null) _open(list);
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    Widget empty(String text) => Padding(
          padding: const EdgeInsets.all(16),
          child: Text(text, style: TextStyle(color: muted)),
        );
    return Scaffold(
      appBar: AppBar(title: Text(l.feedsTitle)),
      body: !widget.appState.isRunning
          ? EmptyState(
              icon: Icons.cloud_off_rounded, title: l.moderationCoreStopped)
          : ListenableBuilder(
              listenable: _store,
              builder: (context, _) => RefreshIndicator(
                onRefresh: _load,
                child: SettingsPage(
                  children: [
                    if (_error != null)
                      NetworkErrorCard(
                          message: _error, onRetry: _load, compact: true),
                    Padding(
                      padding: const EdgeInsets.fromLTRB(16, 4, 16, 20),
                      child: Text(l.feedsIntro, style: TextStyle(color: muted)),
                    ),
                    SettingsGroup(
                      title: l.feedsListsTitle,
                      children: [
                        if (_store.lists.isEmpty) empty(l.feedsListsEmpty),
                        for (final list in _store.lists)
                          ListTile(
                            key: ValueKey(list.id),
                            leading:
                                Icon(Icons.people_alt_outlined, color: muted),
                            title: Text(list.title,
                                maxLines: 1, overflow: TextOverflow.ellipsis),
                            subtitle: Text(l.feedsListMembers(list.members)),
                            onTap: () => _open(list),
                            trailing: PopupMenuButton<VoidCallback>(
                              tooltip: l.noteMoreActions,
                              icon: const Icon(Icons.more_horiz_rounded),
                              onSelected: (action) => action(),
                              itemBuilder: (context) => [
                                PopupMenuItem(
                                  value: () => _rename(list),
                                  child: MenuRow(
                                      icon: Icons.edit_outlined,
                                      label: l.feedsListRename),
                                ),
                                PopupMenuItem(
                                  value: () => _delete(list),
                                  child: MenuRow(
                                      icon: Icons.delete_outline_rounded,
                                      label: l.feedsListDelete,
                                      danger: true),
                                ),
                              ],
                            ),
                          ),
                        SettingsRow(
                          icon: Icons.add_rounded,
                          title: l.feedsListNew,
                          onTap: _create,
                        ),
                      ],
                    ),
                    SettingsGroup(
                      title: l.feedsTagsTitle,
                      children: [
                        Padding(
                          padding: const EdgeInsets.fromLTRB(16, 12, 12, 8),
                          child: Row(
                            children: [
                              Expanded(
                                child: TextField(
                                  controller: _tag,
                                  autocorrect: false,
                                  textInputAction: TextInputAction.done,
                                  decoration: InputDecoration(
                                    hintText: l.feedsTagField,
                                    prefixIcon: const Icon(Icons.tag_rounded),
                                    isDense: true,
                                  ),
                                  onSubmitted: (_) => _followTyped(),
                                ),
                              ),
                              const SizedBox(width: 8),
                              FilledButton.tonal(
                                onPressed: _followTyped,
                                child: Text(l.feedsTagFollow),
                              ),
                            ],
                          ),
                        ),
                        if (_store.tags.isEmpty) empty(l.feedsTagsEmpty),
                        for (final tag in _store.tags)
                          ListTile(
                            key: ValueKey(tag),
                            leading: Icon(Icons.tag_rounded, color: muted),
                            title: Text(tag,
                                maxLines: 1, overflow: TextOverflow.ellipsis),
                            onTap: () => Navigator.of(context).push(
                              MaterialPageRoute<void>(
                                builder: (_) => SearchScreen(
                                  appState: widget.appState,
                                  initialQuery: '#$tag',
                                ),
                              ),
                            ),
                            trailing: OutlinedButton(
                              onPressed: () => setTagFollowed(
                                  context, widget.appState, tag, false),
                              child: Text(l.feedsTagUnfollow),
                            ),
                          ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
    );
  }
}

/// The people of a list: add them by name or address, or take them out.
class ActorListScreen extends StatefulWidget {
  const ActorListScreen(
      {super.key, required this.appState, required this.listId});

  final AppState appState;
  final String listId;

  @override
  State<ActorListScreen> createState() => _ActorListScreenState();
}

class _ActorListScreenState extends State<ActorListScreen> {
  final _store = FollowedFeeds.instance;
  final _search = TextEditingController();
  Timer? _debounce;
  List<String>? _members;
  List<ActorProfile> _found = const [];
  bool _searching = false;
  String? _error;

  /// Answers of a search the user has already replaced are dropped.
  int _searchGeneration = 0;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  String get _query => _search.text.trim();

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _search.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final members = await _api.fetchListMembers(widget.listId);
      if (mounted) {
        setState(() {
          _members = members;
          _error = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  void _onSearchChanged(String _) {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 350), _runSearch);
    setState(() {});
  }

  Future<void> _runSearch() async {
    final query = _query;
    final generation = ++_searchGeneration;
    if (query.isEmpty) {
      setState(() {
        _found = const [];
        _searching = false;
      });
      return;
    }
    setState(() => _searching = true);
    final found = <String, ActorProfile>{};
    void add(ActorProfile? profile) {
      if (profile != null) found.putIfAbsent(profile.id, () => profile);
    }

    try {
      // An address names one account: ask for it before the index.
      if (query.contains('@') || query.startsWith('http')) {
        try {
          add(await ActorRepository.instance
              .getActor(await _api.resolveActorInput(query)));
        } catch (_) {}
      }
      final resp = await _api.searchUsers(query: query, consistency: 'best');
      final items = resp['items'];
      if (items is List) {
        for (final item in items.whereType<Map>()) {
          add(ActorProfile.tryParse(item.cast<String, dynamic>()));
        }
      }
      ActorRepository.instance.searchCached(query).forEach(add);
    } catch (_) {
      // What was found before the failure is still worth showing.
    }
    if (!mounted || generation != _searchGeneration) return;
    final self = _selfActor;
    setState(() {
      _found = found.values.where((p) => p.id != self).toList();
      _searching = false;
    });
  }

  String get _selfActor {
    final cfg = widget.appState.config!;
    final base = cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    return '$base/users/${cfg.username}';
  }

  static String _normalize(String actor) =>
      actor.trim().replaceFirst(RegExp(r'/+$'), '');

  bool _isMember(String actor) =>
      _members?.contains(_normalize(actor)) ?? false;

  Future<void> _set(String actor, bool member) async {
    final id = _normalize(actor);
    final done = await runFeedsChange(
        context, () => _store.setListMember(_api, widget.listId, id, member));
    if (!done || !mounted) return;
    setState(() => _members = [
          if (member) id,
          for (final a in _members ?? const <String>[])
            if (a != id) a,
        ]);
  }

  void _openProfile(String actor) => Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) =>
              ProfileScreen(appState: widget.appState, actorUrl: actor),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return ListenableBuilder(
      listenable: _store,
      builder: (context, _) {
        final list =
            _store.lists.where((l) => l.id == widget.listId).firstOrNull;
        final members = _members;
        final searching = _query.isNotEmpty;
        return Scaffold(
          appBar: AppBar(title: Text(list?.title ?? l.feedsListPeople)),
          body: SettingsPage(
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(0, 0, 0, 16),
                child: TextField(
                  controller: _search,
                  autocorrect: false,
                  textInputAction: TextInputAction.search,
                  decoration: InputDecoration(
                    hintText: l.feedsListSearch,
                    prefixIcon: const Icon(Icons.person_add_alt_1_outlined),
                    suffixIcon: searching
                        ? IconButton(
                            tooltip: l.searchClear,
                            onPressed: () {
                              _search.clear();
                              _runSearch();
                            },
                            icon: const Icon(Icons.close_rounded),
                          )
                        : null,
                  ),
                  onChanged: _onSearchChanged,
                  onSubmitted: (_) => _runSearch(),
                ),
              ),
              if (_error != null)
                NetworkErrorCard(
                    message: _error, onRetry: _load, compact: true),
              if (searching)
                SettingsGroup(
                  children: [
                    if (_searching && _found.isEmpty)
                      const Padding(
                        padding: EdgeInsets.all(20),
                        child: Center(child: CircularProgressIndicator()),
                      )
                    else if (_found.isEmpty)
                      Padding(
                        padding: const EdgeInsets.all(16),
                        child: Text(l.feedsListNoResults),
                      ),
                    for (final profile in _found)
                      _PersonRow(
                        key: ValueKey('found-${profile.id}'),
                        actor: profile.id,
                        profile: profile,
                        member: _isMember(profile.id),
                        onOpen: () => _openProfile(profile.id),
                        onChanged: (member) => _set(profile.id, member),
                      ),
                  ],
                )
              else if (members == null)
                const Padding(
                  padding: EdgeInsets.all(32),
                  child: Center(child: CircularProgressIndicator()),
                )
              else if (members.isEmpty)
                EmptyState(
                  icon: Icons.people_alt_outlined,
                  title: l.feedsListNoMembers,
                  message: l.feedsListNoMembersHint,
                )
              else
                SettingsGroup(
                  title: l.feedsListMembers(members.length),
                  children: [
                    for (final actor in members)
                      _PersonRow(
                        key: ValueKey(actor),
                        actor: actor,
                        member: true,
                        onOpen: () => _openProfile(actor),
                        onChanged: (member) => _set(actor, member),
                      ),
                  ],
                ),
            ],
          ),
        );
      },
    );
  }
}

/// An account with the button that adds it to the list or takes it out.
class _PersonRow extends StatefulWidget {
  const _PersonRow({
    super.key,
    required this.actor,
    required this.member,
    required this.onOpen,
    required this.onChanged,
    this.profile,
  });

  final String actor;
  final ActorProfile? profile;
  final bool member;
  final VoidCallback onOpen;
  final ValueChanged<bool> onChanged;

  @override
  State<_PersonRow> createState() => _PersonRowState();
}

class _PersonRowState extends State<_PersonRow> {
  late ActorProfile? _profile = widget.profile;

  @override
  void initState() {
    super.initState();
    if (_profile != null) return;
    ActorRepository.instance.getActor(widget.actor).then((profile) {
      if (mounted) setState(() => _profile = profile);
    }).catchError((Object _) {});
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final uri = Uri.tryParse(widget.actor);
    final user = _profile?.preferredUsername.isNotEmpty == true
        ? _profile!.preferredUsername
        : (uri == null || uri.pathSegments.isEmpty
            ? widget.actor
            : uri.pathSegments.last.replaceFirst('@', ''));
    final handle =
        uri == null || uri.host.isEmpty ? widget.actor : '@$user@${uri.host}';
    final name = _profile?.displayName.trim() ?? '';
    return ListTile(
      leading: StatusAvatar(imageUrl: _profile?.iconUrl ?? '', size: 40),
      title: Text(name.isEmpty ? user : name,
          maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: Text(handle, maxLines: 1, overflow: TextOverflow.ellipsis),
      onTap: widget.onOpen,
      trailing: widget.member
          ? OutlinedButton(
              onPressed: () => widget.onChanged(false),
              child: Text(l.feedsListRemove),
            )
          : FilledButton.tonal(
              onPressed: () => widget.onChanged(true),
              child: Text(l.feedsListAdd),
            ),
    );
  }
}
