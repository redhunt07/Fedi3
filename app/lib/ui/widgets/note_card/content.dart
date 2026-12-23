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
  });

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
    final dpr = MediaQuery.of(context).devicePixelRatio;

    if (count == 1) {
      final a = display.first;
      final caption = a.caption;
      final tile = InlineMediaTile(
        url: resolveUrl(a.url),
        mediaType: a.mediaType,
        aspectRatio: a.aspectRatio,
        blurhash: a.blurhash,
        description: a.description,
        cacheWidth: (700 * dpr).round(),
        borderRadius: 12,
        onOpen: () => onOpen(attachments.indexOf(a)),
        autoplay: autoplay,
        muted: muted,
        poster: true,
      );
      if (caption == null) return tile;
      final theme = Theme.of(context);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          tile,
          // The viewer shows the whole text of long captions.
          InkWell(
            borderRadius: BorderRadius.circular(8),
            onTap: () => onOpen(attachments.indexOf(a)),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(4, 6, 4, 2),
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

    return GridView.count(
      crossAxisCount: 2,
      mainAxisSpacing: 6,
      crossAxisSpacing: 6,
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      children: [
        for (var i = 0; i < display.length; i++)
          Stack(
            fit: StackFit.expand,
            children: [
              InlineMediaTile(
                url: resolveUrl(display[i].url),
                mediaType: display[i].mediaType,
                blurhash: display[i].blurhash,
                description: display[i].description,
                // The last tile may carry the "+N" of the hidden media.
                caption:
                    i == display.length - 1 && items.length > display.length
                        ? null
                        : display[i].caption,
                cacheWidth: (350 * dpr).round(),
                borderRadius: 12,
                onOpen: () => onOpen(attachments.indexOf(display[i])),
                autoplay: autoplay,
                muted: muted,
                poster: true,
              ),
              if (i == display.length - 1 && items.length > display.length)
                Container(
                  decoration: BoxDecoration(
                    color: Colors.black.withAlpha(120),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  alignment: Alignment.center,
                  child: Text(
                    '+${items.length - display.length}',
                    style: const TextStyle(
                        fontWeight: FontWeight.w800, fontSize: 18),
                  ),
                ),
            ],
          ),
      ],
    );
  }
}

class _NoteContent extends StatelessWidget {
  const _NoteContent(
      {required this.appState, required this.html, required this.onTapUrl});

  final AppState appState;
  final String html;
  final FutureOr<bool> Function(String url) onTapUrl;

  @override
  Widget build(BuildContext context) {
    return HtmlWidget(
      html,
      // Only very long posts are laid out later: a short one must not show a
      // spinner first and then push the page down.
      enableCaching: true,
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
        return Padding(
          padding: const EdgeInsets.only(right: 4, bottom: 2),
          child: MentionPill(appState: appState, actorUrl: href, label: label),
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
        borderRadius: BorderRadius.circular(12),
      ),
      padding: const EdgeInsets.all(10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(child: HtmlWidget(titleHtml, enableCaching: true)),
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
        borderRadius: BorderRadius.circular(8),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: Text(
            '#$tag',
            style: TextStyle(
              color: scheme.primary,
              fontWeight: FontWeight.w600,
              fontSize: 14,
            ),
          ),
        ),
      ),
    );
  }
}
