import '../../services/app_activity.dart';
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
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import 'search_screen.dart';
import 'starter_packs_screen.dart';
import 'story_viewer_screen.dart';
import '../widgets/create_sheet.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/feed_filters.dart';
import '../widgets/network_error_card.dart';
import '../widgets/status_avatar.dart';
import '../widgets/timeline_activity_card.dart';
import '../theme/ui_tokens.dart';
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

class _TimelinesScreenState extends State<TimelinesScreen> {
  final ValueNotifier<FeedFilters> _filters =
      ValueNotifier<FeedFilters>(const FeedFilters());

  /// One list per source, so changing source starts from a clean state.
  final Map<FeedSource, GlobalKey<_TimelineListState>> _listKeys = {
    for (final source in FeedSource.values) source: GlobalKey(),
  };
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  CoreConfig? _streamConfig;
  bool _syncing = false;

  /// Bumped after creating something, so the stories tray reloads.
  int _storiesGeneration = 0;

  _TimelineListState? get _list =>
      _listKeys[_filters.value.source]?.currentState;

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
  Widget _header(BuildContext context, CoreApi api, {required bool isWide}) {
    final l = context.l10n;
    final unread = widget.appState.unreadNotifications;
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
                borderRadius: BorderRadius.circular(10),
                onTap: () => _list?.scrollToTop(),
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
                IconButton(
                  tooltip: l.timelineFiltersTooltip,
                  onPressed: () => showFeedFilters(
                    context,
                    filters: _filters,
                    onSync: widget.appState.isRunning && !_syncing
                        ? () => _sync(api)
                        : null,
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
                    icon: Badge(
                      isLabelVisible: unread > 0,
                      label: Text(unread > 99 ? '99+' : '$unread'),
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
      listenable: Listenable.merge([widget.appState, _filters]),
      builder: (context, _) {
        final cfg = widget.appState.config!;
        final api = CoreApi(config: cfg);
        _ensureStream(cfg);
        final isWide =
            MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint;
        final filters = _filters.value;
        return Scaffold(
          appBar: AppBar(
            automaticallyImplyLeading: false,
            titleSpacing: 0,
            title: SizedBox(
              height: kToolbarHeight,
              child: _header(context, api, isWide: isWide),
            ),
            bottom: _syncing && !isWide
                ? const PreferredSize(
                    preferredSize: Size.fromHeight(2),
                    child: LinearProgressIndicator(minHeight: 2),
                  )
                : null,
          ),
          body: _TimelineList(
            key: _listKeys[filters.source],
            appState: widget.appState,
            api: api,
            source: filters.source,
            content: filters.content,
            onRefresh: () => setState(() => _storiesGeneration++),
            header: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                StoriesBar(
                  key: ValueKey('stories-$_storiesGeneration'),
                  appState: widget.appState,
                ),
                ActiveFeedFilters(filters: _filters),
                if (isWide && filters.source == FeedSource.discover)
                  Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    child: _ExploreHeader(appState: widget.appState),
                  ),
              ],
            ),
          ),
        );
      },
    );
  }

  void _ensureStream(cfg) {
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
    _streamConfig = cfg;
    _streamRetry?.cancel();
    _streamSub = CoreEventStream(config: cfg).stream().listen((ev) {
      if (!mounted) return;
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
                        fontSize: 11.5,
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
                                  style: const TextStyle(fontSize: 12)),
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
                        fontSize: 11.5,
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
                              borderRadius: BorderRadius.circular(14),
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
                                      fontSize: 12.5),
                                ),
                                Text(
                                  '@${profile.preferredUsername}',
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: 11,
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
                                      style: const TextStyle(fontSize: 11.5),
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
    required this.source,
    required this.content,
    required this.onRefresh,
    required this.header,
  });

  final AppState appState;
  final CoreApi api;
  final FeedSource source;
  final Set<FeedContent> content;

  /// Called when the user pulls the feed down.
  final VoidCallback onRefresh;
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
  final _scroll = ScrollController();
  Timer? _poll;
  bool _polling = false;
  StreamSubscription<bool>? _activity;
  Timer? _retry;
  bool _showScrollTop = false;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;

  @override
  void onVisibleAgain() => _pollNew();

  void scrollToTop() {
    if (!_scroll.hasClients) return;
    _scroll.animateTo(
      0,
      duration: const Duration(milliseconds: 450),
      curve: Curves.easeOutCubic,
    );
    if (_pending.isNotEmpty) _applyPending();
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
  }

  Future<void> _refresh() async {
    if (_loading) return;
    setState(() {
      _cursor = null;
      _items.clear();
      _pending.clear();
      _knownIds.clear();
    });
    await _loadMore();
  }

  Future<void> _loadMore() async {
    if (_loading) return;
    if (!widget.appState.isRunning) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final resp = await widget.api
          .fetchTimeline(widget.source.timeline, cursor: _cursor);
      final items = (resp['items'] as List<dynamic>? ?? [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .where(_isTimelineItem)
          .toList();
      if (!mounted) return;
      setState(() {
        for (final it in items) {
          final id = _activityId(it);
          if (id.isNotEmpty && _knownIds.contains(id)) continue;
          if (id.isNotEmpty) _knownIds.add(id);
          _items.add(it);
        }
        _cursor = (resp['next'] as String?)?.trim();
        _sortActivities(_items);
      });
    } catch (e) {
      final msg = e.toString();
      if (!mounted) return;
      setState(() => _error = msg);
      _scheduleRetryIfOffline(msg);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _pollNew() async {
    if (!mounted) return;
    if (_loading || _polling) return;
    if (!widget.appState.isRunning) return;
    _polling = true;
    try {
      final resp =
          await widget.api.fetchTimeline(widget.source.timeline, limit: 20);
      final items = (resp['items'] as List<dynamic>? ?? [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .where(_isTimelineItem)
          .toList();
      if (!mounted || items.isEmpty) return;

      final fresh = <Map<String, dynamic>>[];
      for (final it in items) {
        final id = _activityId(it);
        if (id.isEmpty) continue;
        if (_knownIds.contains(id)) continue;
        _knownIds.add(id);
        fresh.add(it);
      }
      if (fresh.isEmpty) return;

      final atTop = _scroll.hasClients ? _scroll.offset <= 80 : true;
      setState(() {
        _sortActivities(fresh);
        if (atTop) {
          _items.insertAll(0, fresh);
          _sortActivities(_items);
        } else {
          _pending.addAll(fresh);
          _sortActivities(_pending);
        }
      });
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
      _sortActivities(_items);
    });
    if (_scroll.hasClients) {
      _scroll.animateTo(
        0,
        duration: const Duration(milliseconds: 250),
        curve: Curves.easeOut,
      );
    }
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

  int _activityTimestampMs(Map<String, dynamic> activity) {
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
          return (n['type'] as String?) == 'Note';
        }
        return (m['type'] as String?) == 'Note';
      }
      if (type == 'Announce') {
        if ((m['type'] as String?) == 'Note') return true;
        final inner = m['object'];
        if (inner is Map) return (inner['type'] as String?) == 'Note';
        if (inner is String) return inner.trim().isNotEmpty;
      }
    }
    if (obj is String) return obj.trim().isNotEmpty;
    return false;
  }

  @override
  Widget build(BuildContext context) {
    final filtered = _items.where(_matchesFilters).toList(growable: false);
    final pendingCount = _pending.where(_matchesFilters).length;
    final list = RefreshIndicator(
      onRefresh: () {
        widget.onRefresh();
        return _refresh();
      },
      child: ListView.builder(
        controller: _scroll,
        // Room for the last post to scroll clear of the bottom edge.
        padding: const EdgeInsets.only(bottom: 96),
        scrollCacheExtent: const ScrollCacheExtent.pixels(1200),
        addAutomaticKeepAlives: false,
        itemCount: filtered.length + 3,
        itemBuilder: (context, index) => index == 0
            // The tray runs edge to edge; the posts keep a margin.
            ? widget.header
            : Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: _item(context, index, filtered, pendingCount),
              ),
      ),
    );

    final fab = AnimatedScale(
      scale: _showScrollTop ? 1 : 0,
      duration: const Duration(milliseconds: 150),
      child: FloatingActionButton.small(
        heroTag: 'toTop-${widget.source.name}',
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
            if (pendingCount > 0 && _scroll.hasClients && _scroll.offset > 120)
              Positioned(
                left: 12,
                right: 12,
                top: 12,
                child: Card(
                  child: ListTile(
                    title: Text(context.l10n.timelineNewPosts(pendingCount)),
                    trailing: FilledButton(
                      onPressed: _applyPending,
                      child: Text(context.l10n.timelineShowNewPosts),
                    ),
                  ),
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

  Widget _item(BuildContext context, int index,
      List<Map<String, dynamic>> filtered, int pendingCount) {
    if (index == 1) {
      if (pendingCount > 0) {
        return Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: Card(
            child: ListTile(
              title: Text(context.l10n.timelineNewPosts(pendingCount)),
              subtitle: Text(context.l10n.timelineShowNewPostsHint),
              trailing: FilledButton(
                onPressed: _applyPending,
                child: Text(context.l10n.timelineShowNewPosts),
              ),
            ),
          ),
        );
      }
      if (_error != null) {
        return NetworkErrorCard(
          message: _error,
          onRetry: _refresh,
          compact: true,
        );
      }
      if (filtered.isEmpty && !_loading) {
        return Padding(
          padding: const EdgeInsets.symmetric(vertical: 24),
          child: EmptyState(
            icon: Icons.dynamic_feed_rounded,
            title: context.l10n.listNoItems,
            message: context.l10n.timelineEmptyHint,
            action: FilledButton.icon(
              onPressed: () => Navigator.of(context).push(
                MaterialPageRoute<void>(
                  builder: (_) => StarterPacksScreen(appState: widget.appState),
                ),
              ),
              icon: const Icon(Icons.group_add_outlined),
              label: Text(context.l10n.starterTitle),
            ),
          ),
        );
      }
      if (filtered.isEmpty && _loading) {
        return const Column(
          children: [
            _TimelineSkeletonCard(),
            SizedBox(height: 12),
            _TimelineSkeletonCard(),
            SizedBox(height: 12),
            _TimelineSkeletonCard(),
          ],
        );
      }
      return const SizedBox.shrink();
    }
    if (index == filtered.length + 2) {
      if (filtered.isEmpty && !_loading && _cursor == null) {
        return const SizedBox.shrink();
      }
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 12),
        child: Center(
          child: _loading
              ? const CircularProgressIndicator()
              : OutlinedButton(
                  onPressed: _cursor == null ? null : _loadMore,
                  child: Text(_cursor == null
                      ? context.l10n.listEnd
                      : context.l10n.listLoadMore),
                ),
        ),
      );
    }
    final item = filtered[index - 2];
    return Padding(
      key: ValueKey(_activityId(item).isNotEmpty ? _activityId(item) : index),
      padding: const EdgeInsets.only(bottom: 12),
      child: TimelineActivityCard(
        appState: widget.appState,
        activity: item,
      ),
    );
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
        if (noteMap == null && (m['type'] as String?) == 'Note') noteMap = m;
      } else if (type == 'Announce') {
        if ((m['type'] as String?) == 'Note') {
          noteMap = m;
        } else if (m['object'] is Map) {
          noteMap = (m['object'] as Map).cast<String, dynamic>();
        }
      }
    }
    final attachments = noteMap?['attachment'];
    final hasMedia = attachments is List && attachments.isNotEmpty;
    final inReplyTo = (noteMap?['inReplyTo'] as String?)?.trim() ?? '';
    final hasMentions = (noteMap?['tag'] is List)
        ? (noteMap?['tag'] as List)
            .whereType<Map>()
            .any((m) => m['type'] == 'Mention')
        : false;
    final isBoost = type == 'Announce';

    if (wanted.contains(FeedContent.media) && !hasMedia) return false;
    if (wanted.contains(FeedContent.replies) && inReplyTo.isEmpty) return false;
    if (wanted.contains(FeedContent.boosts) && !isBoost) return false;
    if (wanted.contains(FeedContent.mentions) && !hasMentions) return false;
    return true;
  }
}

