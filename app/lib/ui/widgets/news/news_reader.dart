/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';
import 'package:material_ui/material_ui.dart';

import '../../../core/core_api.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../model/news_models.dart';
import '../../../state/app_state.dart';
import '../../../state/news_store.dart';
import '../../../utils/news_html.dart';
import '../../theme/ui_tokens.dart';
import '../../utils/open_url.dart';
import '../../utils/post_layout.dart';
import '../../utils/time_ago.dart';
import 'news_actions.dart';
import 'news_feed_icon.dart';
import 'news_feed_view.dart';
import '../network_picture.dart';

/// Sizes of the text of an article, from the smallest.
const List<double> newsTextScales = [0.9, 1, 1.15, 1.3];

String _hex(Color color) =>
    '#${(color.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';

/// An article to read: its feed and date, the title, the picture and the text
/// as the site published it, cleaned of everything that is not text, pictures
/// or links. Below, the ways to bring it to Fedi3.
class NewsReader extends StatefulWidget {
  const NewsReader({
    super.key,
    required this.appState,
    required this.article,
    this.onBack,
  });

  final AppState appState;

  /// The article as the list had it; its text is read when the page opens.
  final NewsArticle article;

  /// Closes the article when it is shown inside the news section; `null`
  /// when it is a page of its own, which has its own way back.
  final VoidCallback? onBack;

  @override
  State<NewsReader> createState() => _NewsReaderState();
}

