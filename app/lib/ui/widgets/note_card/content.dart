/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// What a post contains: text, warning, hashtags and media.
part of '../note_card.dart';

class _AttachmentsGrid extends StatelessWidget {
  const _AttachmentsGrid({
    required this.attachments,
    required this.onOpen,
    required this.autoplay,
    required this.muted,
    required this.resolveUrl,
    required this.edge,
    required this.heroScope,
  });

  /// Pixels a picture is decoded at: the viewer asks for the same ones, to
  /// start from the picture already in memory.
  static int previewWidth(BuildContext context, int count) =>
      ((count > 1 ? 350 : 700) * MediaQuery.devicePixelRatioOf(context))
          .round();

  /// The media touch the edges of the screen: no rounded corners.
  final bool edge;
  final Object heroScope;
  final List<NoteAttachment> attachments;
  final void Function(int index) onOpen;
  final bool autoplay;
  final bool muted;
  final String Function(String url) resolveUrl;

  @override
  Widget build(BuildContext context) {
    final items =
        attachments.where((a) => a.url.trim().startsWith('http')).toList();
    if (items.isEmpty) return const SizedBox.shrink();
    final count = items.length.clamp(1, 4);
    final display = items.take(count).toList();
    final radius = edge ? 0.0 : 12.0;
    final cacheWidth = previewWidth(context, items.length);
    final maxHeight = postMediaMaxHeight(context);

    if (count == 1) {
      final a = display.first;
      final caption = a.caption;
      Widget tile = InlineMediaTile(
        url: resolveUrl(a.url),
        mediaType: a.mediaType,
        aspectRatio: a.aspectRatio,
        blurhash: a.blurhash,
        description: a.description,
        previewUrl: a.previewUrl,
        pageUrl: a.pageUrl,
        cacheWidth: cacheWidth,
        borderRadius: radius,
        heroTag: (heroScope, attachments.indexOf(a)),
        onOpen: () => onOpen(attachments.indexOf(a)),
        autoplay: autoplay,
        muted: muted,
        poster: true,
      );
      // A tall one gets narrower, and stays whole.
      if (maxHeight.isFinite) {
        tile = Align(
          alignment: Alignment.centerLeft,
          heightFactor: 1,
          child: ConstrainedBox(
              constraints: BoxConstraints(maxHeight: maxHeight), child: tile),
        );
      }
      if (caption == null) return tile;
      final theme = Theme.of(context);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          tile,
          // The viewer shows the whole text of long captions.
          InkWell(
            borderRadius: BorderRadius.circular(UiTokens.radiusSm),
            onTap: () => onOpen(attachments.indexOf(a)),
            child: Padding(
              padding: EdgeInsets.fromLTRB(edge ? 14 : 4, 8, edge ? 14 : 4, 2),
              child: Text(
                caption,
                maxLines: 4,
                overflow: TextOverflow.ellipsis,
                style: theme.textTheme.bodySmall
                    ?.copyWith(color: theme.colorScheme.onSurfaceVariant),
              ),
            ),
          ),
        ],
      );
    }

    Widget tile(int i) => Stack(
          fit: StackFit.expand,
          children: [
            InlineMediaTile(
              url: resolveUrl(display[i].url),
              mediaType: display[i].mediaType,
              blurhash: display[i].blurhash,
              description: display[i].description,
              previewUrl: display[i].previewUrl,
              pageUrl: display[i].pageUrl,
              // The last tile may carry the "+N" of the hidden media.
              caption: i == display.length - 1 && items.length > display.length
                  ? null
                  : display[i].caption,
              cacheWidth: cacheWidth,
              borderRadius: radius,
              heroTag: (heroScope, attachments.indexOf(display[i])),
              onOpen: () => onOpen(attachments.indexOf(display[i])),
              muted: muted,
              poster: true,
            ),
            if (i == display.length - 1 && items.length > display.length)
              // The tap goes through to the tile.
              IgnorePointer(
                child: Container(
                  decoration: BoxDecoration(
                    color: Colors.black.withAlpha(120),
                    borderRadius: BorderRadius.circular(radius),
                  ),
                  alignment: Alignment.center,
                  child: Text(
                    '+${items.length - display.length}',
                    style: const TextStyle(
                        color: Colors.white,
                        fontWeight: FontWeight.w700,
                        fontSize: UiTokens.textDisplay),
                  ),
                ),
              ),
          ],
        );
    final gap = edge ? 2.0 : 6.0;
    Widget column(List<int> tiles) => Expanded(
          child: Column(
            spacing: gap,
            children: [for (final i in tiles) Expanded(child: tile(i))],
          ),
        );
    // Two side by side, three with a tall one first, four in a square.
    return LayoutBuilder(
      builder: (context, box) => SizedBox(
        height: math.min(maxHeight, box.maxWidth / (count == 4 ? 1 : 4 / 3)),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: gap,
          children: switch (count) {
            2 => [
                column([0]),
                column([1])
              ],
            3 => [
                column([0]),
                column([1, 2])
              ],
            _ => [
                column([0, 2]),
                column([1, 3])
              ],
          },
        ),
      ),
    );
  }
}