class _TimelineSkeletonCard extends StatefulWidget {
  const _TimelineSkeletonCard();

  @override
  State<_TimelineSkeletonCard> createState() => _TimelineSkeletonCardState();
}

class _TimelineSkeletonCardState extends State<_TimelineSkeletonCard>
    with SingleTickerProviderStateMixin {
  late final AnimationController _shimmer = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1500),
  )..repeat();

  @override
  void dispose() {
    _shimmer.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final base = scheme.surfaceContainerHighest.withAlpha(120);
    final highlight = scheme.surfaceContainerHighest.withAlpha(50);
    return Card(
      child: AnimatedBuilder(
        animation: _shimmer,
        builder: (context, child) {
          final dx = -1.6 + 3.2 * _shimmer.value;
          return ShaderMask(
            blendMode: BlendMode.srcATop,
            shaderCallback: (bounds) => LinearGradient(
              begin: Alignment(dx - 0.7, 0),
              end: Alignment(dx + 0.7, 0),
              colors: [base, highlight, base],
              stops: const [0.0, 0.5, 1.0],
            ).createShader(bounds),
            child: child,
          );
        },
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                      width: 42,
                      height: 42,
                      decoration:
                          BoxDecoration(color: base, shape: BoxShape.circle)),
                  const SizedBox(width: 16),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Container(height: 12, width: 160, color: base),
                        const SizedBox(height: 8),
                        Container(height: 10, width: 110, color: base),
                      ],
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Container(height: 12, width: double.infinity, color: base),
              const SizedBox(height: 8),
              Container(height: 12, width: 240, color: base),
              const SizedBox(height: 8),
              Container(
                  height: 180,
                  width: double.infinity,
                  decoration: BoxDecoration(
                      color: base, borderRadius: BorderRadius.circular(10))),
            ],
          ),
        ),
      ),
    );
  }
}
