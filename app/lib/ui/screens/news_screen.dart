/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/news_models.dart';
import '../../state/app_state.dart';
import '../../state/news_store.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../utils/reselect.dart';
import '../utils/time_ago.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/news/news_actions.dart';
import '../widgets/news/news_feed_icon.dart';
import '../widgets/news/news_feed_view.dart';
import '../widgets/news/news_reader.dart';
import 'news_sources_screen.dart';

void openNewsSources(BuildContext context, AppState appState) {
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => NewsSourcesScreen(appState: appState),
    ),
  );
}

/// Opens an article on a page of its own, as phones read it.
void openNewsArticle(
    BuildContext context, AppState appState, NewsArticle article) {
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => NewsReader(appState: appState, article: article),
    ),
  );
}

/// The news section of wide windows: the articles of the followed feeds, and
/// the one being read in their place, with the list kept where it was.
class NewsScreen extends StatefulWidget {
  const NewsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<NewsScreen> createState() => _NewsScreenState();
}

class _NewsScreenState extends State<NewsScreen> with ReselectAware {
  final _store = NewsStore.instance;
  final _list = GlobalKey<NewsFeedViewState>();

  @override
  void onReselect() {
    if (_store.reading.value != null) {
      _store.reading.value = null;
    } else {
      _list.currentState?.scrollToTop();
    }
  }

  void _open(NewsArticle article) {
    final wide = MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint;
    if (wide) {
      _store.reading.value = article;
    } else {
      openNewsArticle(context, widget.appState, article);
    }
  }

