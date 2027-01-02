import '../../services/app_activity.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show setEquals;
import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/note_models.dart';
import '../../model/ui_prefs.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../state/post_updates.dart';
import '../../state/followed_feeds.dart';
import '../../state/news_store.dart';
import '../widgets/news/news_feed_view.dart';
import 'followed_feeds_screen.dart';
import 'news_screen.dart';
import 'search_screen.dart';
import 'starter_packs_screen.dart';
import 'story_viewer_screen.dart';
import '../widgets/private_entry_button.dart';
import '../widgets/catch_up_card.dart';
import '../widgets/create_sheet.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/feed_filters.dart';
import '../widgets/feed_tabs_bar.dart';
import '../widgets/network_error_card.dart';
import '../widgets/skeleton.dart';
import '../widgets/status_avatar.dart';
import '../widgets/timeline_activity_card.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../utils/reselect.dart';
import '../utils/visible_polling.dart';

class TimelinesScreen extends StatefulWidget {
  const TimelinesScreen(
      {super.key, required this.appState, this.onOpenNotifications});

  final AppState appState;

  /// Opens the notifications (the heart on the phone layout).
  final VoidCallback? onOpenNotifications;

  @override
  State<TimelinesScreen> createState() => _TimelinesScreenState();
}

class _TimelinesScreenState extends State<TimelinesScreen> with ReselectAware {
  // The source is the one chosen last, also by another account or before a restart.
  late final ValueNotifier<FeedFilters> _filters = ValueNotifier<FeedFilters>(
      FeedFilters(
          source:
              FeedSource.values.asNameMap()[widget.appState.prefs.feedSource] ??
                  FeedSource.all))
    ..addListener(_rememberSource);

  void _rememberSource() {
    final source = _filters.value.source.name;
    if (source != widget.appState.prefs.feedSource) {
      widget.appState
          .updatePrefs((prefs) => prefs.copyWith(feedSource: source));
    }
  }

  /// One list per source, so changing source starts from a clean state.
  final Map<FeedSource, GlobalKey<_TimelineListState>> _listKeys = {
    for (final source in FeedSource.values) source: GlobalKey(),
  };

  /// One list per hashtag or list tab, by the key of the tab.
  final Map<String, GlobalKey<_TimelineListState>> _tabKeys = {};
  final _feeds = FollowedFeeds.instance;

  /// The tab on screen. A tab that was removed falls back to the Home.
  FeedTab _tab = const HomeTab();
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  CoreConfig? _streamConfig;
  bool _syncing = false;

  /// Bumped after creating something, so the stories tray reloads.
  int _storiesGeneration = 0;

  final _newsKey = GlobalKey<NewsFeedViewState>();

  /// Phones read the news in a tab beside the Home; wide windows have a
  /// section for them.
  bool get _newsInTabs =>
      MediaQuery.sizeOf(context).width < UiTokens.desktopBreakpoint;

  /// The Home, the news where they are a tab, then lists and hashtags.
  List<FeedTab> get _tabs {
    final tabs = _feeds.tabs;
    if (!_newsInTabs) return tabs;
    return [
      const HomeTab(),
      const NewsTab(),
      ...tabs.where((tab) => tab is! HomeTab),
    ];
  }

  FeedTab get _currentTab => _tabs.firstWhere((tab) => tab.key == _tab.key,
      orElse: () => const HomeTab());

  _TimelineListState? get _list => switch (_currentTab) {
        HomeTab() => _listKeys[_filters.value.source]?.currentState,
        NewsTab() => null,
        final tab => _tabKeys[tab.key]?.currentState,
      };

  void _scrollToTop() {
    if (_currentTab is NewsTab) {
      _newsKey.currentState?.scrollToTop();
    } else {
      _list?.scrollToTop();
    }
  }

  /// Best-effort: without an answer the tabs stay as they were.
  Future<void> _loadFeeds(CoreConfig cfg) async {
    try {
      await _feeds.load(CoreApi(config: cfg));
    } catch (_) {}
  }

  void _selectTab(FeedTab tab) {
    if (tab.key == _currentTab.key) return _scrollToTop();
    setState(() => _tab = tab);
  }