class _NoteContent extends StatelessWidget {
  const _NoteContent(
      {required this.appState,
      required this.html,
      required this.size,
      required this.onTapUrl});

  final AppState appState;
  final String html;
  final double size;
  final FutureOr<bool> Function(String url) onTapUrl;

  @override
  Widget build(BuildContext context) {
    return HtmlWidget(
      html,
      textStyle: TextStyle(fontSize: size),
      // Only very long posts are laid out later: a short one must not show a
      // spinner first and then push the page down.
      enableCaching: true,
      customStylesBuilder: htmlLinkStyles(context),
      onTapUrl: onTapUrl,
      customWidgetBuilder: (element) {
        if (element.localName != 'a') return null;
        final href = element.attributes['href']?.trim() ?? '';
        if (href.isEmpty) return null;
        final isMention = element.classes.contains('mention') ||
            element.classes.contains('u-url');
        if (!isMention) return null;
        // Prefer "mention-like" text (e.g. @user@host)
        final label = element.text.trim();
        if (label.isEmpty || !label.startsWith('@')) return null;
        // Inside the line: a bare widget would break the sentence in blocks.
        return InlineCustomWidget(
          alignment: PlaceholderAlignment.middle,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 2),
            child:
                MentionPill(appState: appState, actorUrl: href, label: label),
          ),
        );
      },
    );
  }
}

class _ContentWarning extends StatelessWidget {
  const _ContentWarning({
    required this.titleHtml,
    required this.open,
    required this.onToggle,
    required this.child,
  });

  final String titleHtml;
  final bool open;
  final VoidCallback onToggle;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        color:
            Theme.of(context).colorScheme.surfaceContainerHighest.withAlpha(90),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      padding: const EdgeInsets.all(10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                  child: HtmlWidget(titleHtml,
                      enableCaching: true,
                      customStylesBuilder: htmlLinkStyles(context))),
              TextButton(
                onPressed: onToggle,
                child: Text(open
                    ? context.l10n.noteHideContent
                    : context.l10n.noteShowContent),
              ),
            ],
          ),
          if (open) ...[
            const SizedBox(height: 8),
            child,
          ],
        ],
      ),
    );
  }
}

/// Hashtag rendered as an inline link: lighter than a chip, so a post with
/// several tags does not turn into a wall of buttons.
class _HashtagLink extends StatelessWidget {
  const _HashtagLink({required this.tag, required this.onTap});

  final String tag;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Semantics(
      button: true,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(UiTokens.radiusSm),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: Text(
            '#$tag',
            style: TextStyle(
              color: scheme.primary,
              fontWeight: FontWeight.w600,
              fontSize: UiTokens.textLabel,
            ),
          ),
        ),
      ),
    );
  }
}