  Future<void> _refresh() async {
    final api = CoreApi(config: widget.appState.config!);
    try {
      await _store.refresh(api, force: true);
    } catch (_) {
      // The feeds say what went wrong.
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final theme = Theme.of(context);
    // The section is built once, when the app opens and the core may still be
    // starting: it follows the state of the core from then on.
    return ListenableBuilder(
      listenable: Listenable.merge([widget.appState, _store, _store.reading]),
      builder: (context, _) {
        if (!widget.appState.isRunning || widget.appState.config == null) {
          return Scaffold(
            body: EmptyState(
                icon: Icons.cloud_off_rounded, title: l.newsCoreStopped),
          );
        }
        final reading = _store.reading.value;
        final header = SliverAppBar(
          automaticallyImplyLeading: false,
          backgroundColor: postBackground(context),
          titleSpacing: 0,
          floating: true,
          snap: true,
          title: Center(
            child: ConstrainedBox(
              constraints:
                  const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Row(
                  children: [
                    Text(
                      l.newsTitle,
                      style: theme.textTheme.headlineSmall?.copyWith(
                          fontWeight: FontWeight.w700, letterSpacing: -0.8),
                    ),
                    const Spacer(),
                    IconButton(
                      tooltip: l.newsRefresh,
                      onPressed: _store.refreshing ? null : _refresh,
                      icon: const Icon(Icons.refresh_rounded),
                    ),
                    IconButton(
                      tooltip: l.newsAddFeed,
                      onPressed: () =>
                          openNewsSources(context, widget.appState),
                      icon: const Icon(Icons.add_rounded, size: 28),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
        return Scaffold(
          backgroundColor: postBackground(context),
          body: SafeArea(
            bottom: false,
            child: Stack(
              children: [
                // Kept under the article, so going back finds it as it was.
                Offstage(
                  offstage: reading != null,
                  child: TickerMode(
                    enabled: reading == null,
                    child: NewsFeedView(
                      key: _list,
                      appState: widget.appState,
                      onOpen: _open,
                      onManage: () => openNewsSources(context, widget.appState),
                      appBar: header,
                      barHeight: kToolbarHeight,
                      selectedId: reading?.id,
                      // From here up the shell puts [NewsSidebar] beside it.
                      showBars: MediaQuery.sizeOf(context).width <
                          UiTokens.rightSidebarBreakpoint,
                    ),
                  ),
                ),
                if (reading != null)
                  NewsReader(
                    key: ValueKey(reading.id),
                    appState: widget.appState,
                    article: reading,
                    onBack: () => _store.reading.value = null,
                  ),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// Beside the news on wide windows: the followed feeds, and while an article
/// is open the others of its feed and how the text is shown.
class NewsSidebar extends StatelessWidget {
  const NewsSidebar({super.key, required this.appState});

  final AppState appState;

  @override
  Widget build(BuildContext context) {
    final store = NewsStore.instance;
    return ListenableBuilder(
      listenable:
          Listenable.merge([store, store.reading, store.view, appState]),
      builder: (context, _) {
        final reading = store.reading.value;
        return ListView(
          padding: const EdgeInsets.all(UiTokens.padCard),
          children: [
            if (reading != null) ...[
              _MoreFromFeed(
                  key: ValueKey(reading.id),
                  appState: appState,
                  article: reading),
              const SizedBox(height: UiTokens.gapMd),
              _ReadingOptions(appState: appState),
            ] else
              _YourFeeds(appState: appState, store: store),
          ],
        );
      },
    );
  }
}

class _PanelTitle extends StatelessWidget {
  const _PanelTitle(this.text, {this.action});

  final String text;
  final Widget? action;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(4, 0, 0, 8),
        child: Row(
          children: [
            Expanded(
              child: Text(text,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                      fontSize: UiTokens.textTitle,
                      fontWeight: FontWeight.w700)),
            ),
            if (action != null) action!,
          ],
        ),
      );
}

class _YourFeeds extends StatelessWidget {
  const _YourFeeds({required this.appState, required this.store});

  final AppState appState;
  final NewsStore store;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final muted = scheme.onSurfaceVariant;
    final view = store.view.value;
    // A feed or a folder keeps showing only what is to be read, when that is
    // what is on screen; pressing what is chosen lets it go.
    final kept =
        view.filter == NewsFilter.unread ? NewsFilter.unread : NewsFilter.all;
    void show(NewsView next) => store.view.value = next;

    Widget filter(NewsFilter value, IconData icon, String label, int count) {
      final selected = view.filter == value &&
          (value != NewsFilter.all ||
              (view.feed == null && view.folder == null));
      return _PanelRow(
        key: ValueKey('filter-${value.name}'),
        leading: Icon(icon, size: 20, color: selected ? scheme.primary : muted),
        label: label,
        count: count,
        selected: selected,
        onTap: () => show(switch (value) {
          NewsFilter.unread => NewsView(
              filter: selected ? NewsFilter.all : NewsFilter.unread,
              feed: view.feed,
              folder: view.folder),
          _ => NewsView(filter: value),
        }),
      );
    }

    Widget row(NewsFeed feed) {
      final selected = view.feed == feed.url;
      return _PanelRow(
        key: ValueKey(feed.url),
        leading: NewsFeedIcon(
            seed: feed.url, title: feed.title, iconUrl: feed.iconUrl, size: 28),
        label: feed.title,
        count: feed.unread,
        problem:
            feed.error.isEmpty ? null : newsFeedProblem(context, feed.error),
        selected: selected,
        onTap: () =>
            show(NewsView(filter: kept, feed: selected ? null : feed.url)),
      );
    }

    final loose = store.feeds.where((f) => f.folder.isEmpty);
    final unread = store.unreadIn(feedUrl: view.feed, folder: view.folder);
    return GlassPanel(
      padding: const EdgeInsets.fromLTRB(10, 14, 10, 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 4),
            child: _PanelTitle(
              l.newsYourFeeds,
              action: store.isEmpty
                  ? null
                  : IconButton(
                      tooltip: l.newsMarkAllRead,
                      visualDensity: VisualDensity.compact,
                      onPressed: unread > 0
                          ? () => markNewsViewRead(context, appState)
                          : null,
                      icon: const Icon(Icons.done_all_rounded, size: 20),
                    ),
            ),
          ),
          if (store.isEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(8, 0, 8, 10),
              child: Text(l.newsFollowedEmpty,
                  style: TextStyle(
                      color: muted, fontSize: UiTokens.textLabel, height: 1.4)),
            )
          else
            filter(NewsFilter.all, Icons.all_inbox_rounded, l.newsFilterAll, 0),
          if (!store.isEmpty)
            filter(NewsFilter.unread, Icons.mark_email_unread_outlined,
                l.newsFilterUnread, unread),
          // What was saved stays when its feed is no longer followed.
          if (!store.isEmpty || store.saved > 0)
            filter(NewsFilter.saved, Icons.bookmark_border_rounded,
                l.newsFilterSaved, 0),
          if (loose.isNotEmpty) const SizedBox(height: 8),
          for (final feed in loose) row(feed),
          for (final folder in store.folders) ...[
            const SizedBox(height: 8),
            _PanelRow(
              key: ValueKey('folder-$folder'),
              leading: Icon(Icons.folder_open_rounded,
                  size: 18,
                  color: view.folder == folder ? scheme.primary : muted),
              label: folder,
              heading: true,
              count: store.unreadIn(folder: folder),
              selected: view.folder == folder,
              onTap: () => show(NewsView(
                  filter: kept, folder: view.folder == folder ? null : folder)),
            ),
            for (final feed in store.feeds.where((f) => f.folder == folder))
              row(feed),
          ],
          const SizedBox(height: 8),
          TextButton.icon(
            onPressed: () => openNewsSources(context, appState),
            icon: const Icon(Icons.add_link_rounded, size: 19),
            label: Text(store.isEmpty ? l.newsAddFeed : l.newsManage),
          ),
        ],
      ),
    );
  }
}

/// Something the list can show: a filter, a folder or a feed.
class _PanelRow extends StatelessWidget {
  const _PanelRow({
    super.key,
    required this.leading,
    required this.label,
    required this.selected,
    required this.onTap,
    this.count = 0,
    this.problem,
    this.heading = false,
  });

  final Widget leading;
  final String label;
  final bool selected;
  final VoidCallback onTap;
  final int count;

  /// Why the feed could not be read the last time.
  final String? problem;

  /// A folder, above its feeds.
  final bool heading;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final problem = this.problem;
    return Semantics(
      button: true,
      selected: selected,
      child: Material(
        color: selected ? scheme.primaryContainer : Colors.transparent,
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        child: InkWell(
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          onTap: onTap,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
            child: Row(
              children: [
                SizedBox(width: 28, child: Center(child: leading)),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                          fontSize: heading ? UiTokens.textMeta : 14,
                          fontWeight:
                              heading ? FontWeight.w700 : FontWeight.w600,
                          color: heading && !selected
                              ? scheme.onSurfaceVariant
                              : null)),
                ),
                const SizedBox(width: 8),
                if (problem != null)
                  Tooltip(
                    message: problem,
                    child: Icon(Icons.error_outline_rounded,
                        size: 17, color: scheme.error),
                  )
                else if (count > 0)
                  Text(count > 99 ? '99+' : '$count',
                      style: TextStyle(
                          fontSize: UiTokens.textMeta,
                          fontWeight: FontWeight.w700,
                          color: scheme.primary)),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _MoreFromFeed extends StatefulWidget {
  const _MoreFromFeed(
      {super.key, required this.appState, required this.article});

  final AppState appState;
  final NewsArticle article;

  @override
  State<_MoreFromFeed> createState() => _MoreFromFeedState();
}

class _MoreFromFeedState extends State<_MoreFromFeed> {
  List<NewsArticle> _items = const [];

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final page = await CoreApi(config: widget.appState.config!)
          .fetchNewsItems(feed: widget.article.feedUrl, limit: 7);
      final items = page['items'];
      if (!mounted || items is! List) return;
      setState(() => _items = items
          .map(NewsArticle.tryParse)
          .nonNulls
          .where((item) => item.id != widget.article.id)
          .take(5)
          .toList());
    } catch (_) {
      // The panel stays out when there is nothing to show.
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_items.isEmpty) return const SizedBox.shrink();
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final title = NewsStore.instance.feed(widget.article.feedUrl)?.title ??
        widget.article.feedTitle;
    return GlassPanel(
      padding: const EdgeInsets.fromLTRB(10, 14, 10, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.only(left: 4),
            child: _PanelTitle(l.newsMoreFrom(title)),
          ),
          for (final item in _items)
            InkWell(
              key: ValueKey(item.id),
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              onTap: () => NewsStore.instance.reading.value = item,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 8),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(item.title.isEmpty ? item.summary : item.title,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                            fontSize: UiTokens.textLabel,
                            height: 1.3,
                            fontWeight: FontWeight.w600)),
                    const SizedBox(height: 3),
                    Text(formatTimeAgo(context, item.published),
                        style: TextStyle(
                            fontSize: UiTokens.textCaption,
                            color: scheme.onSurfaceVariant)),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _ReadingOptions extends StatelessWidget {
  const _ReadingOptions({required this.appState});

  final AppState appState;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final prefs = appState.prefs;
    final current = newsTextScales
        .lastWhere((s) => s <= prefs.newsTextScale + 0.01, orElse: () => 1);
    return GlassPanel(
      padding: const EdgeInsets.fromLTRB(14, 14, 14, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _PanelTitle(l.newsReadingOptions),
          Text(l.newsTextSize,
              style: TextStyle(
                  fontSize: UiTokens.textMeta,
                  color: Theme.of(context).colorScheme.onSurfaceVariant)),
          const SizedBox(height: 8),
          SegmentedButton<double>(
            showSelectedIcon: false,
            segments: [
              for (var i = 0; i < newsTextScales.length; i++)
                ButtonSegment(
                  value: newsTextScales[i],
                  label: Text('A',
                      textScaler: TextScaler.noScaling,
                      style: TextStyle(fontSize: 12.0 + i * 2.5)),
                ),
            ],
            selected: {current},
            onSelectionChanged: (choice) => appState
                .updatePrefs((p) => p.copyWith(newsTextScale: choice.first)),
          ),
          const SizedBox(height: 4),
          SwitchListTile(
            contentPadding: EdgeInsets.zero,
            dense: true,
            title: Text(l.newsLoadImages),
            value: prefs.newsImages,
            onChanged: (value) =>
                appState.updatePrefs((p) => p.copyWith(newsImages: value)),
          ),
        ],
      ),
    );
  }
}