  void _openFeeds() => Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (_) => FollowedFeedsScreen(appState: widget.appState),
        ),
      );

  @override
  void onReselect() => _scrollToTop();

  Future<void> _create() async {
    final kind = await showCreateSheet(context, widget.appState);
    if (!mounted || kind == null) return;
    setState(() => _storiesGeneration++);
  }

  /// Pulls what the fediverse servers published while the app was offline.
  Future<void> _sync(CoreApi api) async {
    if (_syncing) return;
    setState(() => _syncing = true);
    try {
      await api.triggerLegacySync(pages: 10, itemsPerActor: 400);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
      }
    }
    if (!mounted) return;
    setState(() => _syncing = false);
    await _list?._refresh();
  }

  @override
  void dispose() {
    _streamDebounce?.cancel();
    _streamRetry?.cancel();
    _streamSub?.cancel();
    _filters.dispose();
    super.dispose();
  }

  /// Create on the left, the name in the middle, filters and activity on the
  /// right. On wide windows the bar lines up with the post column.
  Widget _header(BuildContext context, CoreApi api,
      {required bool isWide, required FeedTab tab}) {
    final l = context.l10n;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6),
          child: NavigationToolbar(
            leading: Center(
              widthFactor: 1,
              child: IconButton(
                tooltip: l.createTitle,
                onPressed: _create,
                icon: const Icon(Icons.add_rounded, size: 30),
              ),
            ),
            middle: Tooltip(
              message: l.feedBackToTop,
              child: InkWell(
                borderRadius: BorderRadius.circular(UiTokens.radiusSm),
                onTap: _scrollToTop,
                child: Padding(
                  padding:
                      const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                  child: Text(
                    l.appTitle,
                    style: Theme.of(context).textTheme.headlineSmall?.copyWith(
                          fontWeight: FontWeight.w700,
                          letterSpacing: -0.8,
                        ),
                  ),
                ),
              ),
            ),
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (isWide) ...[
                  IconButton(
                    tooltip: l.searchTitle,
                    onPressed: () => Navigator.of(context).push(
                      MaterialPageRoute<void>(
                        builder: (_) => SearchScreen(appState: widget.appState),
                      ),
                    ),
                    icon: const Icon(Icons.search_rounded, size: 26),
                  ),
                  IconButton(
                    tooltip: l.timelineRefreshHint,
                    onPressed: widget.appState.isRunning && !_syncing
                        ? () => _sync(api)
                        : null,
                    icon: _syncing
                        ? const SizedBox(
                            width: 18,
                            height: 18,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.refresh_rounded, size: 26),
                  ),
                ],
                PrivateEntryButton(appState: widget.appState),
                if (tab case ListTab(:final list))
                  IconButton(
                    tooltip: l.feedsListPeople,
                    onPressed: () => Navigator.of(context).push(
                      MaterialPageRoute<void>(
                        builder: (_) => ActorListScreen(
                            appState: widget.appState, listId: list.id),
                      ),
                    ),
                    icon: const Icon(Icons.group_add_outlined, size: 26),
                  ),
                if (tab is HomeTab)
                  IconButton(
                    tooltip: l.timelineFiltersTooltip,
                    onPressed: () => showFeedFilters(
                      context,
                      filters: _filters,
                      order: widget.appState.prefs.feedOrder,
                      onOrder: (order) => widget.appState.updatePrefs(
                          (prefs) => prefs.copyWith(feedOrder: order)),
                      onSync: widget.appState.isRunning && !_syncing
                          ? () => _sync(api)
                          : null,
                      onFeeds: _openFeeds,
                    ),
                    icon: Badge(
                      isLabelVisible: _filters.value.isActive,
                      smallSize: 9,
                      backgroundColor: Theme.of(context).colorScheme.primary,
                      child: const Icon(Icons.tune_rounded, size: 26),
                    ),
                  ),
                if (!isWide && widget.onOpenNotifications != null)
                  IconButton(
                    tooltip: l.navNotifications,
                    onPressed: widget.onOpenNotifications,
                    icon: ListenableBuilder(
                      listenable: widget.appState.unreadChanges,
                      builder: (context, child) {
                        final unread = widget.appState.unreadNotifications;
                        return Badge(
                          isLabelVisible: unread > 0,
                          label: Text(unread > 99 ? '99+' : '$unread'),
                          child: child,
                        );
                      },
                      child:
                          const Icon(Icons.favorite_border_rounded, size: 28),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(
          [widget.appState, _filters, _feeds, NewsStore.instance]),
      builder: (context, _) {
        final cfg = widget.appState.config!;
        final api = CoreApi(config: cfg);
        _ensureStream(cfg);
        final isWide =
            MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint;
        final filters = _filters.value;
        final top = MediaQuery.paddingOf(context).top;
        final tab = _currentTab;
        final showTabs = !_feeds.isEmpty || _newsInTabs;
        final barHeight = kToolbarHeight + (showTabs ? FeedTabsBar.height : 0);
        final progress = _syncing && !isWide;
        // Out of the way while reading, back at the first move up.
        final appBar = SliverAppBar(
          automaticallyImplyLeading: false,
          backgroundColor: postBackground(context),
          titleSpacing: 0,
          floating: true,
          snap: true,
          title: SizedBox(
            height: kToolbarHeight,
            child: _header(context, api, isWide: isWide, tab: tab),
          ),
          bottom: showTabs || progress
              ? PreferredSize(
                  preferredSize: Size.fromHeight(
                      (showTabs ? FeedTabsBar.height : 0) + (progress ? 2 : 0)),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (showTabs)
                        FeedTabsBar(
                          tabs: _tabs,
                          selected: tab,
                          newsUnread: NewsStore.instance.unread,
                          onSelect: _selectTab,
                          onManage: tab is NewsTab
                              ? () => openNewsSources(context, widget.appState)
                              : _openFeeds,
                        ),
                      if (progress) const LinearProgressIndicator(minHeight: 2),
                    ],
                  ),
                )
              : null,
        );
        final l = context.l10n;
        final list = switch (tab) {
          HomeTab() => _TimelineList(
              key: _listKeys[filters.source],
              appState: widget.appState,
              api: api,
              timeline: filters.source.timeline,
              order: widget.appState.prefs.feedOrder,
              content: filters.content,
              onRefresh: () => setState(() => _storiesGeneration++),
              appBar: appBar,
              barHeight: barHeight,
              header: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  StoriesBar(
                    key: ValueKey('stories-$_storiesGeneration'),
                    appState: widget.appState,
                  ),
                  CatchUpCard(appState: widget.appState),
                  ActiveFeedFilters(filters: _filters),
                  if (isWide && filters.source == FeedSource.discover)
                    Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 16),
                      child: _ExploreHeader(appState: widget.appState),
                    ),
                ],
              ),
            ),
          NewsTab() => NewsFeedView(
              key: _newsKey,
              appState: widget.appState,
              onOpen: (article) =>
                  openNewsArticle(context, widget.appState, article),
              onManage: () => openNewsSources(context, widget.appState),
              appBar: appBar,
              barHeight: barHeight,
            ),
          // Hashtags and lists are read in order of time, whatever the Home uses.
          TagTab(:final tag) => _TimelineList(
              key: _tabKeys.putIfAbsent(tab.key, GlobalKey.new),
              appState: widget.appState,
              api: api,
              timeline: 'tag',
              params: {'tag': tag},
              // The relay is asked when the tab opens and for older posts; what
              // arrives meanwhile is already on this device.
              pollParams: const {'net': '0'},
              order: FeedOrder.recent,
              content: const {},
              onRefresh: () {},
              appBar: appBar,
              barHeight: barHeight,
              header: const SizedBox(height: 4),
              empty: EmptyState(
                icon: Icons.tag_rounded,
                title: l.feedsEmptyTagTitle(tag),
                message: l.feedsEmptyTagHint,
              ),
            ),
          ListTab(list: final actorList) => _TimelineList(
              key: _tabKeys.putIfAbsent(tab.key, GlobalKey.new),
              appState: widget.appState,
              api: api,
              timeline: 'list',
              params: {'id': actorList.id},
              order: FeedOrder.recent,
              content: const {},
              onRefresh: () {},
              appBar: appBar,
              barHeight: barHeight,
              header: const SizedBox(height: 4),
              empty: EmptyState(
                icon: Icons.people_alt_outlined,
                title: actorList.members == 0
                    ? l.feedsListNoMembers
                    : l.feedsEmptyListTitle,
                message: actorList.members == 0
                    ? l.feedsListNoMembersHint
                    : l.feedsEmptyListHint,
                action: actorList.members > 0
                    ? null
                    : FilledButton.icon(
                        onPressed: () => Navigator.of(context).push(
                          MaterialPageRoute<void>(
                            builder: (_) => ActorListScreen(
                                appState: widget.appState,
                                listId: actorList.id),
                          ),
                        ),
                        icon: const Icon(Icons.group_add_outlined),
                        label: Text(l.feedsListPeople),
                      ),
              ),
            ),
        };
        return Scaffold(
          backgroundColor: postBackground(context),
          body: Stack(
            children: [
              list,
              // Posts never run under the clock and the battery.
              if (top > 0)
                Positioned(
                  top: 0,
                  left: 0,
                  right: 0,
                  height: top,
                  child: ColoredBox(color: postBackground(context)),
                ),
            ],
          ),
        );
      },
    );
  }

  void _ensureStream(CoreConfig cfg) {
    final running = widget.appState.isRunning;
    final configChanged = !identical(_streamConfig, cfg);
    if (!running) {
      _streamRetry?.cancel();
      _streamSub?.cancel();
      _streamSub = null;
      _streamConfig = cfg;
      return;
    }
    if (configChanged) {
      _streamSub?.cancel();
      _streamSub = null;
    }
    if (_streamSub != null) return;
    // Every build comes here: a connection that has just failed waits its turn.
    if (!configChanged && (_streamRetry?.isActive ?? false)) return;
    _streamConfig = cfg;
    _streamRetry?.cancel();
    unawaited(_loadFeeds(cfg));
    _streamSub = CoreEventStream(config: cfg).stream().listen((ev) {
      if (!mounted) return;
      // Changed here, or on another device of the account.
      if (ev.kind == 'feeds' || ev.kind == 'account') {
        unawaited(_loadFeeds(cfg));
        return;
      }
      if (ev.kind != 'timeline' && ev.kind != 'inbox' && ev.kind != 'outbox') {
        return;
      }
      _streamDebounce?.cancel();
      _streamDebounce = Timer(const Duration(milliseconds: 250), () {
        _list?.pollNewFromStream();
      });
    }, onError: (_) => _scheduleStreamRetry(), onDone: _scheduleStreamRetry);
  }

  void _scheduleStreamRetry() {
    if (!mounted) return;
    _streamSub?.cancel();
    _streamSub = null;
    if (!widget.appState.isRunning) return;
    _streamRetry?.cancel();
    _streamRetry = Timer(const Duration(seconds: 2), () {
      if (!mounted) return;
      final cfg = widget.appState.config;
      if (cfg == null) return;
      _ensureStream(cfg);
    });
  }
}

