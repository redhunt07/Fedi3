/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Posts around a post: quoted, before and after it.
part of '../note_card.dart';

/// The post that a reply answers, above the reply. Opens the conversation.
/// Without the post, which may not have reached this device, it names whom the
/// reply answers.
class _ReplyContext extends StatelessWidget {
  const _ReplyContext({
    required this.inReplyTo,
    required this.parent,
    required this.onOpen,
  });

  final String inReplyTo;
  final Note? parent;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    if (parent case final parent?) {
      return QuotedPostCard.above(
          note: parent, label: l.noteInReplyTo, onTap: onOpen);
    }
    final color = Theme.of(context).colorScheme.onSurfaceVariant;
    return InkWell(
      borderRadius: BorderRadius.circular(UiTokens.radiusInput),
      onTap: onOpen,
      child: Padding(
        padding: const EdgeInsets.only(bottom: 10),
        child: Row(
          children: [
            SizedBox(
                width: 40,
                child: Icon(Icons.reply_rounded, size: 18, color: color)),
            const SizedBox(width: 12),
            Flexible(
              child: Text(
                '${l.noteInReplyTo} ${replyTargetLabel(inReplyTo)}',
                style: TextStyle(
                    color: color,
                    fontWeight: FontWeight.w500,
                    fontSize: UiTokens.textMeta),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            Icon(Icons.chevron_right_rounded, size: 18, color: color),
          ],
        ),
      ),
    );
  }
}

/// The first replies under a post of a feed, and the way to all of them.
class _InlineReplies extends StatelessWidget {
  const _InlineReplies({
    required this.appState,
    required this.post,
    required this.count,
    required this.show,
    required this.loading,
    required this.looking,
    required this.thread,
    required this.onToggle,
    required this.onFold,
    required this.onOpen,
  });

  /// Replies shown under the post: the others are in the conversation.
  static const shown = 10;

  /// How far down the conversation is read for them.
  static const levels = 4;

  final AppState appState;
  final Note post;
  final int count;
  final bool show;
  final bool loading;

  /// Asking the servers of the conversation for more.
  final bool looking;
  final Conversation thread;
  final VoidCallback onToggle;
  final void Function(String id) onFold;

  /// Opens the whole conversation.
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final quiet = TextButton.styleFrom(
      padding: EdgeInsets.zero,
      minimumSize: const Size(0, 32),
      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      foregroundColor: scheme.onSurfaceVariant,
      textStyle: Theme.of(context)
          .textTheme
          .labelMedium
          ?.copyWith(fontWeight: FontWeight.w600),
    );
    final entries = show
        ? thread.entriesUnder(post.id,
            // One step less than the page: here the post has a margin already.
            maxLevel: ThreadRow.maxLevel(context) - 1)
        : const <ThreadEntry>[];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        TextButton.icon(
          onPressed: onToggle,
          style: quiet,
          icon: Icon(
              show ? Icons.expand_less_rounded : Icons.expand_more_rounded,
              size: 18),
          label: Text(show ? l.noteHideReplies : l.noteRepliesShow(count)),
        ),
        if (show) ...[
          for (final entry in entries.take(shown))
            ThreadRow(
              key: ValueKey(entry.id),
              appState: appState,
              entry: entry,
              side: 0,
              author: post.attributedTo,
              answered: thread.authorAnswered(entry.id),
              onFold: () => onFold(entry.id),
            ),
          if (entries.isEmpty || looking)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 6),
              child: Text(
                  loading
                      ? l.noteLoadingReplies
                      : looking
                          ? l.threadLookingForReplies
                          : l.noteRepliesNone,
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textMeta)),
            ),
          if (entries.isNotEmpty)
            TextButton.icon(
              onPressed: onOpen,
              style: quiet.copyWith(
                  foregroundColor: WidgetStatePropertyAll(scheme.primary)),
              icon: const Icon(Icons.forum_outlined, size: 18),
              label: Text(l.noteOpenConversation),
            ),
        ],
      ],
    );
  }
}

