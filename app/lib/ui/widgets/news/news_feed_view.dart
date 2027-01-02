/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:ui' show PointerDeviceKind;

import 'package:material_ui/material_ui.dart';

import '../../../core/core_api.dart';
import '../../../model/core_config.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../model/news_models.dart';
import '../../../state/app_state.dart';
import '../../../state/news_store.dart';
import '../../theme/ui_tokens.dart';
import '../../utils/post_layout.dart';
import '../../utils/time_ago.dart';
import '../fedi3_ui.dart';
import '../feed_tabs_bar.dart';
import '../network_error_card.dart';
import 'news_actions.dart';
import 'news_feed_icon.dart';
import '../../../services/picture_cache.dart';

/// The articles of the followed feeds, the latest first, under the row of the
/// feeds and the filters. It is the body of the news section on a computer
/// and of the news tab of the Home on a phone.
class NewsFeedView extends StatefulWidget {
  const NewsFeedView({
    super.key,
    required this.appState,
    required this.onOpen,
    required this.onManage,
    this.appBar,
    this.barHeight = 0,
    this.selectedId,
    this.showBars = true,
  });

  final AppState appState;

  /// Opens an article to read it.
  final ValueChanged<NewsArticle> onOpen;

  /// Opens the page of the feeds.
  final VoidCallback onManage;

  /// A sliver above the list, when the page has a bar that scrolls with it.
  final Widget? appBar;
  final double barHeight;

  /// The article that is open beside the list.
  final String? selectedId;

  /// Whether the feeds and the filters are above the list: not when
  /// [NewsSidebar] has them beside it.
  final bool showBars;

  @override
  State<NewsFeedView> createState() => NewsFeedViewState();
}

class NewsFeedViewState extends State<NewsFeedView> {
  final _store = NewsStore.instance;
  final _scroll = ScrollController();
  List<NewsArticle> _items = const [];
  String? _next;
  bool _loading = true;
  bool _loadingMore = false;
  String? _error;
  int _revision = -1;
  NewsView _view = const NewsView();

  bool _running = false;
  CoreConfig? _config;
  bool _showScrollTop = false;