class _ExploreHeader extends StatefulWidget {
  const _ExploreHeader({required this.appState});

  final AppState appState;

  @override
  State<_ExploreHeader> createState() => _ExploreHeaderState();
}

class _ExploreHeaderState extends State<_ExploreHeader> with VisiblePolling {
  List<Map<String, dynamic>> _trending = const [];
  List<ActorProfile> _suggested = const [];
  final Set<String> _followed = <String>{};
  bool _loading = true;
  bool _refreshing = false;
  Timer? _suggestionsPoll;

  @override
  void initState() {
    super.initState();
    _load();
    // Trends and suggestions change slowly: refresh every few minutes, and
    // only while the header is on screen.
    _suggestionsPoll = visiblePeriodic(const Duration(minutes: 3), _load);
  }

  @override
  void dispose() {
    _suggestionsPoll?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    if (_refreshing) return;
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) {
      if (mounted) setState(() => _loading = false);
      return;
    }
    final api = CoreApi(config: cfg);
    _refreshing = true;
    try {
      final results = await Future.wait([
        api.fetchTrendingHashtags(limit: 8),
        api.fetchSuggestedActors(limit: 6),
      ]);
      final tags = <Map<String, dynamic>>[];
      final rawTags = results[0]['items'];
      if (rawTags is List) {
        for (final it in rawTags) {
          if (it is Map) tags.add(it.cast<String, dynamic>());
        }
      }
      final actors = <ActorProfile>[];
      final rawActors = results[1]['items'];
      if (rawActors is List) {
        for (final it in rawActors) {
          if (it is! String) continue;
          final profile = await ActorRepository.instance.getActor(it);
          if (profile != null && !_followed.contains(profile.id)) {
            actors.add(profile);
          }
        }
      }
      if (!mounted) return;
      setState(() {
        _trending = tags;
        _suggested = actors;
        _loading = false;
      });
    } catch (_) {
      if (mounted) setState(() => _loading = false);
    } finally {
      _refreshing = false;
    }
  }

  Future<void> _follow(ActorProfile profile) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    try {
      await api.follow(profile.id);
      if (!mounted) return;
      setState(() {
        _followed.add(profile.id);
        _suggested = _suggested.where((p) => p.id != profile.id).toList();
      });
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.notificationsFollowedBack)),
      );
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content:
              Text(context.l10n.notificationsFollowBackFailed(e.toString())),
        ),
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_loading) {
      return const Padding(
        padding: EdgeInsets.only(bottom: 12),
        child: Center(
          child: SizedBox(
            width: 18,
            height: 18,
            child: CircularProgressIndicator(strokeWidth: 2),
          ),
        ),
      );
    }
    if (_trending.isEmpty && _suggested.isEmpty) {
      return const SizedBox.shrink();
    }
    return Padding(
      padding: const EdgeInsets.only(bottom: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (_trending.isNotEmpty)
            Card(
              child: Padding(
                padding: const EdgeInsets.all(UiTokens.padCard),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(Icons.trending_up_rounded,
                            size: 18,
                            color: Theme.of(context).colorScheme.primary),
                        const SizedBox(width: 8),
                        Text(context.l10n.trendingTitle,
                            style:
                                const TextStyle(fontWeight: FontWeight.w800)),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      context.l10n.trendingHint,
                      style: TextStyle(
                        fontSize: UiTokens.textCaption,
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                    ),
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 6,
                      runSpacing: 6,
                      children: [
                        for (final tag in _trending.take(8))
                          Builder(builder: (context) {
                            final name = (tag['name']?.toString() ?? '')
                                .trim()
                                .replaceFirst(RegExp(r'^#+'), '');
                            if (name.isEmpty) return const SizedBox.shrink();
                            return ActionChip(
                              label: Text('#$name',
                                  style: const TextStyle(
                                      fontSize: UiTokens.textCaption)),
                              onPressed: () => Navigator.of(context).push(
                                MaterialPageRoute<void>(
                                  builder: (_) => SearchScreen(
                                    appState: widget.appState,
                                    initialQuery: '#$name',
                                    initialTab: SearchTab.hashtags,
                                  ),
                                ),
                              ),
                            );
                          }),
                      ],
                    ),
                  ],
                ),
              ),
            ),
          if (_suggested.isNotEmpty) ...[
            const SizedBox(height: 10),
            Card(
              child: Padding(
                padding: const EdgeInsets.all(UiTokens.padCard),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      children: [
                        Icon(Icons.people_alt_outlined,
                            size: 18,
                            color: Theme.of(context).colorScheme.primary),
                        const SizedBox(width: 8),
                        Text(context.l10n.suggestedTitle,
                            style:
                                const TextStyle(fontWeight: FontWeight.w800)),
                      ],
                    ),
                    const SizedBox(height: 4),
                    Text(
                      context.l10n.suggestedHint,
                      style: TextStyle(
                        fontSize: UiTokens.textCaption,
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                    ),
                    const SizedBox(height: 10),
                    SizedBox(
                      height: 138,
                      child: ListView.separated(
                        scrollDirection: Axis.horizontal,
                        itemCount: _suggested.length,
                        separatorBuilder: (_, __) => const SizedBox(width: 10),
                        itemBuilder: (context, index) {
                          final profile = _suggested[index];
                          final followed = _followed.contains(profile.id);
                          return Container(
                            width: 168,
                            padding: const EdgeInsets.all(10),
                            decoration: BoxDecoration(
                              color: Theme.of(context)
                                  .colorScheme
                                  .surfaceContainerHighest
                                  .withAlpha(110),
                              borderRadius:
                                  BorderRadius.circular(UiTokens.radiusCardSm),
                              border: Border.all(
                                color: Theme.of(context)
                                    .colorScheme
                                    .outlineVariant,
                              ),
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                StatusAvatar(
                                  imageUrl: profile.iconUrl,
                                  size: 38,
                                  showStatus: true,
                                  statusKey: profile.statusKey,
                                ),
                                const SizedBox(height: 6),
                                Text(
                                  profile.displayName.trim().isEmpty
                                      ? profile.preferredUsername
                                      : profile.displayName,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                      fontWeight: FontWeight.w700,
                                      fontSize: UiTokens.textCaption),
                                ),
                                Text(
                                  '@${profile.preferredUsername}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: UiTokens.textBadge,
                                    color: Theme.of(context)
                                        .colorScheme
                                        .onSurfaceVariant,
                                  ),
                                ),
                                const Spacer(),
                                SizedBox(
                                  width: double.infinity,
                                  child: FilledButton.tonal(
                                    style: FilledButton.styleFrom(
                                      visualDensity: VisualDensity.compact,
                                      padding: const EdgeInsets.symmetric(
                                          horizontal: 8),
                                    ),
                                    onPressed: followed
                                        ? null
                                        : () => _follow(profile),
                                    child: Text(
                                      followed
                                          ? context.l10n.profileFollowing
                                          : context.l10n.settingsFollow,
                                      style: const TextStyle(
                                          fontSize: UiTokens.textCaption),
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

class _TimelineList extends StatefulWidget {
  const _TimelineList({
    super.key,
    required this.appState,
    required this.api,
    required this.timeline,
    required this.order,
    required this.content,
    required this.onRefresh,
    required this.appBar,
    required this.barHeight,
    required this.header,
    this.params = const {},
    this.pollParams = const {},
    this.empty,
  });

  final AppState appState;
  final CoreApi api;

  /// Name of the core timeline (`/_fedi3/timeline/<name>`).
  final String timeline;

  /// Which hashtag or list the timeline is about.
  final Map<String, String> params;

  /// Added to [params] when only looking for new posts.
  final Map<String, String> pollParams;

  /// Height of the bar above the posts, tabs included.
  final double barHeight;

  /// Shown when there is no post, instead of the invitation to follow somebody.
  final Widget? empty;
  final FeedOrder order;
  final Set<FeedContent> content;

  /// Called when the user pulls the feed down.
  final VoidCallback onRefresh;
  final Widget appBar;
  final Widget header;

  @override
  State<_TimelineList> createState() => _TimelineListState();
}

class _TimelineListState extends State<_TimelineList> with VisiblePolling {
  String? _cursor;
  bool _loading = false;
  String? _error;
  final _items = <Map<String, dynamic>>[];
  final _knownIds = <String>{};
  final _pending = <Map<String, dynamic>>[];

  /// Latest arrivals when the highlights were ordered: further down in the list,
  /// maybe not loaded yet, but not new.
  final _ordered = <String>{};

  /// Changes when the list starts again: answers for the previous one are dropped.
  int _generation = 0;
  final _scroll = ScrollController();
  Timer? _poll;
  bool _polling = false;
  StreamSubscription<bool>? _activity;
  Timer? _retry;
  bool _showScrollTop = false;

  /// Pages loaded in a row without filling the screen. A filter that leaves
  /// few posts must not read the whole timeline by itself.
  int _autoPages = 0;
  int get _maxAutoPages => widget.content.isEmpty ? 4 : 20;

  /// Older posts are asked for this many screens before the end.
  static const _loadAhead = 2.5;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;

  @override
  void onVisibleAgain() => _pollNew();

  void scrollToTop() {
    if (!_scroll.hasClients) return;
    if (_pending.isNotEmpty) {
      _applyPending();
      return;
    }
    unawaited(_glideToTop());
  }

  Future<void> _glideToTop() async {
    final view = _scroll.position.viewportDimension;
    // Crossing hundreds of posts would build them all: jump close, then glide.
    if (_scroll.offset > view * 3) _scroll.jumpTo(view * 3);
    await _scroll.animateTo(
      0,
      duration: UiTokens.motionSlow,
      curve: Curves.easeOutCubic,
    );
  }

  void pollNewFromStream() {
    if (!mounted) return;
    if (!widget.appState.isRunning) return;
    _pollNew();
  }

  @override
  void initState() {
    super.initState();
    _refresh();
    // Live updates arrive through the core event stream; this periodic poll is
    // only a safety net, so keep it slow to spare battery and CPU.
    _poll = visiblePeriodic(const Duration(seconds: 20), _pollNew);
    _activity = AppActivity.changes.listen((active) {
      if (active && mounted) _pollNew();
    });
    _scroll.addListener(_onScroll);
    _lastRunning = widget.appState.isRunning;
    _appStateListener = () {
      final running = widget.appState.isRunning;
      if (running && !_lastRunning) {
        if (mounted) _refresh();
      }
      _lastRunning = running;
    };
    widget.appState.addListener(_appStateListener);
  }

  bool get _ranked => widget.order == FeedOrder.highlights;

  @override
  void didUpdateWidget(covariant _TimelineList oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!setEquals(oldWidget.content, widget.content)) {
      // Fewer posts are left, perhaps none: nobody can scroll to ask for more.
      _autoPages = 0;
      WidgetsBinding.instance.addPostFrameCallback((_) => _loadAheadIfNeeded());
    }
    if (oldWidget.order == widget.order) return;
    if (_scroll.hasClients) _scroll.jumpTo(0);
    _items.clear();
    _pending.clear();
    _knownIds.clear();
    _cursor = null;
    _loading = false;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(_refresh());
    });
  }

  @override
  void dispose() {
    _poll?.cancel();
    _activity?.cancel();
    _retry?.cancel();
    widget.appState.removeListener(_appStateListener);
    _scroll.removeListener(_onScroll);
    _scroll.dispose();
    super.dispose();
  }

  void _onScroll() {
    if (!_scroll.hasClients) return;
    final show = _scroll.offset > 420;
    if (show != _showScrollTop) {
      setState(() => _showScrollTop = show);
    }
    _autoPages = 0;
    _loadAheadIfNeeded();
  }

  /// Loads the next page before the user gets to the end of this one.
  void _loadAheadIfNeeded() {
    if (!mounted || !_scroll.hasClients || _loading || _error != null) return;
    if (_cursor == null || !widget.appState.isRunning) return;
    final position = _scroll.position;
    if (!position.hasContentDimensions) return;
    if (position.extentAfter > position.viewportDimension * _loadAhead) return;
    if (_autoPages >= _maxAutoPages) return;
    _autoPages++;
    unawaited(_loadMore());
  }

  /// The posts on screen stay until the new page is here.
  Future<void> _refresh() async {
    _autoPages = 0;
    await _load(reset: true);
  }

  Future<void> _loadMore() => _load();

  Future<void> _load({bool reset = false}) async {
    if (_loading) return;
    if (!widget.appState.isRunning) return;
    final generation = ++_generation;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final resp = await widget.api.fetchTimeline(widget.timeline,
          cursor: reset ? null : _cursor,
          ranked: _ranked,
          params: widget.params);
      final items = (resp['items'] as List<dynamic>? ?? [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .where(_isTimelineItem)
          .toList();
      if (!mounted || generation != _generation) return;
      setState(() {
        if (reset) {
          _items.clear();
          _pending.clear();
          _knownIds.clear();
          _ordered
            ..clear()
            ..addAll(
                (resp['newest'] as List<dynamic>? ?? []).whereType<String>());
        }
        for (final it in items) {
          final id = _activityId(it);
          if (id.isNotEmpty && _knownIds.contains(id)) continue;
          if (id.isNotEmpty) _knownIds.add(id);
          _items.add(it);
        }
        _cursor = (resp['next'] as String?)?.trim();
        if (!_ranked) _sortActivities(_items);
      });
      unawaited(PostUpdates.refresh(widget.api, items));
    } catch (e) {
      final msg = e.toString();
      if (!mounted || generation != _generation) return;
      setState(() => _error = msg);
      _scheduleRetryIfOffline(msg);
    } finally {
      if (mounted && generation == _generation) {
        setState(() => _loading = false);
        WidgetsBinding.instance
            .addPostFrameCallback((_) => _loadAheadIfNeeded());
      }
    }
  }

  Future<void> _pollNew() async {
    if (!mounted) return;
    if (_loading || _polling) return;
    if (!widget.appState.isRunning) return;
    _polling = true;
    final generation = _generation;
    try {
      final resp = await widget.api.fetchTimeline(widget.timeline,
          limit: 20, params: {...widget.params, ...widget.pollParams});
      final items = (resp['items'] as List<dynamic>? ?? [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .where(_isTimelineItem)
          .toList();
      if (!mounted || items.isEmpty || generation != _generation) return;

      final newest = _newestMs;
      final fresh = <Map<String, dynamic>>[];
      for (final it in items) {
        final id = _activityId(it);
        if (id.isEmpty) continue;
        if (_knownIds.contains(id) || _ordered.contains(id)) continue;
        // An older post that arrives late has no place among the highlights
        // until they are ordered again.
        if (_ranked && _activityTimestampMs(it) <= newest) continue;
        _knownIds.add(id);
        fresh.add(it);
      }
      if (fresh.isEmpty) return;

      final atTop = _scroll.hasClients ? _scroll.offset <= 8 : true;
      setState(() {
        _sortActivities(fresh);
        if (atTop) {
          _items.insertAll(0, fresh);
          if (!_ranked) _sortActivities(_items);
        } else {
          _pending.addAll(fresh);
          _sortActivities(_pending);
        }
      });
      unawaited(PostUpdates.refresh(widget.api, fresh));
    } catch (_) {
      // best-effort auto refresh: ignore transient failures
    } finally {
      _polling = false;
    }
  }

  void _applyPending() {
    if (_pending.isEmpty) return;
    setState(() {
      _items.insertAll(0, _pending);
      _pending.clear();
      if (!_ranked) _sortActivities(_items);
    });
    if (_scroll.hasClients) unawaited(_glideToTop());
  }

  void _scheduleRetryIfOffline(String msg) {
    if (!mounted) return;
    if (!widget.appState.isRunning) return;
    final lower = msg.toLowerCase();
    final shouldRetry = lower.contains('socketexception') ||
        lower.contains('connection refused') ||
        lower.contains('errno = 111') ||
        lower.contains('errno=111');
    if (!shouldRetry) return;
    if (_retry != null && _retry!.isActive) return;
    _retry = Timer(const Duration(seconds: 1), () {
      if (!mounted) return;
      if (!widget.appState.isRunning) return;
      _refresh();
    });
  }

  String _activityId(Map<String, dynamic> activity) {
    final id = activity['id'];
    if (id is String) return id.trim();
    return '';
  }

  /// Sorting asks for the time of each post many times.
  static final Expando<int> _times = Expando();

  int _activityTimestampMs(Map<String, dynamic> activity) =>
      _times[activity] ??= _readTimestampMs(activity);

  int _readTimestampMs(Map<String, dynamic> activity) {
    String readTime(Map<String, dynamic>? source) {
      if (source == null) return '';
      final published = (source['published'] as String?)?.trim() ?? '';
      if (published.isNotEmpty) return published;
      final updated = (source['updated'] as String?)?.trim() ?? '';
      if (updated.isNotEmpty) return updated;
      return '';
    }

    var time = readTime(activity);
    if (time.isEmpty) {
      final obj = activity['object'];
      if (obj is Map) {
        final map = obj.cast<String, dynamic>();
        time = readTime(map);
        if (time.isEmpty && map['object'] is Map) {
          time = readTime((map['object'] as Map).cast<String, dynamic>());
        }
      }
    }
    final parsed = time.isEmpty ? null : DateTime.tryParse(time);
    return parsed?.millisecondsSinceEpoch ?? 0;
  }

  /// Time of the latest post in the list, wherever it is.
  int get _newestMs => _items.fold(
      0, (newest, item) => math.max(newest, _activityTimestampMs(item)));

  void _sortActivities(List<Map<String, dynamic>> items) {
    items.sort((a, b) {
      final ta = _activityTimestampMs(a);
      final tb = _activityTimestampMs(b);
      if (ta != tb) return tb.compareTo(ta);
      return _activityId(b).compareTo(_activityId(a));
    });
  }

  bool _isTimelineItem(Map<String, dynamic> activity) {
    final type = (activity['type'] as String?)?.trim() ?? '';
    if (type != 'Create' && type != 'Announce') return false;
    // Stories and lives belong to the tray, reels to their own section.
    final note = TimelineItem.tryFromActivity(activity)?.note;
    if (note?.isVisual ?? false) return false;

    final obj = activity['object'];
    if (obj is Map) {
      final m = obj.cast<String, dynamic>();
      if (type == 'Create') {
        final inner = m['object'];
        if (inner is Map) {
          final n = inner.cast<String, dynamic>();
          return isPostType(n['type']);
        }
        return isPostType(m['type']);
      }
      if (type == 'Announce') {
        if (isPostType(m['type'])) return true;
        final inner = m['object'];
        if (inner is Map) return isPostType(inner['type']);
        if (inner is String) return inner.trim().isNotEmpty;
      }
    }
    if (obj is String) return obj.trim().isNotEmpty;
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final filtered = _items.where(_matchesFilters).toList(growable: false);
    // Older posts that arrive late, after a synchronization, take their place in
    // the list: they are not news.
    final newest = _pending.isEmpty ? 0 : _newestMs;
    final pendingCount = _pending
        .where((it) => _matchesFilters(it) && _activityTimestampMs(it) > newest)
        .length;
    final edge = postsEdgeToEdge(context);
    final top = MediaQuery.paddingOf(context).top;
    final list = RefreshIndicator(
      edgeOffset: top + widget.barHeight,
      onRefresh: () {
        widget.onRefresh();
        return _refresh();
      },
      child: CustomScrollView(
        controller: _scroll,
        scrollCacheExtent: const ScrollCacheExtent.pixels(1200),
        physics: const AlwaysScrollableScrollPhysics(),
        slivers: [
          widget.appBar,
          SliverToBoxAdapter(child: widget.header),
          SliverPadding(
            // Room for the last post to scroll clear of the bottom edge.
            padding: EdgeInsets.fromLTRB(edge ? 0 : 16, 0, edge ? 0 : 16, 96),
            sliver: SliverList.builder(
              addAutomaticKeepAlives: false,
              itemCount: filtered.length + 2,
              itemBuilder: (context, index) =>
                  _item(context, index, filtered, edge: edge),
            ),
          ),
        ],
      ),
    );

    final fab = AnimatedScale(
      scale: _showScrollTop && !edge ? 1 : 0,
      duration: UiTokens.motionFast,
      child: FloatingActionButton.small(
        heroTag: 'toTop-${widget.timeline}-${widget.params.values.join()}',
        onPressed: _showScrollTop ? scrollToTop : null,
        child: const Icon(Icons.keyboard_arrow_up),
      ),
    );

    return Align(
      alignment: Alignment.topCenter,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
        child: Stack(
          children: [
            list,
            Positioned(
              top: top + widget.barHeight + 8,
              left: 0,
              right: 0,
              child: Center(
                child: _NewPostsPill(count: pendingCount, onTap: _applyPending),
              ),
            ),
            Positioned(
              right: 12,
              bottom: 12,
              child: fab,
            ),
          ],
        ),
      ),
    );
  }

  Widget _item(
      BuildContext context, int index, List<Map<String, dynamic>> filtered,
      {required bool edge}) {
    if (index == 0) {
      if (_error != null) {
        return NetworkErrorCard(
          message: _error,
          onRetry: _refresh,
          compact: true,
        );
      }
      if (filtered.isEmpty && !_loading && widget.empty != null) {
        return Padding(
          padding: const EdgeInsets.symmetric(vertical: 24),
          child: widget.empty,
        );
      }
      if (filtered.isEmpty && !_loading) {
        return Padding(
          padding: const EdgeInsets.symmetric(vertical: 24),
          child: EmptyState(
            icon: Icons.dynamic_feed_rounded,
            title: context.l10n.listNoItems,
            message: widget.content.isEmpty
                ? context.l10n.timelineEmptyHint
                : context.l10n.timelineEmptyFilterHint,
            action: widget.content.isNotEmpty
                ? null
                : FilledButton.icon(
                    onPressed: () => Navigator.of(context).push(
                      MaterialPageRoute<void>(
                        builder: (_) =>
                            StarterPacksScreen(appState: widget.appState),
                      ),
                    ),
                    icon: const Icon(Icons.group_add_outlined),
                    label: Text(context.l10n.starterTitle),
                  ),
          ),
        );
      }
      if (filtered.isEmpty && _loading) {
        return Skeleton.posts();
      }
      return const SizedBox.shrink();
    }
    if (index == filtered.length + 1) {
      // The first load has its own shape of the page.
      if (filtered.isEmpty && (_loading || _cursor == null)) {
        return const SizedBox.shrink();
      }
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 12),
        child: Center(
          child: _loading
              ? const SizedBox.square(
                  dimension: 26,
                  child: CircularProgressIndicator(strokeWidth: 2.5),
                )
              : TextButton(
                  onPressed: _cursor == null ? null : _loadMore,
                  child: Text(_cursor == null
                      ? context.l10n.listEnd
                      : context.l10n.listLoadMore),
                ),
        ),
      );
    }
    final item = filtered[index - 1];
    return Padding(
      key: ValueKey(_activityId(item).isNotEmpty ? _activityId(item) : index),
      padding: EdgeInsets.only(bottom: edge ? 0 : 12),
      child: _card(item),
    );
  }

  /// The cards on screen. The list is rebuilt at every change of the app, such
  /// as a new message in a chat: the same card again costs nothing.
  Expando<Widget> _cards = Expando();
  Object? _cardsFor;

  Widget _card(Map<String, dynamic> activity) {
    final app = widget.appState;
    // What a card reads from outside, and the minute for "5 min ago".
    final now = (
      app.config,
      app.isRunning,
      app.prefs.mediaAutoplay,
      DateTime.now().millisecondsSinceEpoch ~/ Duration.millisecondsPerMinute,
    );
    if (now != _cardsFor) {
      _cardsFor = now;
      _cards = Expando();
    }
    return _cards[activity] ??=
        TimelineActivityCard(appState: app, activity: activity);
  }

  Set<String> get _selfActors {
    final cfg = widget.appState.config;
    if (cfg == null) return const {};
    return {
      for (final base in [cfg.publicBaseUrl, cfg.anchorActorUrl ?? ''])
        if (base.trim().isNotEmpty)
          '${base.trim().replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}',
    };
  }

  bool _matchesFilters(Map<String, dynamic> activity) {
    final wanted = widget.content;
    if (wanted.isEmpty) return true;
    final type = (activity['type'] as String?)?.trim() ?? '';
    final obj = activity['object'];
    Map<String, dynamic>? noteMap;
    if (obj is Map) {
      final m = obj.cast<String, dynamic>();
      if (type == 'Create') {
        final inner = m['object'];
        if (inner is Map) noteMap = inner.cast<String, dynamic>();
        if (noteMap == null && isPostType(m['type'])) noteMap = m;
      } else if (type == 'Announce') {
        if (isPostType(m['type'])) {
          noteMap = m;
        } else if (m['object'] is Map) {
          noteMap = (m['object'] as Map).cast<String, dynamic>();
        }
      }
    }
    final attachments = noteMap?['attachment'];
    final hasMedia = attachments is List && attachments.isNotEmpty;
    final inReplyTo = (noteMap?['inReplyTo'] as String?)?.trim() ?? '';
    // Mentions of the user: almost every reply mentions somebody.
    final tags = noteMap?['tag'];
    final hasMentions = wanted.contains(FeedContent.mentions) &&
        tags is List &&
        tags.whereType<Map>().any((m) =>
            m['type'] == 'Mention' &&
            _selfActors.contains((m['href'] as String?)?.trim()));
    final isBoost = type == 'Announce';

    if (wanted.contains(FeedContent.media) && !hasMedia) return false;
    if (wanted.contains(FeedContent.replies) && inReplyTo.isEmpty) return false;
    if (wanted.contains(FeedContent.boosts) && !isBoost) return false;
    if (wanted.contains(FeedContent.mentions) && !hasMentions) return false;
    return true;
  }
}

/// "3 new posts", which drops in from the bar and takes to the top.
class _NewPostsPill extends StatelessWidget {
  const _NewPostsPill({required this.count, required this.onTap});

  final int count;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return AnimatedSwitcher(
      duration: UiTokens.motionBase,
      switchInCurve: Curves.easeOutBack,
      switchOutCurve: Curves.easeIn,
      transitionBuilder: (child, animation) => SlideTransition(
        position: animation
            .drive(Tween(begin: const Offset(0, -0.8), end: Offset.zero)),
        child: ScaleTransition(scale: animation, child: child),
      ),
      child: count == 0
          ? const SizedBox.shrink()
          : Material(
              key: const ValueKey('new-posts'),
              color: scheme.primary,
              elevation: 3,
              shape: const StadiumBorder(),
              clipBehavior: Clip.antiAlias,
              child: InkWell(
                onTap: onTap,
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(12, 9, 16, 9),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Icons.arrow_upward_rounded,
                          size: 18, color: scheme.onPrimary),
                      const SizedBox(width: 6),
                      Text(
                        context.l10n.timelineNewPosts(count),
                        style: TextStyle(
                          color: scheme.onPrimary,
                          fontSize: UiTokens.textMeta,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
    );
  }
}