class _NewsReaderState extends State<NewsReader> {
  late NewsArticle _article = widget.article;
  bool _loading = true;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant NewsReader oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.article.id != widget.article.id) {
      _article = widget.article;
      _loading = true;
      _load();
    }
  }

  Future<void> _load() async {
    final id = widget.article.id;
    try {
      final full = NewsArticle.tryParse(await _api.fetchNewsItem(id));
      if (!mounted || id != widget.article.id) return;
      setState(() {
        // The list may know more recent marks than this answer.
        _article = full?.copyWith(read: _article.read, saved: _article.saved) ??
            _article;
        _loading = false;
      });
    } catch (_) {
      if (mounted && id == widget.article.id) setState(() => _loading = false);
    }
  }

  Future<void> _mark({bool? read, bool? saved}) async {
    final before = _article;
    setState(() => _article = before.copyWith(read: read, saved: saved));
    final done = await markNewsArticle(context, widget.appState, before,
        read: read, saved: saved);
    if (!done && mounted) setState(() => _article = before);
    // The lists read the marks again.
    if (done) unawaited(NewsStore.instance.changed(_api));
  }

  void _nextTextSize() {
    final current = widget.appState.prefs.newsTextScale;
    final index = newsTextScales.indexWhere((scale) => scale >= current - 0.01);
    final next = newsTextScales[(index + 1) % newsTextScales.length];
    widget.appState.updatePrefs((prefs) => prefs.copyWith(newsTextScale: next));
  }

  List<Widget> _topActions(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final images = widget.appState.prefs.newsImages;
    return [
      IconButton(
        tooltip: l.newsTextSize,
        onPressed: _nextTextSize,
        icon: const Icon(Icons.format_size_rounded),
      ),
      IconButton(
        tooltip: _article.saved ? l.newsUnsave : l.newsSave,
        onPressed: () => _mark(saved: !_article.saved),
        icon: Icon(
          _article.saved
              ? Icons.bookmark_rounded
              : Icons.bookmark_border_rounded,
          color: _article.saved ? scheme.primary : null,
        ),
      ),
      PopupMenuButton<VoidCallback>(
        tooltip: l.noteMoreActions,
        icon: const Icon(Icons.more_vert_rounded),
        onSelected: (action) => action(),
        itemBuilder: (context) => [
          if (_article.link.isNotEmpty)
            PopupMenuItem(
              value: () => openNewsOriginal(context, _article),
              child: Text(l.newsOpenOriginal),
            ),
          if (_article.link.isNotEmpty)
            PopupMenuItem(
              value: () => copyNewsLink(context, _article),
              child: Text(l.newsCopyLink),
            ),
          PopupMenuItem(
            value: () => _mark(read: !_article.read),
            child: Text(_article.read ? l.newsMarkUnread : l.newsMarkRead),
          ),
          CheckedPopupMenuItem(
            checked: images,
            value: () => widget.appState
                .updatePrefs((prefs) => prefs.copyWith(newsImages: !images)),
            child: Text(l.newsLoadImages),
          ),
        ],
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final edge = postsEdgeToEdge(context);
    final embedded = widget.onBack != null;
    final store = NewsStore.instance;
    final feed = store.feed(_article.feedUrl);
    final feedTitle = feed?.title ?? _article.feedTitle;

    return ListenableBuilder(
      listenable: widget.appState,
      builder: (context, _) {
        final prefs = widget.appState.prefs;
        final page = _NewsPage(
          article: _article,
          feedTitle: feedTitle,
          feedIcon: feed?.iconUrl ?? '',
          loading: _loading,
          scale: prefs.newsTextScale,
          images: prefs.newsImages,
          compact: edge,
        );
        final bar = _NewsBar(
          article: _article,
          compact: edge,
          onPublish: () =>
              publishNewsArticle(context, widget.appState, _article),
          onChat: () => sendNewsToChat(context, widget.appState, _article),
          onCopy: () => copyNewsLink(context, _article),
          onShare: () => showNewsShareSheet(context, widget.appState, _article),
          onOriginal: () => openNewsOriginal(context, _article),
        );
        if (!embedded) {
          return Scaffold(
            backgroundColor: postBackground(context),
            appBar: AppBar(
              backgroundColor: postBackground(context),
              title:
                  Text(feedTitle, maxLines: 1, overflow: TextOverflow.ellipsis),
              actions: _topActions(context),
            ),
            body: Column(
              children: [
                Expanded(
                  child: SingleChildScrollView(
                    child: Center(
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                            maxWidth: UiTokens.contentMaxWidth),
                        child: Padding(
                          padding: EdgeInsets.fromLTRB(
                              edge ? 18 : 28, 6, edge ? 18 : 28, 28),
                          child: page,
                        ),
                      ),
                    ),
                  ),
                ),
                DecoratedBox(
                  decoration: BoxDecoration(
                    color: postBackground(context),
                    border:
                        Border(top: BorderSide(color: scheme.outlineVariant)),
                  ),
                  child: SafeArea(
                    top: false,
                    child: Center(
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(
                            maxWidth: UiTokens.contentMaxWidth),
                        child: Padding(
                          padding: const EdgeInsets.fromLTRB(14, 10, 14, 10),
                          child: bar,
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          );
        }
        // Inside the section: a card as wide as the posts, its buttons fixed
        // under the text.
        return Center(
          child: ConstrainedBox(
            constraints:
                const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(10, 0, 10, 14),
              child: Column(
                children: [
                  SizedBox(
                    height: kToolbarHeight,
                    child: NavigationToolbar(
                      leading: IconButton(
                        tooltip:
                            MaterialLocalizations.of(context).backButtonTooltip,
                        onPressed: widget.onBack,
                        icon: const Icon(Icons.arrow_back_rounded),
                      ),
                      middle: Text(
                        l.newsTitle,
                        style: theme.textTheme.titleLarge
                            ?.copyWith(fontWeight: FontWeight.w700),
                      ),
                      trailing: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: _topActions(context),
                      ),
                    ),
                  ),
                  Expanded(
                    child: Material(
                      color: scheme.surface,
                      shape: RoundedRectangleBorder(
                        borderRadius:
                            BorderRadius.circular(UiTokens.radiusCard),
                        side: BorderSide(color: scheme.outlineVariant),
                      ),
                      clipBehavior: Clip.antiAlias,
                      child: Column(
                        children: [
                          Expanded(
                            child: SingleChildScrollView(
                              key: ValueKey(_article.id),
                              padding:
                                  const EdgeInsets.fromLTRB(44, 28, 44, 28),
                              child: page,
                            ),
                          ),
                          Divider(height: 1, color: scheme.outlineVariant),
                          Padding(
                            padding: const EdgeInsets.fromLTRB(18, 12, 18, 12),
                            child: bar,
                          ),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

/// The article itself, without what surrounds it.
class _NewsPage extends StatelessWidget {
  const _NewsPage({
    required this.article,
    required this.feedTitle,
    required this.feedIcon,
    required this.loading,
    required this.scale,
    required this.images,
    required this.compact,
  });

  final NewsArticle article;
  final String feedTitle;
  final String feedIcon;
  final bool loading;
  final double scale;
  final bool images;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final muted = scheme.onSurfaceVariant;
    final minutes = article.readingMinutes;
    final meta = [
      formatTimeAgo(context, article.published),
      if (minutes > 0) l.newsReadingTime(minutes),
    ].join(' · ');
    final full = isFullArticle(article.contentHtml, article.summary);
    final clean = article.contentHtml == null
        ? const CleanArticle('')
        : cleanArticle(
            article.contentHtml!,
            baseUrl: article.link.isEmpty ? article.feedUrl : article.link,
            images: images,
            leadImage: article.imageUrl,
            title: article.title,
          );
    final html = clean.html;
    final body = TextStyle(
      fontSize: (compact ? 16 : 17) * scale,
      height: compact ? 1.65 : 1.7,
      color: scheme.onSurface,
    );
    final dpr = MediaQuery.devicePixelRatioOf(context);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            NewsFeedIcon(
                seed: article.feedUrl,
                title: feedTitle,
                iconUrl: feedIcon,
                size: 24),
            const SizedBox(width: 9),
            Flexible(
              child: Text(feedTitle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                      fontSize: UiTokens.textMeta,
                      fontWeight: FontWeight.w700)),
            ),
            Flexible(
              flex: 0,
              child: Text(' · $meta',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: UiTokens.textMeta, color: muted)),
            ),
          ],
        ),
        const SizedBox(height: 14),
        SelectableText(
          article.title,
          style: TextStyle(
            fontSize: (compact ? 24 : 31) * scale.clamp(0.9, 1.15),
            height: 1.18,
            letterSpacing: compact ? -0.4 : -0.6,
            fontWeight: FontWeight.w700,
          ),
        ),
        if (article.author.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 10),
            child: Text(l.newsByAuthor(article.author),
                style: TextStyle(fontSize: UiTokens.textLabel, color: muted)),
          ),
        const SizedBox(height: 18),
        if (images && article.imageUrl.isNotEmpty && !clean.opensWithLead)
          NewsPictureSize(
            url: article.imageUrl,
            cacheWidth: (UiTokens.contentMaxWidth * dpr).round(),
            // A thumbnail would only be a blur at this size.
            builder: (context, thumbnail) => thumbnail == true
                ? const SizedBox.shrink()
                : Padding(
                    padding: const EdgeInsets.only(bottom: 20),
                    child: AspectRatio(
                      aspectRatio: compact ? 1.9 : 2.4,
                      child: NewsPicture(
                        url: article.imageUrl,
                        seed: article.feedUrl,
                        radius: 16,
                        cacheWidth: (UiTokens.contentMaxWidth * dpr).round(),
                      ),
                    ),
                  ),
          ),
        if (loading && article.contentHtml == null)
          const Padding(
            padding: EdgeInsets.symmetric(vertical: 24),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (html.isEmpty)
          SelectableText(article.summary, style: body)
        else
          SelectionArea(
            child: HtmlWidget(
              html,
              key: ValueKey('${article.id}-$images'),
              textStyle: body,
              onTapUrl: UrlPolicy.handleTap,
              customStylesBuilder: (element) => _articleStyles(
                  element.localName ?? '', scheme,
                  compact: compact),
              customWidgetBuilder: (element) =>
                  _articleImage(context, element, article.feedUrl),
            ),
          ),
        if (!loading && !full && article.link.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 18),
            child: _OnlyTheStart(article: article),
          ),
      ],
    );
  }
}

/// How the parts of an article look, in the colours of the app.
Map<String, String>? _articleStyles(String tag, ColorScheme scheme,
    {required bool compact}) {
  final muted = _hex(scheme.onSurfaceVariant);
  return switch (tag) {
    'a' => {'color': _hex(scheme.primary), 'text-decoration': 'none'},
    'p' => {'margin': '0 0 16px 0'},
    'h1' || 'h2' => {
        'font-size': '1.35em',
        'font-weight': '700',
        'line-height': '1.25',
        'margin': '26px 0 10px 0',
      },
    'h3' || 'h4' || 'h5' || 'h6' => {
        'font-size': '1.15em',
        'font-weight': '700',
        'line-height': '1.3',
        'margin': '22px 0 8px 0',
      },
    'blockquote' => {
        'margin': '4px 0 18px 0',
        'padding': '2px 0 2px 18px',
        'border-left': '3px solid ${_hex(scheme.primary)}',
        'font-size': '1.08em',
        'font-weight': '500',
      },
    'figure' => {'margin': '6px 0 18px 0'},
    'figcaption' => {
        'font-size': '0.8em',
        'color': muted,
        'text-align': 'center',
        'margin': '8px 0 14px 0',
        'line-height': '1.4',
      },
    'ul' || 'ol' => {'margin': '0 0 16px 0', 'padding-left': '22px'},
    'li' => {'margin': '0 0 6px 0'},
    'pre' => {
        'background-color': _hex(scheme.surfaceContainerHighest),
        'padding': '12px',
        'font-size': '0.85em',
        'margin': '0 0 16px 0',
      },
    'code' => {
        'background-color': _hex(scheme.surfaceContainerHighest),
        'font-size': '0.9em',
      },
    'hr' => {'margin': '20px 0', 'border-top': '1px solid $muted'},
    'small' || 'cite' => {'color': muted},
    'td' || 'th' => {'padding': '6px 8px'},
    _ => null,
  };
}

/// A picture inside the text: as wide as the column at most, with rounded
/// corners and its place kept while it loads. Small ones (emoji, icons) stay
/// in the line as they are.
Widget? _articleImage(BuildContext context, dynamic element, String seed) {
  if (element.localName != 'img') return null;
  final src = (element.attributes['src'] as String?) ?? '';
  if (src.isEmpty) return const SizedBox.shrink();
  double? side(String name) =>
      double.tryParse(((element.attributes[name] as String?) ?? '').trim());
  final width = side('width');
  final height = side('height');
  if ((width != null && width <= 96) || (height != null && height <= 96)) {
    return null;
  }
  final colors = newsFeedColors(seed);
  final dpr = MediaQuery.devicePixelRatioOf(context);
  Widget image = networkPicture(
    src,
    fit: BoxFit.contain,
    cacheWidth: (UiTokens.contentMaxWidth * dpr).round(),
    semanticLabel: element.attributes['alt'] as String?,
    frameBuilder: (context, child, frame, sync) => AnimatedOpacity(
      opacity: frame == null && !sync ? 0 : 1,
      duration: UiTokens.motionBase,
      child: child,
    ),
    errorBuilder: (_, __, ___) => const SizedBox.shrink(),
  );
  if (width != null && height != null && width > 0 && height > 0) {
    image = ConstrainedBox(
      constraints: BoxConstraints(maxWidth: width),
      child: AspectRatio(
        aspectRatio: width / height,
        child: DecoratedBox(
          decoration: BoxDecoration(
            gradient: LinearGradient(
              colors: [colors[0].withAlpha(50), colors[1].withAlpha(36)],
            ),
          ),
          child: image,
        ),
      ),
    );
  }
  return Padding(
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: Center(
      child: ClipRRect(
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        child: image,
      ),
    ),
  );
}

/// Told when the site puts in its feed only the first lines of the article.
class _OnlyTheStart extends StatelessWidget {
  const _OnlyTheStart({required this.article});

  final NewsArticle article;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.fromLTRB(16, 14, 12, 14),
      decoration: BoxDecoration(
        color: scheme.primaryContainer,
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: Row(
        children: [
          Expanded(
            child: Text(l.newsOnlyStart,
                style:
                    const TextStyle(fontSize: UiTokens.textLabel, height: 1.4)),
          ),
          const SizedBox(width: 10),
          FilledButton.tonalIcon(
            onPressed: () => openNewsOriginal(context, article),
            icon: const Icon(Icons.open_in_new_rounded, size: 18),
            label: Text(l.newsReadOnSite),
          ),
        ],
      ),
    );
  }
}

/// What can be done with the article: a post first, then the rest.
class _NewsBar extends StatelessWidget {
  const _NewsBar({
    required this.article,
    required this.compact,
    required this.onPublish,
    required this.onChat,
    required this.onCopy,
    required this.onShare,
    required this.onOriginal,
  });

  final NewsArticle article;
  final bool compact;
  final VoidCallback onPublish;
  final VoidCallback onChat;
  final VoidCallback onCopy;
  final VoidCallback onShare;
  final VoidCallback onOriginal;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final publish = FilledButton.icon(
      onPressed: onPublish,
      style: FilledButton.styleFrom(minimumSize: const Size(0, 44)),
      icon: const Icon(Icons.edit_rounded, size: 19),
      label: Text(l.newsPublish, maxLines: 1, overflow: TextOverflow.ellipsis),
    );
    final hasLink = article.link.isNotEmpty;
    if (compact) {
      Widget round(IconData icon, String tooltip, VoidCallback onTap) =>
          Padding(
            padding: const EdgeInsets.only(left: 8),
            child: IconButton.filledTonal(
              tooltip: tooltip,
              onPressed: onTap,
              icon: Icon(icon, size: 20),
            ),
          );
      return Row(
        children: [
          Expanded(child: publish),
          round(Icons.chat_bubble_outline_rounded, l.newsSendToChat, onChat),
          round(Icons.share_outlined, l.newsShare, onShare),
          if (hasLink)
            round(Icons.open_in_new_rounded, l.newsOpenOriginal, onOriginal),
        ],
      );
    }
    Widget outlined(IconData icon, String label, VoidCallback onTap) =>
        OutlinedButton.icon(
          onPressed: onTap,
          style: OutlinedButton.styleFrom(minimumSize: const Size(0, 44)),
          icon: Icon(icon, size: 19),
          label: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
        );
    return Row(
      children: [
        // On a second line where large text leaves no room for one.
        Expanded(
          child: Wrap(
            spacing: 10,
            runSpacing: 8,
            children: [
              publish,
              outlined(
                  Icons.chat_bubble_outline_rounded, l.newsSendToChat, onChat),
              if (hasLink) outlined(Icons.link_rounded, l.newsCopyLink, onCopy),
            ],
          ),
        ),
        if (hasLink)
          TextButton.icon(
            onPressed: onOriginal,
            iconAlignment: IconAlignment.end,
            icon: const Icon(Icons.open_in_new_rounded, size: 18),
            label: Text(l.newsOpenOriginal),
          ),
      ],
    );
  }
}