  /// Answers of a view the user has already left are dropped.
  int _generation = 0;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    _view = _store.view.value;
    _revision = _store.revision;
    _store.addListener(_onStore);
    _store.view.addListener(_onView);
    _running = widget.appState.isRunning;
    _config = widget.appState.config;
    widget.appState.addListener(_onApp);
    _scroll.addListener(_onScroll);
    _reload();
    unawaited(_refresh(force: false));
  }

  @override
  void dispose() {
    _store.removeListener(_onStore);
    _store.view.removeListener(_onView);
    widget.appState.removeListener(_onApp);
    _scroll.dispose();
    super.dispose();
  }

  void scrollToTop() {
    if (!_scroll.hasClients) return;
    _scroll.animateTo(0,
        duration: UiTokens.motionBase, curve: Curves.easeOutCubic);
  }

  /// The core started after this list was built, or the account changed:
  /// what was asked before got no answer, or the answer of someone else.
  void _onApp() {
    final running = widget.appState.isRunning;
    final config = widget.appState.config;
    final changed = running && (!_running || !identical(config, _config));
    _running = running;
    _config = config;
    if (!mounted || !changed) return;
    _reload();
    unawaited(_refresh(force: false));
  }

  void _onStore() {
    if (!mounted) return;
    if (_store.revision != _revision) {
      _revision = _store.revision;
      _reload(quiet: true);
    } else {
      setState(() {});
    }
  }

  void _onView() {
    if (!mounted || _store.view.value == _view) return;
    _view = _store.view.value;
    if (_scroll.hasClients) _scroll.jumpTo(0);
    _reload();
  }

  void _onScroll() {
    if (!_scroll.hasClients) return;
    final show = _scroll.offset > 420;
    if (show != _showScrollTop) setState(() => _showScrollTop = show);
    if (_next == null || _loadingMore || !_scroll.hasClients) return;
    if (_scroll.position.extentAfter < 600) _loadMore();
  }

  Future<Map<String, dynamic>> _fetch({String? cursor, int limit = 30}) =>
      _api.fetchNewsItems(
        filter: _view.filter.name,
        feed: _view.feed,
        folder: _view.folder,
        cursor: cursor,
        limit: limit,
      );

  static List<NewsArticle> _parse(Map<String, dynamic> page) {
    final items = page['items'];
    return items is List
        ? items.map(NewsArticle.tryParse).nonNulls.toList()
        : const [];
  }

  /// Reads the first page again. [quiet] keeps what is on screen meanwhile
  /// and as many articles as were loaded, so the page does not jump.
  Future<void> _reload({bool quiet = false}) async {
    if (!widget.appState.isRunning) return;
    final generation = ++_generation;
    if (!quiet) setState(() => _loading = true);
    try {
      final page =
          await _fetch(limit: quiet ? _items.length.clamp(30, 100) : 30);
      if (!mounted || generation != _generation) return;
      setState(() {
        _items = _parse(page);
        _next = page['next'] as String?;
        _loading = false;
        _error = null;
      });
    } catch (e) {
      if (!mounted || generation != _generation) return;
      setState(() {
        _loading = false;
        _error = '$e';
      });
    }
  }

  Future<void> _loadMore() async {
    final cursor = _next;
    if (cursor == null) return;
    final generation = _generation;
    setState(() => _loadingMore = true);
    try {
      final page = await _fetch(cursor: cursor);
      if (!mounted || generation != _generation) return;
      final known = {for (final item in _items) item.id};
      setState(() {
        _items = [
          ..._items,
          ..._parse(page).where((item) => !known.contains(item.id)),
        ];
        _next = page['next'] as String?;
      });
    } catch (_) {
      // The next move of the list asks again.
    } finally {
      if (mounted) setState(() => _loadingMore = false);
    }
  }

  Future<void> _refresh({bool force = true}) async {
    if (!widget.appState.isRunning) return;
    try {
      await _store.load(_api);
      await _store.refresh(_api, force: force);
    } catch (_) {
      // The list keeps what it has; the feeds say what went wrong.
    }
  }

  /// Changes an article where it stands, then tells the core.
  Future<void> _mark(NewsArticle article, {bool? read, bool? saved}) async {
    final changed = article.copyWith(read: read, saved: saved);
    void put(NewsArticle value) {
      if (!mounted) return;
      setState(() => _items = [
            for (final item in _items) item.id == value.id ? value : item,
          ]);
    }

    put(changed);
    final done = await markNewsArticle(context, widget.appState, article,
        read: read, saved: saved);
    if (!done) put(article);
  }

  void _open(NewsArticle article) {
    if (!article.read) unawaited(_mark(article, read: true));
    widget.onOpen(article.copyWith(read: true));
  }

  Widget _empty(BuildContext context) {
    final l = context.l10n;
    if (_store.isEmpty && _view.filter != NewsFilter.saved) {
      return EmptyState(
        icon: Icons.rss_feed_rounded,
        title: l.newsEmptyTitle,
        message: l.newsEmptyHint,
        action: FilledButton.icon(
          onPressed: widget.onManage,
          icon: const Icon(Icons.add_link_rounded),
          label: Text(l.newsAddFeed),
        ),
      );
    }
    return switch (_view.filter) {
      NewsFilter.saved => EmptyState(
          icon: Icons.bookmark_border_rounded,
          title: l.newsEmptySavedTitle,
          message: l.newsEmptySavedHint),
      NewsFilter.unread => EmptyState(
          icon: Icons.done_all_rounded,
          title: l.newsEmptyUnreadTitle,
          message: l.newsEmptyUnreadHint),
      NewsFilter.all => EmptyState(
          icon: Icons.rss_feed_rounded,
          title: _store.refreshing ? l.newsLoading : l.newsEmptyFeedTitle,
          message: _store.refreshing ? null : l.newsEmptyFeedHint),
    };
  }

  @override
  Widget build(BuildContext context) {
    final edge = postsEdgeToEdge(context);
    final top = widget.appBar == null ? 0.0 : MediaQuery.paddingOf(context).top;
    Widget column(Widget child) => Center(
          child: ConstrainedBox(
            constraints:
                const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
            child: child,
          ),
        );
    final showEmpty = !_loading && _items.isEmpty && _error == null;
    final list = RefreshIndicator(
      edgeOffset: top + widget.barHeight,
      onRefresh: _refresh,
      child: CustomScrollView(
        controller: _scroll,
        physics: const AlwaysScrollableScrollPhysics(),
        slivers: [
          if (widget.appBar != null) widget.appBar!,
          SliverToBoxAdapter(
            child: column(Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (widget.showBars && !_store.isEmpty) ...[
                  NewsSourcesBar(store: _store),
                  NewsFilterBar(
                    store: _store,
                    onMarkAllRead: () =>
                        markNewsViewRead(context, widget.appState),
                    onManage: widget.onManage,
                  ),
                ],
                if (_store.refreshing)
                  const LinearProgressIndicator(minHeight: 2),
                if (_error != null)
                  NetworkErrorCard(
                      message: _error, onRetry: _reload, compact: true),
              ],
            )),
          ),
          if (_loading && _items.isEmpty)
            const SliverFillRemaining(
              hasScrollBody: false,
              child: Center(child: CircularProgressIndicator()),
            )
          else if (showEmpty)
            SliverFillRemaining(hasScrollBody: false, child: _empty(context))
          else
            SliverPadding(
              // Room for the last article to scroll clear of the button.
              padding: EdgeInsets.fromLTRB(
                  edge ? 0 : 10, 0, edge ? 0 : 10, edge ? 24 : 76),
              sliver: SliverList.builder(
                itemCount: _items.length + (_next == null ? 0 : 1),
                itemBuilder: (context, index) {
                  if (index >= _items.length) {
                    return const Padding(
                      padding: EdgeInsets.all(20),
                      child: Center(child: CircularProgressIndicator()),
                    );
                  }
                  final article = _items[index];
                  return column(NewsArticleCard(
                    key: ValueKey(article.id),
                    article: article,
                    feed: _store.feed(article.feedUrl),
                    // The first of the list opens it with its picture wide.
                    lead: index == 0 && article.imageUrl.isNotEmpty,
                    selected: article.id == widget.selectedId,
                    onOpen: () => _open(article),
                    onSave: () => _mark(article, saved: !article.saved),
                    onRead: () => _mark(article, read: !article.read),
                    onShare: () =>
                        showNewsShareSheet(context, widget.appState, article),
                    onPublish: () =>
                        publishNewsArticle(context, widget.appState, article),
                    onOriginal: () => openNewsOriginal(context, article),
                  ));
                },
              ),
            ),
        ],
      ),
    );
    return Stack(
      fit: StackFit.expand,
      children: [
        list,
        // At the edge of the column of the articles, as in the Home.
        Align(
          alignment: Alignment.bottomCenter,
          child: ConstrainedBox(
            constraints:
                const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Align(
                alignment: Alignment.bottomRight,
                heightFactor: 1,
                child: AnimatedScale(
                  scale: _showScrollTop && !edge ? 1 : 0,
                  duration: UiTokens.motionFast,
                  child: FloatingActionButton.small(
                    heroTag: 'toTop-news',
                    tooltip: context.l10n.feedBackToTop,
                    onPressed: _showScrollTop ? scrollToTop : null,
                    child: const Icon(Icons.keyboard_arrow_up),
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// A row that moves sideways also by dragging it with the mouse.
class _SidewaysScroll extends StatelessWidget {
  const _SidewaysScroll({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ScrollConfiguration(
        behavior: ScrollConfiguration.of(context)
            .copyWith(dragDevices: PointerDeviceKind.values.toSet()),
        child: child,
      );
}

/// The followed feeds as a row of circles, like the stories of the Home: a
/// ring in the colours of the app marks the ones with something to read.
class NewsSourcesBar extends StatelessWidget {
  const NewsSourcesBar({super.key, required this.store});

  final NewsStore store;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final view = store.view.value;
    void show(String? feed) =>
        store.view.value = NewsView(filter: view.filter, feed: feed);
    return SizedBox(
      height: 104,
      child: _SidewaysScroll(
          child: ListView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.fromLTRB(10, 6, 10, 4),
        children: [
          _Source(
            label: l.newsAllFeeds,
            selected: view.feed == null && view.folder == null,
            marked: true,
            onTap: () => show(null),
            child: Builder(builder: (context) {
              final scheme = Theme.of(context).colorScheme;
              return ColoredBox(
                color: scheme.primaryContainer,
                child: Icon(Icons.rss_feed_rounded,
                    color: scheme.primary, size: 28),
              );
            }),
          ),
          for (final feed in store.feeds)
            _Source(
              key: ValueKey(feed.url),
              label: feed.title,
              selected: view.feed == feed.url,
              marked: feed.unread > 0,
              count: feed.unread,
              onTap: () => show(view.feed == feed.url ? null : feed.url),
              child: NewsFeedIcon(
                seed: feed.url,
                title: feed.title,
                iconUrl: feed.iconUrl,
                size: 52,
                circle: true,
              ),
            ),
        ],
      )),
    );
  }
}

class _Source extends StatelessWidget {
  const _Source({
    super.key,
    required this.label,
    required this.selected,
    required this.marked,
    required this.onTap,
    required this.child,
    this.count = 0,
  });

  final String label;
  final bool selected;
  final bool marked;
  final int count;
  final VoidCallback onTap;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ground = postBackground(context);
    return Semantics(
      button: true,
      selected: selected,
      label: count > 0 ? '$label, $count' : label,
      excludeSemantics: true,
      child: InkWell(
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        onTap: onTap,
        child: SizedBox(
          width: 76,
          child: Column(
            children: [
              Stack(
                clipBehavior: Clip.none,
                children: [
                  Container(
                    width: 64,
                    height: 64,
                    padding: const EdgeInsets.all(3),
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: marked ? null : scheme.outlineVariant,
                      gradient: marked
                          ? const LinearGradient(
                              begin: Alignment.topLeft,
                              end: Alignment.bottomRight,
                              colors: [
                                Color(UiTokens.brandViolet),
                                Color(UiTokens.brandCyan),
                              ],
                            )
                          : null,
                    ),
                    child: Container(
                      padding: const EdgeInsets.all(3),
                      decoration:
                          BoxDecoration(shape: BoxShape.circle, color: ground),
                      child: ClipOval(child: SizedBox.expand(child: child)),
                    ),
                  ),
                  if (count > 0)
                    Positioned(
                      right: -4,
                      bottom: -2,
                      child: Container(
                        constraints:
                            const BoxConstraints(minWidth: 22, minHeight: 22),
                        padding: const EdgeInsets.symmetric(horizontal: 5),
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: scheme.primary,
                          borderRadius:
                              BorderRadius.circular(UiTokens.radiusPill),
                          border: Border.all(color: ground, width: 2),
                        ),
                        child: Text(
                          count > 99 ? '99+' : '$count',
                          textScaler: TextScaler.noScaling,
                          style: TextStyle(
                            color: scheme.onPrimary,
                            fontSize: UiTokens.textCaption,
                            fontWeight: FontWeight.w700,
                            height: 1,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 6),
              Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: UiTokens.textCaption,
                  fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                  color: selected ? scheme.onSurface : scheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// All, to read, saved, then one choice for each folder; at the end, marking
/// as read what is listed and the page of the feeds.
class NewsFilterBar extends StatelessWidget {
  const NewsFilterBar({
    super.key,
    required this.store,
    required this.onMarkAllRead,
    required this.onManage,
  });

  final NewsStore store;
  final VoidCallback onMarkAllRead;
  final VoidCallback onManage;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final view = store.view.value;
    final plain = view.folder == null;
    void filter(NewsFilter value) =>
        store.view.value = NewsView(filter: value, feed: view.feed);
    final unread = store.unreadIn(feedUrl: view.feed, folder: view.folder);
    return SizedBox(
      height: 46,
      child: Row(
        children: [
          Expanded(
            child: _SidewaysScroll(
                child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.fromLTRB(12, 5, 4, 7),
              child: Row(
                children: [
                  FeedPill(
                    icon: Icons.all_inbox_rounded,
                    label: l.newsFilterAll,
                    selected: plain && view.filter == NewsFilter.all,
                    onTap: () => filter(NewsFilter.all),
                  ),
                  const SizedBox(width: 8),
                  FeedPill(
                    icon: Icons.mark_email_unread_outlined,
                    label: l.newsFilterUnread,
                    selected: plain && view.filter == NewsFilter.unread,
                    count: store.unreadIn(feedUrl: view.feed),
                    onTap: () => filter(NewsFilter.unread),
                  ),
                  const SizedBox(width: 8),
                  FeedPill(
                    icon: Icons.bookmark_border_rounded,
                    label: l.newsFilterSaved,
                    selected: plain && view.filter == NewsFilter.saved,
                    onTap: () => filter(NewsFilter.saved),
                  ),
                  for (final folder in store.folders) ...[
                    const SizedBox(width: 8),
                    FeedPill(
                      icon: Icons.folder_open_rounded,
                      label: folder,
                      selected: view.folder == folder,
                      count: store.unreadIn(folder: folder),
                      onTap: () => store.view.value = view.folder == folder
                          ? const NewsView()
                          : NewsView(folder: folder),
                    ),
                  ],
                ],
              ),
            )),
          ),
          IconButton(
            tooltip: l.newsMarkAllRead,
            visualDensity: VisualDensity.compact,
            onPressed: unread > 0 ? onMarkAllRead : null,
            icon: const Icon(Icons.done_all_rounded, size: 20),
          ),
          IconButton(
            tooltip: l.newsManage,
            visualDensity: VisualDensity.compact,
            onPressed: onManage,
            icon: const Icon(Icons.edit_outlined, size: 20),
          ),
          const SizedBox(width: 6),
        ],
      ),
    );
  }
}

/// Pictures narrower than this are thumbnails: shown wide they are a blur.
const int _wideEnough = 400;

/// What is known of the pictures seen so far: whether each is a thumbnail.
final Map<String, bool> _thumbnails = {};

ImageProvider _pictureProvider(String url, int? cacheWidth) {
  final image = networkImage(url);
  if (cacheWidth == null) return image;
  // Made smaller when it is larger than what is shown, never larger.
  return ResizeImage(image, width: cacheWidth, policy: ResizeImagePolicy.fit);
}

/// A picture of an article, with the colours of its feed while it loads or
/// when the site does not give it.
class NewsPicture extends StatelessWidget {
  const NewsPicture({
    super.key,
    required this.url,
    required this.seed,
    this.radius = UiTokens.radiusCardSm,
    this.cacheWidth,
  });

  final String url;
  final String seed;
  final double radius;
  final int? cacheWidth;

  @override
  Widget build(BuildContext context) {
    final colors = newsFeedColors(seed);
    final ground = DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [colors[0].withAlpha(70), colors[1].withAlpha(50)],
        ),
      ),
    );
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: Stack(
        fit: StackFit.expand,
        children: [
          ground,
          Image(
            image: _pictureProvider(url, cacheWidth),
            fit: BoxFit.cover,
            excludeFromSemantics: true,
            frameBuilder: (context, child, frame, sync) => AnimatedOpacity(
              opacity: frame == null && !sync ? 0 : 1,
              duration: UiTokens.motionBase,
              child: child,
            ),
            errorBuilder: (_, __, ___) => const SizedBox.shrink(),
          ),
        ],
      ),
    );
  }
}

/// Builds with what is known of a picture: `true` when it is only a
/// thumbnail or cannot be had, `false` when it can be shown wide, `null`
/// until it arrives.
class NewsPictureSize extends StatefulWidget {
  const NewsPictureSize({
    super.key,
    required this.url,
    required this.cacheWidth,
    required this.builder,
  });

  final String url;
  final int cacheWidth;
  final Widget Function(BuildContext context, bool? thumbnail) builder;

  @override
  State<NewsPictureSize> createState() => _NewsPictureSizeState();
}

class _NewsPictureSizeState extends State<NewsPictureSize> {
  ImageStream? _stream;
  late final ImageStreamListener _listener = ImageStreamListener(
    (info, _) {
      _know(info.image.width < _wideEnough);
      info.dispose();
    },
    onError: (_, __) => _know(true),
  );

  void _know(bool thumbnail) {
    _thumbnails[widget.url] = thumbnail;
    if (mounted) setState(() {});
  }

  void _resolve() {
    _stream?.removeListener(_listener);
    _stream = null;
    if (widget.url.isEmpty || _thumbnails.containsKey(widget.url)) return;
    _stream = _pictureProvider(widget.url, widget.cacheWidth)
        .resolve(createLocalImageConfiguration(context))
      ..addListener(_listener);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_stream == null) _resolve();
  }

  @override
  void didUpdateWidget(covariant NewsPictureSize oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.url != widget.url) _resolve();
  }

  @override
  void dispose() {
    _stream?.removeListener(_listener);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      widget.builder(context, _thumbnails[widget.url]);
}

/// An article in a list: its feed and age, the title, a few lines, a picture
/// when it has one, and what can be done with it.
class NewsArticleCard extends StatelessWidget {
  const NewsArticleCard({
    super.key,
    required this.article,
    required this.onOpen,
    required this.onSave,
    required this.onRead,
    required this.onShare,
    required this.onPublish,
    required this.onOriginal,
    this.feed,
    this.lead = false,
    this.selected = false,
  });

  final NewsArticle article;
  final NewsFeed? feed;

  /// Shows the picture on the whole width, under the text.
  final bool lead;
  final bool selected;
  final VoidCallback onOpen;
  final VoidCallback onSave;
  final VoidCallback onRead;
  final VoidCallback onShare;
  final VoidCallback onPublish;
  final VoidCallback onOriginal;

  @override
  Widget build(BuildContext context) {
    if (!lead || article.imageUrl.isEmpty) return _build(context, false);
    final dpr = MediaQuery.devicePixelRatioOf(context);
    // A thumbnail stays at the side, as in the other articles.
    return NewsPictureSize(
      url: article.imageUrl,
      cacheWidth: (UiTokens.contentMaxWidth * dpr).round(),
      builder: (context, thumbnail) => _build(context, thumbnail != true),
    );
  }

  Widget _build(BuildContext context, bool lead) {
    final l = context.l10n;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final edge = postsEdgeToEdge(context);
    final muted = scheme.onSurfaceVariant;
    final dpr = MediaQuery.devicePixelRatioOf(context);
    final minutes = article.readingMinutes;
    final meta = [
      formatTimeAgo(context, article.published),
      if (minutes > 0) l.newsReadingTime(minutes),
    ].join(' · ');
    final feedTitle = feed?.title ?? article.feedTitle;

    final head = Row(
      children: [
        NewsFeedIcon(
          seed: article.feedUrl,
          title: feedTitle,
          iconUrl: feed?.iconUrl ?? '',
          size: 22,
        ),
        const SizedBox(width: 8),
        Expanded(
          child: Text.rich(
            TextSpan(
              text: feedTitle,
              style: const TextStyle(fontWeight: FontWeight.w600),
              children: [
                TextSpan(
                  text: ' · $meta',
                  style: TextStyle(fontWeight: FontWeight.w400, color: muted),
                ),
              ],
            ),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(fontSize: UiTokens.textMeta),
          ),
        ),
        if (!article.read)
          Semantics(
            label: l.newsUnreadMark,
            child: Container(
              width: 8,
              height: 8,
              margin: const EdgeInsets.only(left: 8),
              decoration:
                  BoxDecoration(shape: BoxShape.circle, color: scheme.primary),
            ),
          ),
      ],
    );
    final title = Text(
      article.title.isEmpty ? article.summary : article.title,
      maxLines: 3,
      overflow: TextOverflow.ellipsis,
      style: TextStyle(
        fontSize: edge ? UiTokens.textTitle : UiTokens.textSection,
        height: 1.3,
        letterSpacing: -0.2,
        fontWeight: article.read ? FontWeight.w600 : FontWeight.w700,
        color: article.read ? muted : scheme.onSurface,
      ),
    );
    final summary = article.summary.isEmpty || article.title.isEmpty
        ? null
        : Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              article.summary,
              maxLines: lead ? 3 : 2,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                  fontSize: edge ? UiTokens.textLabel : UiTokens.textBody,
                  height: 1.5,
                  color: muted),
            ),
          );
    final text = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [title, if (summary != null) summary],
    );
    final hasPicture = article.imageUrl.isNotEmpty;
    final thumb = edge ? 92.0 : 132.0;

    Widget action(IconData icon, String tooltip, VoidCallback onTap,
            {Color? color}) =>
        IconButton(
          tooltip: tooltip,
          visualDensity: VisualDensity.compact,
          onPressed: onTap,
          icon: Icon(icon, size: 21, color: color ?? muted),
        );
    final actions = Row(
      children: [
        action(
            article.saved
                ? Icons.bookmark_rounded
                : Icons.bookmark_border_rounded,
            article.saved ? l.newsUnsave : l.newsSave,
            onSave,
            color: article.saved ? scheme.primary : null),
        action(Icons.share_outlined, l.newsShare, onShare),
        TextButton.icon(
          onPressed: onPublish,
          style: TextButton.styleFrom(
            visualDensity: VisualDensity.compact,
            padding: const EdgeInsets.symmetric(horizontal: 8),
          ),
          icon: const Icon(Icons.edit_rounded, size: 18),
          label: Text(l.newsPublishShort,
              style: const TextStyle(
                  fontSize: UiTokens.textMeta, fontWeight: FontWeight.w600)),
        ),
        const Spacer(),
        action(article.read ? Icons.done_all_rounded : Icons.done_rounded,
            article.read ? l.newsMarkUnread : l.newsMarkRead, onRead,
            color: article.read ? scheme.primary : null),
        if (article.link.isNotEmpty)
          action(Icons.open_in_new_rounded, l.newsOpenOriginal, onOriginal),
      ],
    );

    final body = Padding(
      padding: EdgeInsets.fromLTRB(
          edge ? 16 : 18, edge ? 14 : 16, edge ? 16 : 18, 0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          head,
          const SizedBox(height: 10),
          if (lead || !hasPicture)
            text
          else
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(child: text),
                const SizedBox(width: 14),
                SizedBox(
                  width: thumb,
                  height: 92,
                  child: NewsPicture(
                    url: article.imageUrl,
                    seed: article.feedUrl,
                    // The size the wide picture is asked in when this is a
                    // thumbnail shown in its place, so it is fetched once.
                    cacheWidth: this.lead
                        ? (UiTokens.contentMaxWidth * dpr).round()
                        : (thumb * dpr).round(),
                  ),
                ),
              ],
            ),
          if (lead)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: AspectRatio(
                aspectRatio: edge ? 2.2 : 2.6,
                child: NewsPicture(
                  url: article.imageUrl,
                  seed: article.feedUrl,
                  cacheWidth: (UiTokens.contentMaxWidth * dpr).round(),
                ),
              ),
            ),
        ],
      ),
    );
    final content = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // The whole article opens it; the buttons below act on their own.
        InkWell(onTap: onOpen, child: body),
        Padding(
          padding: EdgeInsets.fromLTRB(edge ? 6 : 8, 2, edge ? 6 : 8, 4),
          child: actions,
        ),
      ],
    );
    if (edge) {
      return DecoratedBox(
        decoration: BoxDecoration(
          border: Border(top: BorderSide(color: scheme.outlineVariant)),
        ),
        child: Material(type: MaterialType.transparency, child: content),
      );
    }
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Material(
        color: selected
            ? Color.alphaBlend(scheme.primary.withAlpha(16), scheme.surface)
            : scheme.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          side: BorderSide(
              color: selected
                  ? scheme.primary.withAlpha(110)
                  : scheme.outlineVariant),
        ),
        clipBehavior: Clip.antiAlias,
        child: content,
      ),
    );
  }
}
