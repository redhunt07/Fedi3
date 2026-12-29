/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../../state/followed_feeds.dart';
import '../../state/search_history_store.dart';
import '../utils/post_layout.dart';
import '../utils/reselect.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/followed_feeds_actions.dart';
import '../widgets/network_error_card.dart';
import '../widgets/note_card.dart';
import '../widgets/search_filters.dart';
import '../widgets/skeleton.dart';
import '../widgets/status_avatar.dart';
import 'profile_screen.dart';
import 'starter_packs_screen.dart';

enum SearchTab { posts, users, hashtags }

class SearchScreen extends StatefulWidget {
  const SearchScreen(
      {super.key,
      required this.appState,
      this.initialQuery,
      this.initialTab = SearchTab.posts});

  final AppState appState;
  final String? initialQuery;
  final SearchTab initialTab;

  @override
  State<SearchScreen> createState() => _SearchScreenState();
}

class _SearchScreenState extends State<SearchScreen>
    with SingleTickerProviderStateMixin, ReselectAware {
  late final TextEditingController _searchCtrl;
  late final TabController _tabs;
  Timer? _debounce;

  String _query = '';
  SearchTab _activeTab = SearchTab.posts;
  final _filters = ValueNotifier(const SearchFilters());

  /// The device has answered and the relay has not yet.
  bool _networkLoading = false;

  /// The last answer holds only the posts of this device.
  bool _networkDown = false;
  bool _loading = false;
  String? _error;
  List<_SearchNoteItem> _noteItems = const [];
  List<_SearchUserItem> _userItems = const [];
  List<_HashtagItem> _tagItems = const [];
  String? _notesNext;
  String? _usersNext;
  bool _notesLoadingMore = false;
  bool _usersLoadingMore = false;
  List<String> _history = const [];
  int _searchGen = 0;
  List<_HashtagItem> _trending = const [];
  bool _trendingAsked = false;
  final _focus = FocusNode();

  /// The button of the section pressed again is ready to type.
  @override
  void onReselect() => _focus.requestFocus();

  @override
  void initState() {
    super.initState();
    _query = widget.initialQuery?.trim() ?? '';
    _activeTab = widget.initialTab;
    _searchCtrl = TextEditingController(text: _query);
    _tabs = TabController(
        length: 3, vsync: this, initialIndex: _tabIndex(_activeTab));
    _searchCtrl.addListener(_onQueryChanged);
    _filters.addListener(_onFiltersChanged);
    _tabs.addListener(() {
      if (!_tabs.indexIsChanging) {
        _activeTab = _tabFromIndex(_tabs.index);
        _runSearch();
      }
    });
    _loadHistory();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _runSearch();
    });
    widget.appState.addListener(_onAppState);
    _onAppState();
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _searchCtrl.removeListener(_onQueryChanged);
    _searchCtrl.dispose();
    _tabs.dispose();
    _filters.dispose();
    _focus.dispose();
    widget.appState.removeListener(_onAppState);
    super.dispose();
  }

  int _tabIndex(SearchTab tab) {
    switch (tab) {
      case SearchTab.posts:
        return 0;
      case SearchTab.users:
        return 1;
      case SearchTab.hashtags:
        return 2;
    }
  }

  SearchTab _tabFromIndex(int idx) {
    switch (idx) {
      case 1:
        return SearchTab.users;
      case 2:
        return SearchTab.hashtags;
      default:
        return SearchTab.posts;
    }
  }

  void _onQueryChanged() {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 300), () {
      final next = _searchCtrl.text.trim();
      if (next == _query) return;
      _query = next;
      _runSearch();
    });
  }

  /// The chips change at once, the search waits for the end of the typing.
  void _onFiltersChanged() {
    setState(() {});
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 300), _runSearch);
  }

  /// The core can start after this page.
  void _onAppState() {
    if (_trendingAsked || !widget.appState.isRunning) return;
    _trendingAsked = true;
    unawaited(_loadTrending());
  }

  Future<void> _loadTrending() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final resp = await CoreApi(config: cfg).fetchTrendingHashtags(limit: 12);
      if (mounted) setState(() => _trending = _parseTags(resp['items']));
    } catch (_) {
      // The page is useful without them.
    }
  }

  static List<_HashtagItem> _parseTags(Object? raw) => [
        if (raw is List)
          for (final item in raw.whereType<Map>())
            if ((item['name']?.toString().trim() ?? '').isNotEmpty)
              _HashtagItem(item['name'].toString().trim(),
                  (item['count'] as num?)?.toInt() ?? 0),
      ];

  Future<void> _loadHistory() async {
    final items = await SearchHistoryStore.read();
    if (!mounted) return;
    setState(() => _history = items);
  }

  Future<void> _rememberQuery() async {
    final q = _searchCtrl.text.trim();
    if (q.isEmpty) return;
    await SearchHistoryStore.add(q);
    await _loadHistory();
  }

  /// The account of the filters is enough to search: its posts, newest first.
  bool get _hasSearch => _query.isNotEmpty || _filters.value.from.isNotEmpty;

  Future<void> _runSearch({bool reset = true}) async {
    if (!mounted) return;
    final gen = ++_searchGen;
    if (!_hasSearch) {
      // The page to discover is shown instead of the results.
      setState(() {
        _loading = false;
        _networkLoading = false;
        _error = null;
      });
      return;
    }
    setState(() {
      _loading = true;
      _networkLoading = false;
      _error = null;
      if (reset) {
        _notesNext = null;
        _usersNext = null;
      }
    });
    try {
      switch (_activeTab) {
        case SearchTab.posts:
          await _searchNotes(reset: reset, gen: gen);
          break;
        case SearchTab.users:
          await _searchUsers(reset: reset, gen: gen);
          break;
        case SearchTab.hashtags:
          await _searchTags(gen: gen);
          break;
      }
    } catch (e) {
      if (mounted && gen == _searchGen) {
        setState(() => _error = e.toString());
      }
    } finally {
      if (mounted && gen == _searchGen) {
        setState(() => _loading = false);
      }
    }
  }

  Future<void> _searchNotes({bool reset = true, int? gen}) async {
    final searchGen = gen ?? _searchGen;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final filters = _filters.value;
    // The core reads the filters as words of the search.
    final typed = [_query, filters.operators(DateTime.now())]
        .where((part) => part.isNotEmpty)
        .join(' ');
    final onlyTag = RegExp(r'^#[^\s#]+$').hasMatch(typed);
    final cursor = reset ? null : _notesNext;
    Future<Map<String, dynamic>> ask(String source) => api.searchNotes(
          query: onlyTag ? '' : typed,
          tag: onlyTag ? typed.substring(1) : '',
          cursor: cursor,
          source: source,
          // Interactive search must also show available local/relay results while
          // the relay is still indexing. Strict full coverage is an API opt-in.
          consistency: 'best',
        );
    final before = reset ? const <_SearchNoteItem>[] : _noteItems;
    bool current() => mounted && searchGen == _searchGen;
    void show(Map<String, dynamic> resp, {required bool complete}) {
      if (!current()) return;
      final items = List.of(before);
      final raw = resp['items'];
      if (raw is List) {
        for (final it in raw) {
          if (it is! Map) continue;
          final map = it.cast<String, dynamic>();
          final noteItem = TimelineItem.tryFromActivity(map);
          if (noteItem != null) {
            items.add(_SearchNoteItem(noteItem, map));
          }
        }
      }
      final next = resp['next'];
      setState(() {
        _noteItems = items;
        _notesNext =
            complete && next is String && next.trim().isNotEmpty ? next : null;
        _networkDown = complete && resp['network'] == 'unavailable';
      });
    }

    if (!reset || filters.scope != SearchScope.network) {
      show(await ask(filters.scope.source), complete: true);
      return;
    }
    // What is on this device is shown at once, the rest of the network follows.
    show(await ask(SearchScope.device.source), complete: false);
    if (!current()) return;
    setState(() {
      _loading = false;
      _networkLoading = true;
    });
    try {
      show(await ask(SearchScope.network.source), complete: true);
    } catch (_) {
      if (current()) setState(() => _networkDown = true);
    } finally {
      if (current()) setState(() => _networkLoading = false);
    }
  }

  Future<void> _searchUsers({bool reset = true, int? gen}) async {
    final searchGen = gen ?? _searchGen;
    if (_query.isEmpty) {
      if (mounted && searchGen == _searchGen) {
        setState(() => _userItems = const []);
      }
      return;
    }
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final resp = await api.searchUsers(
      query: _query,
      cursor: reset ? null : _usersNext,
      source: _filters.value.scope.source,
      // Interactive search must also show available local/relay results while
      // the relay is still indexing. Strict full coverage is an API opt-in.
      consistency: 'best',
    );
    final list = reset ? <_SearchUserItem>[] : List.of(_userItems);
    final raw = resp['items'];
    if (raw is List) {
      for (final it in raw) {
        if (it is! Map) continue;
        final map = it.cast<String, dynamic>();
        final profile = ActorProfile.tryParse(map);
        if (profile != null) {
          list.add(_SearchUserItem(profile, map));
        }
      }
    }
    if (_looksLikeHandleOrUrl(_query)) {
      try {
        final url = await api.resolveActorInput(_query);
        final actor = await ActorRepository.instance.getActor(url);
        if (actor != null && list.every((p) => p.profile.id != actor.id)) {
          list.insert(0, _SearchUserItem(actor, const {}));
        }
      } catch (_) {}
    } else {
      // The core user index only knows activity objects, so merge actors already
      // seen by the client and fall back to the local follow graph.
      for (final actor in ActorRepository.instance.searchCached(_query)) {
        if (list.every((p) => p.profile.id != actor.id)) {
          list.add(_SearchUserItem(actor, const {}));
        }
      }
      if (list.isEmpty) {
        try {
          await _searchRelations(cfg, list);
        } catch (_) {}
      }
    }
    final next = resp['next'];
    if (mounted && searchGen == _searchGen) {
      setState(() {
        _userItems = list;
        _usersNext = next is String && next.trim().isNotEmpty ? next : null;
      });
    }
  }

  /// Looks for matching actors in the local followers/following collections when
  /// the core index has no user documents.
  Future<void> _searchRelations(
      CoreConfig cfg, List<_SearchUserItem> list) async {
    final base =
        '${cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username.trim()}';
    final needle = _query.toLowerCase();
    for (final kind in const ['followers', 'following']) {
      final ids =
          await ActorRepository.instance.fetchCollectionItems('$base/$kind');
      for (final id in ids) {
        final profile = await ActorRepository.instance.getActor(id);
        if (profile == null) continue;
        final hay =
            '${profile.preferredUsername} ${profile.displayName} ${profile.id} ${profile.url}'
                .toLowerCase();
        if (!hay.contains(needle)) continue;
        if (list.every((p) => p.profile.id != profile.id)) {
          list.add(_SearchUserItem(profile, const {}));
        }
      }
    }
  }

  Future<void> _searchTags({int? gen}) async {
    final searchGen = gen ?? _searchGen;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final resp = await api.searchHashtags(
      query: _query,
      source: _filters.value.scope.source,
      consistency: 'best',
    );
    final list = _parseTags(resp['items']);
    if (mounted && searchGen == _searchGen) {
      setState(() => _tagItems = list);
    }
  }

  bool _looksLikeHandleOrUrl(String input) {
    final v = input.trim();
    return v.contains('@') ||
        v.startsWith('http://') ||
        v.startsWith('https://');
  }

  void _openProfile(ActorProfile profile) {
    Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) =>
            ProfileScreen(appState: widget.appState, actorUrl: profile.id),
      ),
    );
  }

  void _openHashtag(String tag) {
    final next = tag.trim().replaceFirst(RegExp(r'^#+'), '');
    if (next.isEmpty) return;
    _tabs.animateTo(_tabIndex(SearchTab.posts));
    _searchCtrl.text = '#$next';
    _query = _searchCtrl.text.trim();
    _runSearch();
  }

  Widget _buildQueryHeader(BuildContext context) {
    if (_query.isEmpty) return const SizedBox.shrink();
    final tag = _query.startsWith('#') ? normalizeTag(_query) : null;
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
      child: Row(
        children: [
          Expanded(
            child: RichText(
              text: TextSpan(
                style: DefaultTextStyle.of(context).style.copyWith(
                    color:
                        Theme.of(context).colorScheme.onSurface.withAlpha(180)),
                children: [
                  TextSpan(text: '${context.l10n.searchShowingFor} '),
                  TextSpan(
                    text: _query,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.primary,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (tag != null) _followTagButton(context, tag),
        ],
      ),
    );
  }

  /// Follows the hashtag that was searched: it gets its own tab in the Home.
  Widget _followTagButton(BuildContext context, String tag) {
    const compact = ButtonStyle(visualDensity: VisualDensity.compact);
    return ListenableBuilder(
      listenable: FollowedFeeds.instance,
      builder: (context, _) {
        final l = context.l10n;
        final followed = FollowedFeeds.instance.follows(tag);
        void toggle() =>
            setTagFollowed(context, widget.appState, tag, !followed);
        return followed
            ? OutlinedButton.icon(
                style: compact,
                onPressed: toggle,
                icon: const Icon(Icons.check_rounded, size: 18),
                label: Text(l.feedsTagFollowing),
              )
            : FilledButton.tonalIcon(
                style: compact,
                onPressed: toggle,
                icon: const Icon(Icons.tag_rounded, size: 18),
                label: Text(l.feedsTagFollow),
              );
      },
    );
  }

  TextSpan _highlightQuery(BuildContext context, String text,
      {TextStyle? base}) {
    final q = _query.trim();
    if (q.isEmpty) return TextSpan(text: text, style: base);
    final lower = text.toLowerCase();
    final idx = lower.indexOf(q.toLowerCase());
    if (idx < 0) return TextSpan(text: text, style: base);
    return TextSpan(
      style: base,
      children: [
        TextSpan(text: text.substring(0, idx)),
        TextSpan(
          text: text.substring(idx, idx + q.length),
          style: TextStyle(
              color: Theme.of(context).colorScheme.primary,
              fontWeight: FontWeight.w700),
        ),
        TextSpan(text: text.substring(idx + q.length)),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(
        title: Text(context.l10n.searchTitle),
      ),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
            child: TextField(
              controller: _searchCtrl,
              focusNode: _focus,
              decoration: InputDecoration(
                hintText: context.l10n.searchHint,
                prefixIcon: const Icon(Icons.search_rounded),
                suffixIcon: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    ValueListenableBuilder(
                      valueListenable: _searchCtrl,
                      builder: (context, value, _) => value.text.isEmpty
                          ? const SizedBox.shrink()
                          : IconButton(
                              tooltip: context.l10n.searchClear,
                              onPressed: () {
                                _searchCtrl.clear();
                                _query = '';
                                _runSearch();
                                _focus.requestFocus();
                              },
                              icon: const Icon(Icons.close_rounded),
                            ),
                    ),
                    _filtersButton(context),
                  ],
                ),
              ),
              textInputAction: TextInputAction.search,
              onSubmitted: (_) {
                _rememberQuery();
                _runSearch();
              },
            ),
          ),
          ActiveSearchFilters(filters: _filters),
          if (!_hasSearch)
            Expanded(child: _discover(context))
          else ...[
            TabBar(
              controller: _tabs,
              tabs: [
                Tab(text: context.l10n.searchTabPosts),
                Tab(text: context.l10n.searchTabUsers),
                Tab(text: context.l10n.searchTabHashtags),
              ],
            ),
            // The posts of this device are already there: the network is on its way.
            SizedBox(
              height: 2,
              child: _networkLoading
                  ? const LinearProgressIndicator(minHeight: 2)
                  : null,
            ),
            Expanded(
              child: _loading
                  ? SingleChildScrollView(
                      physics: const NeverScrollableScrollPhysics(),
                      child: _activeTab == SearchTab.posts
                          ? Skeleton.posts()
                          : Skeleton.rows(avatar: 44),
                    )
                  : _error != null
                      ? Padding(
                          padding: const EdgeInsets.all(16),
                          child: NetworkErrorCard(
                            message: _error,
                            onRetry: _runSearch,
                          ),
                        )
                      : TabBarView(
                          controller: _tabs,
                          children: [
                            _buildNotes(context),
                            _buildUsers(context),
                            _buildHashtags(context),
                          ],
                        ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _filtersButton(BuildContext context) {
    return IconButton(
      tooltip: context.l10n.timelineFiltersTitle,
      onPressed: () => showSearchFilters(context, filters: _filters),
      icon: Icon(
        Icons.tune_rounded,
        color: _filters.value.isActive
            ? Theme.of(context).colorScheme.primary
            : null,
      ),
    );
  }

  /// Said above the posts when the relay did not answer: they are not all there.
  Widget _networkNotice(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 0),
      child: Row(
        children: [
          Icon(Icons.cloud_off_rounded,
              size: 18, color: scheme.onSurfaceVariant),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              context.l10n.searchNetworkUnavailable,
              style: Theme.of(context)
                  .textTheme
                  .bodySmall
                  ?.copyWith(color: scheme.onSurfaceVariant),
            ),
          ),
        ],
      ),
    );
  }

  /// Before anything is typed: what was searched, what people talk about and
  /// who to follow.
  Widget _discover(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    Widget header(String title, [Widget? action]) => Padding(
          padding: const EdgeInsets.fromLTRB(16, 14, 8, 4),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 40),
            child: Row(
              children: [
                Expanded(
                  child: Text(title,
                      style: const TextStyle(
                          fontSize: 17, fontWeight: FontWeight.w700)),
                ),
                if (action != null) action,
              ],
            ),
          ),
        );
    return ListView(
      keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
      padding: const EdgeInsets.only(bottom: 24),
      children: [
        if (_history.isNotEmpty) ...[
          header(
            context.l10n.searchRecent,
            TextButton(
              onPressed: () async {
                await SearchHistoryStore.clear();
                await _loadHistory();
              },
              child: Text(context.l10n.searchClearHistory),
            ),
          ),
          for (final query in _history.take(6))
            ListTile(
              leading: const Icon(Icons.history_rounded),
              title: Text(query, maxLines: 1, overflow: TextOverflow.ellipsis),
              onTap: () {
                _searchCtrl.text = query;
                _query = query;
                _runSearch();
              },
            ),
        ],
        if (_trending.isNotEmpty) ...[
          header(context.l10n.trendingTitle),
          for (final (index, tag) in _trending.take(10).indexed)
            ListTile(
              leading: SizedBox(
                width: 24,
                child: Text('${index + 1}',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                        fontSize: 16,
                        fontWeight: FontWeight.w700,
                        color: scheme.onSurfaceVariant)),
              ),
              title: Text('#${tag.name.replaceFirst(RegExp(r'^#+'), '')}',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(fontWeight: FontWeight.w600)),
              subtitle: Text(context.l10n.searchTagCount(tag.count)),
              onTap: () => _openHashtag(tag.name),
            ),
        ],
        header(context.l10n.starterTitle),
        ListTile(
          leading: CircleAvatar(
            backgroundColor: scheme.primary.withAlpha(36),
            child: Icon(Icons.group_add_outlined, color: scheme.primary),
          ),
          title: Text(context.l10n.starterTileHint),
          trailing: const Icon(Icons.chevron_right_rounded),
          onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
              builder: (_) => StarterPacksScreen(appState: widget.appState))),
        ),
      ],
    );
  }

  Widget _buildNotes(BuildContext context) {
    if (_noteItems.isEmpty) {
      // While the network is still answering, nothing found here says little.
      if (_networkLoading) return const SizedBox.shrink();
      final empty = EmptyState(
        icon: Icons.search_off_rounded,
        title: context.l10n.searchNoResults,
        message: _networkDown
            ? context.l10n.searchNetworkUnavailable
            : context.l10n.searchNoResultsHint,
      );
      // A hashtag nobody used yet can be followed all the same.
      if (!_query.startsWith('#')) return empty;
      return Column(
        children: [_buildQueryHeader(context), Expanded(child: empty)],
      );
    }
    final edge = postsEdgeToEdge(context);
    return ListView.builder(
      padding: EdgeInsets.symmetric(horizontal: edge ? 0 : 12, vertical: 12),
      itemCount: _noteItems.length + (_notesNext != null ? 1 : 0) + 1,
      itemBuilder: (context, index) {
        if (index == 0) {
          return _networkDown
              ? _networkNotice(context)
              : _buildQueryHeader(context);
        }
        final adjusted = index - 1;
        if (adjusted >= _noteItems.length) {
          return Center(
            child: TextButton(
              onPressed: _notesLoadingMore
                  ? null
                  : () async {
                      setState(() => _notesLoadingMore = true);
                      await _searchNotes(reset: false);
                      if (mounted) setState(() => _notesLoadingMore = false);
                    },
              child: Text(context.l10n.listLoadMore),
            ),
          );
        }
        final item = _noteItems[adjusted];
        return Padding(
          padding: EdgeInsets.only(bottom: edge ? 0 : 10),
          child: NoteCard(
            appState: widget.appState,
            item: item.item,
            rawActivity: item.raw,
          ),
        );
      },
    );
  }

  Widget _buildUsers(BuildContext context) {
    if (_userItems.isEmpty) {
      return EmptyState(
        icon: Icons.search_off_rounded,
        title: context.l10n.searchNoResults,
      );
    }
    return ListView.separated(
      padding: const EdgeInsets.all(12),
      itemCount: _userItems.length + (_usersNext != null ? 1 : 0) + 1,
      separatorBuilder: (_, __) => const SizedBox(height: 8),
      itemBuilder: (context, index) {
        if (index == 0) {
          return _buildQueryHeader(context);
        }
        final adjusted = index - 1;
        if (adjusted >= _userItems.length) {
          return Center(
            child: TextButton(
              onPressed: _usersLoadingMore
                  ? null
                  : () async {
                      setState(() => _usersLoadingMore = true);
                      await _searchUsers(reset: false);
                      if (mounted) setState(() => _usersLoadingMore = false);
                    },
              child: Text(context.l10n.listLoadMore),
            ),
          );
        }
        final user = _userItems[adjusted];
        return ListTile(
          onTap: () => _openProfile(user.profile),
          leading: StatusAvatar(
            imageUrl: user.profile.iconUrl,
            size: 40,
            showStatus: true,
            statusKey: user.profile.statusKey,
          ),
          title: RichText(
            text: _highlightQuery(context, user.profile.displayName,
                base: Theme.of(context).textTheme.titleMedium),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          subtitle: RichText(
            text: _highlightQuery(
                context,
                user.profile.preferredUsername.isNotEmpty
                    ? user.profile.preferredUsername
                    : user.profile.id,
                base: Theme.of(context).textTheme.bodySmall),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          trailing: const Icon(Icons.chevron_right),
        );
      },
    );
  }

  Widget _buildHashtags(BuildContext context) {
    if (_tagItems.isEmpty) {
      return EmptyState(
        icon: Icons.search_off_rounded,
        title: context.l10n.searchNoResults,
      );
    }
    return ListView.separated(
      padding: const EdgeInsets.all(12),
      itemCount: _tagItems.length + 1,
      separatorBuilder: (_, __) => const SizedBox(height: 8),
      itemBuilder: (context, index) {
        if (index == 0) {
          return _buildQueryHeader(context);
        }
        final tag = _tagItems[index - 1];
        return ListTile(
          onTap: () => _openHashtag(tag.name),
          title: RichText(
            text: _highlightQuery(
              context,
              '#${tag.name.trim().replaceFirst(RegExp(r'^#+'), '')}',
            ),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
          subtitle: Text(context.l10n.searchTagCount(tag.count)),
          trailing: const Icon(Icons.chevron_right),
        );
      },
    );
  }
}

class _SearchNoteItem {
  _SearchNoteItem(this.item, this.raw);

  final TimelineItem item;
  final Map<String, dynamic> raw;
}

class _SearchUserItem {
  _SearchUserItem(this.profile, this.raw);

  final ActorProfile profile;
  final Map<String, dynamic> raw;
}

class _HashtagItem {
  _HashtagItem(this.name, this.count);

  final String name;
  final int count;
}