/// Short, human label for the target of a reply: `@user@host` when the object
/// URL names its author (Mastodon, Misskey, Fedi3 layouts), else the host.
String replyTargetLabel(String url) {
  final uri = Uri.tryParse(url.trim());
  if (uri == null || uri.host.isEmpty) return url;
  final segments = uri.pathSegments.where((s) => s.isNotEmpty).toList();
  for (var i = 0; i < segments.length; i++) {
    final seg = segments[i];
    if (seg.startsWith('@') && seg.length > 1) {
      return '@${seg.substring(1)}@${uri.host}';
    }
    if ((seg == 'users' || seg == 'u') && i + 1 < segments.length) {
      return '@${segments[i + 1]}@${uri.host}';
    }
  }
  return uri.host;
}

/// Who is behind a number of the post, shown under it: the people who liked or
/// boosted it or gave it an emoji, or the posts that quote it.
class _InteractionList extends StatelessWidget {
  const _InteractionList({
    super.key,
    required this.appState,
    required this.title,
    required this.count,
    required this.onClose,
    required this.onOpenProfile,
    this.people,
    this.posts,
  });

  final AppState appState;
  final Widget title;

  /// People that the server of the post counts: it does not always say who.
  final int count;
  final VoidCallback onClose;
  final void Function(String actorUrl) onOpenProfile;

  /// Addresses of the accounts, for likes and boosts.
  final Future<List<String>>? people;

  /// The quoting posts, oldest first.
  final Future<List<TimelineItem>>? posts;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final caption =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    Widget waiting(AsyncSnapshot<Object?> snap, bool empty) {
      final text = snap.hasError
          ? l.err('${snap.error}')
          : snap.connectionState != ConnectionState.done
              ? l.noteLoadingReplies
              : empty
                  ? l.listNoItems
                  : null;
      return text == null
          ? const SizedBox.shrink()
          : Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(text,
                  style: snap.hasError
                      ? caption.copyWith(color: scheme.error)
                      : caption),
            );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Expanded(
              child: Align(
                alignment: Alignment.centerLeft,
                child: DefaultTextStyle.merge(
                    style: Theme.of(context)
                        .textTheme
                        .labelLarge
                        ?.copyWith(fontWeight: FontWeight.w700),
                    child: title),
              ),
            ),
            IconButton(
              tooltip: l.activityCancel,
              visualDensity: VisualDensity.compact,
              icon: const Icon(Icons.close_rounded, size: 18),
              onPressed: onClose,
            ),
          ],
        ),
        if (posts != null) Text(l.noteInteractionsLocal, style: caption),
        if (people != null)
          FutureBuilder<List<String>>(
            future: people,
            builder: (context, snap) {
              final urls = snap.data ?? const <String>[];
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  waiting(snap, urls.isEmpty && count == 0),
                  for (final url in urls)
                    FutureBuilder<ActorProfile?>(
                      future: ActorRepository.instance.getActor(url),
                      builder: (context, actor) {
                        final profile = actor.data;
                        final name =
                            profile?.displayName.trim().isNotEmpty == true
                                ? profile!.displayName
                                : replyTargetLabel(url);
                        return ListTile(
                          dense: true,
                          contentPadding: EdgeInsets.zero,
                          leading: _Avatar(
                            url: profile?.iconUrl ?? '',
                            size: 28,
                            showStatus: true,
                            statusKey: profile?.statusKey,
                          ),
                          title: Text(name, overflow: TextOverflow.ellipsis),
                          subtitle: Text(replyTargetLabel(url),
                              overflow: TextOverflow.ellipsis),
                          onTap: () => onOpenProfile(url),
                        );
                      },
                    ),
                  if (snap.hasData && count > urls.length)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 6),
                      child: Text(l.noteInteractionsMore(count - urls.length),
                          style: caption),
                    ),
                ],
              );
            },
          ),
        if (posts != null)
          FutureBuilder<List<TimelineItem>>(
            future: posts,
            builder: (context, snap) {
              final quotes = snap.data ?? const <TimelineItem>[];
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  waiting(snap, quotes.isEmpty),
                  for (final quote in quotes)
                    NoteCard(
                      key: ValueKey(quote.note.id),
                      appState: appState,
                      item: quote,
                      style: PostStyle.reply,
                      leading: 0,
                    ),
                ],
              );
            },
          ),
      ],
    );
  }
}
