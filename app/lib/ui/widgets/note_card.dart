/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart' show DateFormat;
import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';

import '../theme/ui_tokens.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/interaction.dart';
import '../../model/note_models.dart';
import '../../model/conversation.dart';
import '../../model/profile_style.dart';
import '../../state/note_edits.dart';
import '../../state/pinned_posts.dart';
import '../../state/post_updates.dart';
import '../../services/actor_repository.dart';
import '../../services/translation_service.dart';
import '../../state/app_state.dart';
import '../screens/compose_screen.dart';
import '../screens/profile_screen.dart';
import '../screens/search_screen.dart';
import '../screens/translation_settings_screen.dart';
import '../screens/note_detail_screen.dart';
import '../screens/media_viewer_screen.dart';
import '../utils/html_links.dart';
import '../utils/open_url.dart';
import '../utils/time_ago.dart';
import '../utils/media_url.dart';
import '../utils/note_text.dart';
import '../utils/post_layout.dart';
import 'account_moderation.dart';
import 'actor_hover_card.dart';
import 'avatar_frame.dart';
import 'custom_emoji_text.dart';
import 'double_tap_heart.dart';
import 'inline_media_tile.dart';
import 'feed_order.dart';
import 'instance_badge.dart';
import 'link_preview_card.dart';
import 'mention_pill.dart';
import 'muted_words_editor.dart';
import 'poll_view.dart';
import 'reaction_picker.dart';
import 'quoted_post_card.dart';
import 'reply_composer.dart';
import 'status_avatar.dart';
import 'thread_tree.dart';
import '../../state/reaction_store.dart';
import '../../state/emoji_store.dart';
import '../../state/note_flags_store.dart';
import '../../state/saved_notes_store.dart';
import 'fedi3_ui.dart';
import 'network_picture.dart';

part 'note_card/content.dart';
part 'note_card/frame.dart';
part 'note_card/reactions.dart';
part 'note_card/thread.dart';

/// How a post is shown.
enum PostStyle {
  /// In a list of posts, with the post it answers and the way to its replies.
  feed,

  /// The post a conversation was opened on.
  focused,

  /// Before the focused post, on the way to it.
  above,

  /// One of the replies.
  reply,
}

/// A post of a timeline or of a conversation.
class NoteCard extends StatelessWidget {
  const NoteCard({
    super.key,
    required this.appState,
    required this.item,
    this.style = PostStyle.feed,
    this.showRawFallback = false,
    this.rawActivity,
    this.leading,
    this.answered,
    this.isAuthor = false,
  });

  /// Measures of a [PostStyle.reply], for who draws the lines around it.
  static const replyAvatar = 32.0;
  static const replyTop = 10.0;
  static const replyGap = 10.0;

  final AppState appState;
  final TimelineItem item;
  final PostStyle style;
  final bool showRawFallback;
  final Map<String, dynamic>? rawActivity;

  /// Space on the left of a reply, which grows with its level.
  final double? leading;

  /// `@user@host` of whom a reply answers, where the lines do not say it.
  final String? answered;

  /// A reply of who started the conversation.
  final bool isAuthor;

  /// What the card loads and what the user opens belong to one post: a list that
  /// puts another post in the same place gets a new card.
  @override
  Widget build(BuildContext context) => _NoteCardBody(
        key: ValueKey((item.note.id, item.boostedBy)),
        appState: appState,
        item: item,
        style: style,
        showRawFallback: showRawFallback,
        rawActivity: rawActivity,
        leading: leading,
        answered: answered,
        isAuthor: isAuthor,
      );
}

class _NoteCardBody extends StatefulWidget {
  const _NoteCardBody({
    required super.key,
    required this.appState,
    required this.item,
    required this.style,
    required this.showRawFallback,
    required this.rawActivity,
    required this.leading,
    required this.answered,
    required this.isAuthor,
  });

  final AppState appState;
  final TimelineItem item;
  final PostStyle style;
  final bool showRawFallback;
  final Map<String, dynamic>? rawActivity;
  final double? leading;
  final String? answered;
  final bool isAuthor;

  @override
  State<_NoteCardBody> createState() => _NoteCardState();
}

class _NoteCardState extends State<_NoteCardBody> {
  ActorProfile? _noteActor;
  ActorProfile? _boostActor;

  /// Names the photos of this card, so that each opens from its own place.
  final Object _heroScope = Object();
  late final List<StreamSubscription<String>> _here;
  PostUpdate? _shownUpdate;
  bool _showRaw = false;
  bool _replying = false;
  bool _showReplies = false;
  bool _repliesLoading = false;

  /// The servers of the conversation are being asked.
  bool _repliesLooking = false;
  final _thread = Conversation();

  /// The list open under the post: 'Like', 'Announce', 'EmojiReact' (then of
  /// one emoji) or 'quotes'.
  String? _listOpen;
  String? _listContent;
  Future<List<String>>? _listPeople;
  Future<List<TimelineItem>>? _listPosts;

  bool _cwOpen = false;

  /// Post that [_previewUrl] was read from: the card is rebuilt often.
  Note? _previewNote;
  String? _previewUrl;

  String _resolveMediaUrl(String url) {
    return resolveLocalMediaUrl(widget.appState.config, url);
  }

  String _rawActivitySummary(Map<String, dynamic>? raw) {
    if (raw == null) return '';
    final type = (raw['type'] as String?)?.trim() ?? '';
    final actor = (raw['actor'] as String?)?.trim() ?? '';
    final obj = raw['object'];
    var objId = '';
    if (obj is String) {
      objId = obj.trim();
    } else if (obj is Map) {
      objId = (obj['id'] as String?)?.trim() ??
          (obj['url'] as String?)?.trim() ??
          '';
    }
    final parts = <String>[];
    if (type.isNotEmpty) parts.add(type);
    if (actor.isNotEmpty) parts.add(actor);
    if (objId.isNotEmpty && objId != actor) parts.add(objId);
    return parts.join(' • ');
  }

  bool _myReactionsLoading = false;
  String? _myLikeId;
  String? _myAnnounceId;
  final Map<String, String> _myEmojiIds = {};
  bool _bookmarked = false;
  bool _muted = false;
  bool _translationLoading = false;
  bool _translationVisible = false;
  String? _translatedText;
  String? _translationSource;
  String? _translationError;

  /// The error is about the settings of the translation, not about this post.
  bool _translationSetup = false;

  @override
  void initState() {
    super.initState();
    NoteEdits.changes.addListener(_onEdit);
    PostUpdates.changes.addListener(_onUpdate);
    _shownUpdate = _update;
    _here = [
      PostUpdates.answeredHere.listen(_onAnswered),
      PostUpdates.reactedHere.listen(_onReacted),
    ];
    _loadActors();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final cfg = widget.appState.config;
      if (cfg == null) return;
      final api = CoreApi(config: cfg);
      final note = widget.item.note;
      EmojiStore.addAll(note.emojis);
      _loadFlags(note.id);
      if (widget.appState.isRunning) {
        if (_isOwner(note)) PinnedPosts.instance.load(api);
        _loadMyReactions(api, note.id);
      }
    });
  }

  void _onEdit() => setState(() {});

  void _onUpdate() {
    // Most of the news are about other posts.
    final update = _update;
    if (!identical(update, _shownUpdate)) setState(() => _shownUpdate = update);
  }

  /// A reply sent from here shows under the post at once.
  void _onAnswered(String id) {
    final config = widget.appState.config;
    if (id != widget.item.note.id ||
        config == null ||
        widget.style != PostStyle.feed) {
      return;
    }
    setState(() => _showReplies = true);
    _loadReplies(CoreApi(config: config), network: false);
  }

  void _onReacted(String id) {
    final config = widget.appState.config;
    if (id != widget.item.note.id || config == null || _reacting) return;
    _loadMyReactions(CoreApi(config: config), id);
  }

  @override
  void dispose() {
    NoteEdits.changes.removeListener(_onEdit);
    PostUpdates.changes.removeListener(_onUpdate);
    for (final listener in _here) {
      listener.cancel();
    }
    super.dispose();
  }

  Future<void> _loadActors() async {
    final noteActor = widget.item.note.attributedTo.trim();
    if (noteActor.isNotEmpty) {
      final p = await ActorRepository.instance.getActor(noteActor);
      if (mounted) setState(() => _noteActor = p);
    }
    final booster = widget.item.boostedBy.trim();
    if (booster.isNotEmpty && booster != noteActor) {
      final p = await ActorRepository.instance.getActor(booster);
      if (mounted) setState(() => _boostActor = p);
    }
  }

  /// A tap on a link inside the text of a post: a hashtag opens its page, a
  /// profile its profile, and any other address leaves to the browser.
  FutureOr<bool> _onTapContentUrl(BuildContext context, String url) {
    final tag = hashtagFromUrl(url);
    if (tag != null) {
      _openHashtag(context, tag);
      return true;
    }
    if (looksLikeActorUrl(url)) {
      _openProfile(context, url);
      return true;
    }
    return UrlPolicy.handleTap(url);
  }

  void _openHashtag(BuildContext context, String tag) {
    Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) => SearchScreen(
          appState: widget.appState,
          initialQuery: '#$tag',
          initialTab: SearchTab.posts,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final cfg = widget.appState.config!;
    final api = CoreApi(config: cfg);
    final canAct = widget.appState.isRunning;

    final note = NoteEdits.latest(widget.item.note);
    if (note.isExpired) return const SizedBox.shrink();
    final style = widget.style;
    final replyCount = _update?.replies ?? note.replyCount;
    final hasReplies = style == PostStyle.feed && !_muted && replyCount > 0;
    final isDeleted = NoteEdits.isDeleted(note.id);
    final isOwner = _isOwner(note);
    final stats = _stats;
    final content = _injectCustomEmoji(note.contentHtml, note.emojis);
    // Hashtags that already appear in the text are shown there (clickable), not
    // again in the row below, so a post never lists the same tag twice.
    final inlineText = noteHtmlToPlainText(note.contentHtml).toLowerCase();
    final chipTags = [
      for (final tag in note.hashtags)
        if (!inlineText.contains('#${tag.toLowerCase()}')) tag,
    ];
    if (!identical(_previewNote, note)) {
      _previewNote = note;
      _previewUrl = firstLinkedPage(note.contentHtml, exclude: {
        for (final a in note.attachments) ...[
          a.url.trim(),
          if (a.pageUrl case final page?) page,
        ],
      });
    }
    final previewUrl = _previewUrl;
    final display =
        _noteActor?.displayName ?? _fallbackActorLabel(note.attributedTo);
    final handle =
        _handleLabel(note.attributedTo, _noteActor?.preferredUsername);
    final target = ModerationTarget(
      actor: note.attributedTo,
      name: handle.isEmpty ? display : handle,
      posts: [if (note.id.isNotEmpty) note.id],
    );
    final scheme = Theme.of(context).colorScheme;
    final shouldCw = note.sensitive || note.summary.isNotEmpty;
    final cwTitle = note.summary.isNotEmpty
        ? note.summary
        : context.l10n.noteContentWarning;

    // Phones: posts run edge to edge, a thin line apart, and photos take the
    // whole width. Computers keep one card per post.
    final edge = postsEdgeToEdge(context);
    final side = edge ? 14.0 : 18.0;
    // In a conversation the picture of the author has a column of its own, where
    // the lines between the posts run.
    final beside = style == PostStyle.reply || style == PostStyle.above;
    final compact = style == PostStyle.reply;
    final textSize = style == PostStyle.focused ? 17.0 : UiTokens.textBody;
    final hideMedia = note.sensitive && !_cwOpen;
    final canReact = canAct && !isDeleted && note.attributedTo.isNotEmpty;
    final like = canReact
        ? () => _toggleLike(context, api, note.id, note.attributedTo)
        : null;
    final canQuote =
        canAct && !isDeleted && !note.isVisual && note.interaction.canQuote;

    final boostLine = [
      if (_boostActor != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Row(
            children: [
              const SizedBox(width: 22),
              const Icon(Icons.repeat, size: 16, color: Color(UiTokens.boost)),
              const SizedBox(width: 8),
              Expanded(
                child: CustomEmojiText(
                  widget.item.alsoBoostedBy == 0
                      ? context.l10n.noteBoostedBy(_boostActor!.displayName)
                      : context.l10n.noteBoostedByMany(
                          _boostActor!.displayName, widget.item.alsoBoostedBy),
                  emojis: _boostActor!.emojis,
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontWeight: FontWeight.w600,
                      fontSize: UiTokens.textCaption),
                ),
              ),
            ],
          ),
        ),
    ];
    final menu = PopupMenuButton<Object>(
      tooltip: context.l10n.noteMoreActions,
      padding: compact ? EdgeInsets.zero : const EdgeInsets.all(8),
      iconSize: compact ? 18 : null,
      icon: Icon(Icons.more_horiz_rounded, color: scheme.onSurfaceVariant),
      onSelected: (value) {
        switch (value) {
          case final AccountAction action:
            runAccountAction(context, widget.appState, action, target);
          case 'edit':
            _editNote(context, api, note);
          case 'delete':
            _deleteNote(context, api, note);
          case 'link':
            _copyLink(context, note.id);
          case 'translate':
            _toggleTranslate(context, note.contentHtml);
          case 'quote':
            _quoteNote(context, note);
          case 'bookmark':
            _toggleFlag(context, 'bookmark', note.id);
          case 'pin':
            _togglePin(context, api, note.id);
          case 'mute':
            _toggleFlag(context, 'mute', note.id);
          case 'words':
            showMutedWords(context, widget.appState, hashtags: note.hashtags);
          case (final String tag, final bool muted):
            setWordMuted(context, widget.appState, tag, muted);
          case 'why':
            showRankReasons(context, widget.rawActivity!);
          case 'raw':
            setState(() => _showRaw = !_showRaw);
        }
      },
      itemBuilder: (context) => [
        if (canAct && isOwner && !isDeleted) ...[
          PopupMenuItem(
              value: 'edit',
              child: MenuRow(
                  icon: Icons.edit_outlined, label: context.l10n.noteEdit)),
          PopupMenuItem(
              value: 'delete',
              child: MenuRow(
                  icon: Icons.delete_outline_rounded,
                  label: context.l10n.noteDelete,
                  danger: true)),
          const PopupMenuDivider(),
        ],
        PopupMenuItem(
          value: 'translate',
          child: MenuRow(
              icon: Icons.translate_rounded, label: context.l10n.noteTranslate),
        ),
        if (note.id.isNotEmpty)
          PopupMenuItem(
            value: 'link',
            child: MenuRow(
                icon: Icons.link_rounded, label: context.l10n.noteCopyLink),
          ),
        if (hasRankReasons(widget.rawActivity))
          PopupMenuItem(
            value: 'why',
            child: MenuRow(
                icon: Icons.help_outline_rounded, label: context.l10n.rankWhy),
          ),
        if (compact) ...[
          if (canQuote)
            PopupMenuItem(
              value: 'quote',
              child: MenuRow(
                  icon: Icons.format_quote_rounded,
                  label: context.l10n.quoteAction),
            ),
          PopupMenuItem(
            value: 'bookmark',
            child: MenuRow(
                icon: _bookmarked
                    ? Icons.bookmark_rounded
                    : Icons.bookmark_border_rounded,
                label: _bookmarked
                    ? context.l10n.noteUnbookmark
                    : context.l10n.noteBookmark),
          ),
        ],
        if (canAct && isOwner && !isDeleted && _isPublic)
          PopupMenuItem(
            value: 'pin',
            child: MenuRow(
                icon: Icons.push_pin_outlined,
                label: PinnedPosts.instance.contains(note.id)
                    ? context.l10n.noteUnpin
                    : context.l10n.notePin),
          ),
        PopupMenuItem(
          value: 'mute',
          child: MenuRow(
              icon: Icons.notifications_off_outlined,
              label: _muted ? context.l10n.noteUnmute : context.l10n.noteMute),
        ),
        if (widget.showRawFallback && widget.rawActivity != null)
          PopupMenuItem(
            value: 'raw',
            child: MenuRow(
                icon: Icons.data_object_rounded,
                label: _showRaw
                    ? context.l10n.activityHideRaw
                    : context.l10n.activityViewRaw),
          ),
        if (canAct && !isOwner && note.attributedTo.isNotEmpty) ...[
          const PopupMenuDivider(),
          ...mutedWordMenuEntries(context, note.hashtags),
          ...accountMenuEntries(context, target),
        ],
      ],
    );
    final body = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (isDeleted)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 8),
            child: Text(
              context.l10n.noteDeleted,
              style: TextStyle(
                  color:
                      Theme.of(context).colorScheme.onSurface.withAlpha(160)),
            ),
          )
        else ...[
          if (shouldCw)
            _ContentWarning(
              titleHtml: _injectCustomEmoji(cwTitle, note.emojis),
              open: _cwOpen,
              onToggle: () => setState(() => _cwOpen = !_cwOpen),
              child: _NoteContent(
                appState: widget.appState,
                html: content,
                size: textSize,
                onTapUrl: (url) => _onTapContentUrl(context, url),
              ),
            )
          else if (content.isNotEmpty)
            _NoteContent(
              appState: widget.appState,
              html: content,
              size: textSize,
              onTapUrl: (url) => _onTapContentUrl(context, url),
            )
          // A media-only post (a reel or a photo without caption) is
          // supported: the attachments below are its content.
          else if (widget.showRawFallback && note.attachments.isEmpty)
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(context.l10n.activityUnsupported),
                Builder(
                  builder: (context) {
                    final summary = _rawActivitySummary(widget.rawActivity);
                    if (summary.isEmpty) return const SizedBox.shrink();
                    return Padding(
                      padding: const EdgeInsets.only(top: 4),
                      child: Text(
                        summary,
                        style: TextStyle(
                          fontSize: UiTokens.textCaption,
                          color: Theme.of(context)
                              .colorScheme
                              .onSurface
                              .withAlpha(170),
                        ),
                      ),
                    );
                  },
                ),
              ],
            )
          else
            const SizedBox.shrink(),
          if (note.poll case final poll? when !shouldCw || _cwOpen)
            Padding(
              padding: const EdgeInsets.only(top: 10),
              child: PollView(
                noteId: note.id,
                poll: poll,
                own: isOwner,
                api: canAct ? api : null,
              ),
            ),
        ],
        if (chipTags.isNotEmpty) ...[
          const SizedBox(height: 8),
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              for (final tag in chipTags)
                _HashtagLink(
                  tag: tag,
                  onTap: () => _openHashtag(context, tag),
                ),
            ],
          ),
        ],
        if (_translationVisible && _translatedText != null) ...[
          const SizedBox(height: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
            decoration: BoxDecoration(
              color: Theme.of(context)
                  .colorScheme
                  .surfaceContainerHighest
                  .withAlpha(140),
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              border: Border.all(
                  color: Theme.of(context)
                      .colorScheme
                      .outlineVariant
                      .withAlpha(120)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (_translationSource != null &&
                    _translationSource!.isNotEmpty)
                  Text(
                    context.l10n.noteTranslatedFrom(_translationSource!),
                    style: TextStyle(
                        color: Theme.of(context)
                            .colorScheme
                            .onSurface
                            .withAlpha(160),
                        fontSize: UiTokens.textCaption),
                  ),
                if (_translationSource != null &&
                    _translationSource!.isNotEmpty)
                  const SizedBox(height: 6),
                Text(_translatedText!,
                    style: const TextStyle(fontSize: UiTokens.textLabel)),
                const SizedBox(height: 6),
                Align(
                  alignment: Alignment.centerRight,
                  child: TextButton(
                    onPressed: () =>
                        setState(() => _translationVisible = false),
                    child: Text(context.l10n.noteShowOriginal),
                  ),
                ),
              ],
            ),
          ),
        ],
        if (_translationError != null && !_translationVisible) ...[
          const SizedBox(height: 8),
          Text(
            _translationError!,
            style: TextStyle(
                color: Theme.of(context).colorScheme.error,
                fontSize: UiTokens.textCaption),
          ),
          // What is missing is set in one page: lead there.
          if (_translationSetup)
            TextButton(
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: EdgeInsets.zero,
                alignment: Alignment.centerLeft,
              ),
              onPressed: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                      builder: (_) => TranslationSettingsScreen(
                          appState: widget.appState))),
              child: Text(context.l10n.noteTranslateOpenSettings),
            ),
        ],
        if (previewUrl != null && !isDeleted) ...[
          const SizedBox(height: 10),
          LinkPreviewCard(url: previewUrl),
        ],
        if (!isDeleted)
          if (_quotedNote() case final quoted?) ...[
            const SizedBox(height: 10),
            QuotedPostCard(
              note: quoted,
              onTap: () => _openQuoted(context, quoted),
            ),
          ],
      ],
    );
    Widget? media;
    if (note.attachments.isNotEmpty && !hideMedia) {
      media = DoubleTapHeart(
        onLike: like == null
            ? null
            : () {
                if (_myLikeId == null) like();
              },
        child: _AttachmentsGrid(
          attachments: note.attachments,
          edge: edge,
          heroScope: _heroScope,
          onOpen: (index) {
            final safe = index.clamp(0, note.attachments.length - 1);
            Navigator.of(context).push(
              mediaViewerRoute(
                MediaViewerScreen(
                  appState: widget.appState,
                  heroScope: _heroScope,
                  previewCacheWidth: _AttachmentsGrid.previewWidth(
                      context, note.attachments.length),
                  url: note.attachments[safe].url,
                  mediaType: note.attachments[safe].mediaType,
                  attachments: note.attachments,
                  initialIndex: safe,
                ),
              ),
            );
          },
          autoplay: widget.appState.prefs.mediaAutoplay,
          muted: true,
          resolveUrl: _resolveMediaUrl,
        ),
      );
    }
    final footer = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (stats.emojis.isNotEmpty) ...[
          const SizedBox(height: 10),
          _ReactionRow(
            reactions: stats.emojis,
            pictures: {
              for (final emoji in note.emojis)
                emoji.name.trim(): emoji.iconUrl.trim(),
            },
            mine: _myEmojiIds.keys.toSet(),
            small: compact,
            onToggle: canReact
                ? (emoji) => _toggleEmoji(
                    context, api, note.id, note.attributedTo, emoji)
                : null,
            onWho: canAct
                ? (emoji) =>
                    _toggleList(api, note.id, 'EmojiReact', content: emoji)
                : null,
            onAdd: canReact ? () => _addReaction(context, api, note) : null,
          ),
        ],
        const SizedBox(height: 4),
        _PostActions(
          compact: compact,
          liked: _myLikeId != null,
          likeCount: stats.likeCount,
          onLike: like,
          onReact: canReact ? () => _addReaction(context, api, note) : null,
          reacted: _myEmojiIds.isNotEmpty,
          onLikes: canAct ? () => _toggleList(api, note.id, 'Like') : null,
          onBoosts: canAct ? () => _toggleList(api, note.id, 'Announce') : null,
          quoteCount: note.quoteCount,
          onQuotes: canAct ? () => _toggleList(api, note.id, 'quotes') : null,
          // The icon opens the post: its replies, and the box to write one.
          replyCount: replyCount,
          onReply: canAct && note.interaction.canReply
              ? () {
                  final open = !_replying;
                  setState(() => _replying = open);
                  if (hasReplies) _setRepliesShown(api, open);
                }
              : hasReplies
                  ? () => _setRepliesShown(api, !_showReplies)
                  : null,
          replyLimit: _replyLimit(context, note.interaction),
          onQuote: canQuote ? () => _quoteNote(context, note) : null,
          boosted: _myAnnounceId != null,
          boostCount: stats.boostCount,
          onBoost: canAct
              ? () => _toggleBoost(context, api, note.id, note.attributedTo)
              : null,
          saved: _bookmarked,
          onSave: () => _toggleFlag(context, 'bookmark', note.id),
        ),
        if (_listOpen case final open?) ...[
          const SizedBox(height: 4),
          _InteractionList(
            key: ValueKey((open, _listContent)),
            appState: widget.appState,
            title: switch (open) {
              'Like' => Text(context.l10n.noteLikedBy),
              'Announce' => Text(context.l10n.noteBoostsOf),
              'EmojiReact' => _EmojiOrImage(
                  code: _listContent ?? '',
                  url: stats.emojis
                          .where((e) => e.emoji == _listContent)
                          .firstOrNull
                          ?.icon ??
                      '',
                  size: 22),
              _ => Text(context.l10n.noteQuotedBy),
            },
            count: switch (open) {
              'Like' => stats.likeCount,
              'Announce' => stats.boostCount,
              'EmojiReact' => stats.emojis
                      .where((e) => e.emoji == _listContent)
                      .firstOrNull
                      ?.count ??
                  0,
              _ => 0,
            },
            people: _listPeople,
            posts: _listPosts,
            onClose: () => setState(() => _listOpen = null),
            onOpenProfile: (url) => _openProfile(context, url),
          ),
        ],
        if (_replying) ...[
          const SizedBox(height: 8),
          ReplyComposer(
            key: ValueKey(note.id),
            api: api,
            inReplyTo: note.id,
            replyToActor: note.attributedTo,
            onCancel: () => setState(() => _replying = false),
            onSent: () {
              setState(() => _replying = false);
              PostUpdates.answered(widget.item);
            },
          ),
        ],
        if (_muted) ...[
          const SizedBox(height: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            decoration: BoxDecoration(
              color: Theme.of(context)
                  .colorScheme
                  .surfaceContainerHighest
                  .withAlpha(120),
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
            ),
            child: Row(
              children: [
                const Icon(Icons.volume_off, size: 16),
                const SizedBox(width: 8),
                Expanded(
                    child: Text(context.l10n.noteThreadMuted,
                        style: const TextStyle(fontWeight: FontWeight.w700))),
                TextButton(
                  onPressed: () => _toggleFlag(context, 'mute', note.id),
                  child: Text(context.l10n.noteUnmute),
                ),
              ],
            ),
          ),
        ] else if (hasReplies) ...[
          const SizedBox(height: 4),
          _InlineReplies(
            appState: widget.appState,
            post: note,
            count: replyCount,
            show: _showReplies,
            loading: _repliesLoading,
            looking: _repliesLooking,
            thread: _thread,
            onToggle: () => _setRepliesShown(api, !_showReplies),
            onFold: (id) => setState(() {
              if (!_thread.folded.remove(id)) _thread.folded.add(id);
            }),
            onOpen: _openConversation,
          ),
        ],
        if (_showRaw && widget.rawActivity != null)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              const JsonEncoder.withIndent('  ').convert(widget.rawActivity),
              style: TextStyle(
                fontFamily: 'monospace',
                fontSize: UiTokens.textCaption,
                color: Theme.of(context).colorScheme.onSurface.withAlpha(204),
              ),
            ),
          ),
      ],
    );

    final avatarSize = compact ? NoteCard.replyAvatar : 40.0;
    final avatar = _Avatar(
      url: _noteActor?.iconUrl ?? '',
      size: avatarSize,
      showStatus: true,
      statusKey: _noteActor?.statusKey,
      look: _noteActor?.style,
    );
    final time = _formatPublished(context, note.published);
    final quiet =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    void openAuthor() => _openProfile(context, note.attributedTo);
    final name = ActorHoverCard(
      actorUrl: note.attributedTo,
      onTap: openAuthor,
      child: CustomEmojiText(
        display,
        emojis: _noteActor?.emojis ?? const {},
        style: TextStyle(
            fontWeight: FontWeight.w700,
            fontSize: compact ? UiTokens.textLabel : UiTokens.textBody,
            letterSpacing: -0.2),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      ),
    );
    final account = ActorHoverCard(
      actorUrl: note.attributedTo,
      onTap: openAuthor,
      child: Text(handle,
          style: quiet, maxLines: 1, overflow: TextOverflow.ellipsis),
    );
    final when = Text(
      ' · $time',
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
      style: quiet.copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
    );

    if (beside) {
      final top = compact ? NoteCard.replyTop : 12.0;
      return _PostFrame(
        flat: true,
        edge: edge,
        onTap: isDeleted ? null : _openConversation,
        child: Padding(
          padding: EdgeInsets.fromLTRB(
              widget.leading ?? side, top, edge ? 6 : 10, compact ? 2 : 6),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              avatar,
              SizedBox(width: compact ? NoteCard.replyGap : 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (widget.answered case final answered?)
                      Text('${context.l10n.noteInReplyTo} $answered',
                          style: quiet,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis),
                    LayoutBuilder(
                      builder: (context, constraints) {
                        // Far in, or with large text, the name and the time
                        // are what fits: the account is on the profile.
                        final roomy = constraints.maxWidth >
                            MediaQuery.textScalerOf(context).scale(200);
                        return Row(
                          children: [
                            ConstrainedBox(
                              constraints: BoxConstraints(
                                  maxWidth: constraints.maxWidth *
                                      (roomy ? 0.5 : 0.45)),
                              child: name,
                            ),
                            if (widget.isAuthor && roomy) ...[
                              const SizedBox(width: 6),
                              _AuthorTag(text: context.l10n.noteAuthorTag),
                            ],
                            if (roomy) const SizedBox(width: 6),
                            Expanded(
                              child: Row(children: [
                                if (roomy) Flexible(child: account),
                                if (time.isNotEmpty)
                                  if (roomy) when else Flexible(child: when),
                              ]),
                            ),
                            SizedBox.square(dimension: 32, child: menu),
                          ],
                        );
                      },
                    ),
                    Padding(
                      padding: const EdgeInsets.only(right: 8),
                      child: body,
                    ),
                    if (media != null)
                      Padding(
                        padding: const EdgeInsets.only(top: 10, right: 8),
                        child: media,
                      ),
                    Padding(
                      padding: EdgeInsets.only(right: compact ? 0 : 8),
                      child: footer,
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      );
    }

    final focused = style == PostStyle.focused;
    return _PostFrame(
      flat: focused,
      edge: edge,
      onTap: focused || isDeleted ? null : _openConversation,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding:
                EdgeInsets.fromLTRB(side, edge || focused ? 12 : 16, side, 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ...boostLine,
                // In the conversation the post answered is above in full.
                if (note.inReplyTo.isNotEmpty && !focused && !isDeleted)
                  _ReplyContext(
                    inReplyTo: note.inReplyTo,
                    parent: _repliedNote(),
                    onOpen: _openConversation,
                  ),
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    avatar,
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          const SizedBox(height: 2),
                          LayoutBuilder(
                            builder: (context, constraints) => Row(
                              children: [
                                Expanded(child: name),
                                const SizedBox(width: 8),
                                ConstrainedBox(
                                  constraints: BoxConstraints(
                                      maxWidth: constraints.maxWidth * 0.5),
                                  child: InstanceBadge(
                                    actorUrl: note.attributedTo,
                                    isFedi3: isOwner ||
                                        (_noteActor?.isFedi3 ?? false),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(height: 2),
                          Row(
                            children: [
                              Flexible(child: account),
                              if (!focused && time.isNotEmpty) when,
                            ],
                          ),
                        ],
                      ),
                    ),
                    menu,
                  ],
                ),
                const SizedBox(height: 12),
                body,
              ],
            ),
          ),
          if (media != null)
            Padding(
              padding:
                  EdgeInsets.fromLTRB(edge ? 0 : side, 12, edge ? 0 : side, 0),
              child: media,
            ),
          Padding(
            padding: EdgeInsets.fromLTRB(side, 0, side, edge ? 10 : 8),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // The whole date: in a conversation the order of things counts.
                if (focused && time.isNotEmpty) ...[
                  const SizedBox(height: 12),
                  Text(_fullDate(context, note.published), style: quiet),
                ],
                footer,
              ],
            ),
          ),
        ],
      ),
    );
  }

  static String _fullDate(BuildContext context, String published) {
    final at = DateTime.tryParse(published.trim());
    if (at == null) return '';
    final locale = Localizations.localeOf(context).toLanguageTag();
    return DateFormat.yMMMMd(locale).add_Hm().format(at.toLocal());
  }

  Future<void> _addReaction(
      BuildContext context, CoreApi api, Note note) async {
    final picked = await ReactionPicker.show(
      context,
      noteEmojis: note.emojis,
      prefs: widget.appState.prefs,
    );
    // One that is already there is left on: a tap on it takes it back.
    if (picked == null ||
        !context.mounted ||
        _myEmojiIds.containsKey(picked.trim())) {
      return;
    }
    await _toggleEmoji(context, api, note.id, note.attributedTo, picked);
  }

  Future<void> _copyLink(BuildContext context, String noteId) async {
    await Clipboard.setData(ClipboardData(text: noteId));
    if (!context.mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(context.l10n.noteLinkCopied)));
  }

  Future<void> _toggleTranslate(BuildContext context, String html) async {
    if (_translationLoading) return;
    if (_translatedText != null) {
      setState(() => _translationVisible = !_translationVisible);
      return;
    }
    final plain = noteHtmlToPlainText(html);
    if (plain.isEmpty) return;
    final l10n = context.l10n;
    setState(() {
      _translationLoading = true;
      _translationError = null;
      _translationSetup = false;
    });
    try {
      final prefs = widget.appState.prefs;
      final target = _targetLangFromContext(context, prefs.localeTag);
      final res = await TranslationService.translate(
          text: plain, targetLang: target, prefs: prefs);
      if (!mounted) return;
      setState(() {
        _translatedText = res.text;
        _translationSource = res.detectedSource;
        _translationVisible = true;
      });
    } on TranslationUnavailable catch (e) {
      if (!mounted) return;
      setState(() {
        _translationSetup = true;
        _translationError =
            e.refused ? l10n.noteTranslateRefused : l10n.noteTranslateSetup;
      });
    } catch (e) {
      if (!mounted) return;
      setState(
          () => _translationError = l10n.noteTranslateFailed(e.toString()));
    } finally {
      if (mounted) setState(() => _translationLoading = false);
    }
  }

  String _targetLangFromContext(BuildContext context, String override) {
    final tag = override.trim();
    if (tag.isNotEmpty) return tag;
    return Localizations.localeOf(context).languageCode;
  }

  String _injectCustomEmoji(String html, List<NoteEmoji> emojis) {
    var out = html;
    for (final e in emojis) {
      final code = e.name.trim();
      if (code.isEmpty) continue;
      final img =
          '<img alt="${_escape(code)}" src="${_escape(e.iconUrl)}" style="height: 1em; vertical-align: -0.15em;" />';
      out = out.replaceAll(code, img);
    }
    return out;
  }

  String _escape(String s) => s
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;');

  bool _isOwner(Note note) {
    final cfg = widget.appState.config;
    if (cfg == null) return false;
    final base = cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/$'), '');
    final me = '$base/users/${cfg.username.trim()}';
    return note.attributedTo == me;
  }

  Map<String, dynamic>? _extractNoteObject(Map<String, dynamic> activity) {
    final obj = activity['object'];
    if (obj is Map) {
      final map = obj.cast<String, dynamic>();
      final ty = (map['type'] as String?)?.trim() ?? '';
      if (isPostType(ty)) return map;
      final inner = map['object'];
      if (inner is Map) {
        final innerMap = inner.cast<String, dynamic>();
        final innerType = (innerMap['type'] as String?)?.trim() ?? '';
        if (isPostType(innerType)) {
          return innerMap;
        }
      }
    }
    return null;
  }

  List<String> _extractAudience(dynamic value) {
    if (value is String) {
      final v = value.trim();
      return v.isEmpty ? const [] : [v];
    }
    if (value is List) {
      return value
          .whereType<String>()
          .map((v) => v.trim())
          .where((v) => v.isNotEmpty)
          .toList();
    }
    return const [];
  }

  Future<_NoteAudience?> _resolveAudience(CoreApi api, Note note) async {
    final to = <String>[];
    final cc = <String>[];
    var objType = 'Note';
    Map<String, dynamic>? objectMap;

    final raw = widget.rawActivity;
    if (raw != null) {
      to.addAll(_extractAudience(raw['to']));
      cc.addAll(_extractAudience(raw['cc']));
      objectMap = _extractNoteObject(raw);
      if (objectMap != null) {
        if (to.isEmpty) to.addAll(_extractAudience(objectMap['to']));
        if (cc.isEmpty) cc.addAll(_extractAudience(objectMap['cc']));
        final ty = (objectMap['type'] as String?)?.trim();
        if (ty != null && ty.isNotEmpty) objType = ty;
      }
    }

    if (to.isEmpty && cc.isEmpty) {
      objectMap ??= await api.fetchCachedObject(note.id);
      if (objectMap != null) {
        to.addAll(_extractAudience(objectMap['to']));
        cc.addAll(_extractAudience(objectMap['cc']));
        final ty = (objectMap['type'] as String?)?.trim();
        if (ty != null && ty.isNotEmpty) objType = ty;
      }
    }

    final mergedTo = to.where((v) => v.isNotEmpty).toSet().toList();
    final mergedCc = cc.where((v) => v.isNotEmpty).toSet().toList();
    if (mergedTo.isEmpty && mergedCc.isEmpty) {
      return null;
    }
    return _NoteAudience(
      to: mergedTo,
      cc: mergedCc,
      objectType: objType,
      objectMap: objectMap,
    );
  }

  void _openProfile(BuildContext context, String actorUrl) {
    Navigator.of(context).push(
      MaterialPageRoute(
          builder: (_) =>
              ProfileScreen(appState: widget.appState, actorUrl: actorUrl)),
    );
  }

  /// Opens this post among the posts before and after it.
  void _openConversation() {
    final note = widget.item.note;
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => NoteDetailScreen(
        appState: widget.appState,
        activity: widget.rawActivity ??
            widget.item.activity ??
            {
              'id': widget.item.activityId,
              'type': 'Create',
              'actor': note.attributedTo,
              'object': {
                'id': note.id,
                'type': 'Note',
                'attributedTo': note.attributedTo,
                'content': note.contentHtml,
                'published': note.published,
                'inReplyTo': note.inReplyTo,
              },
            },
      ),
    ));
  }

  /// The post this one answers, as the core attached it.
  Note? _repliedNote() {
    final preview = widget.item.inReplyToPreview ?? _update?.answered;
    if (!identical(preview, _repliedSource)) {
      _repliedSource = preview;
      _replied = preview == null ? null : Note.tryParse(preview);
    }
    return _replied;
  }

  Map<String, dynamic>? _repliedSource;
  Note? _replied;

  /// The post this one quotes, as the core attached it.
  Note? _quotedNote() {
    final preview = widget.item.quotePreview ?? _update?.quoted;
    if (preview == null) return null;
    if (!identical(preview, _quotedSource)) {
      _quotedSource = preview;
      _quoted = Note.tryParse(preview);
    }
    return _quoted;
  }

  Map<String, dynamic>? _quotedSource;
  Note? _quoted;

  void _openQuoted(BuildContext context, Note quoted) {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => NoteDetailScreen(
        appState: widget.appState,
        activity: {
          'id': quoted.id,
          'type': 'Create',
          'actor': quoted.attributedTo,
          'object': _quotedSource,
        },
      ),
    ));
  }

  /// Opens the editor on a new post that quotes [note].
  void _quoteNote(BuildContext context, Note note) {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ComposeScreen(appState: widget.appState, quoting: note),
    ));
  }

  /// Why somebody cannot reply, said to everybody who reads the post.
  String? _replyLimit(BuildContext context, PostInteraction interaction) =>
      switch (interaction.replyAudience) {
        InteractionAudience.everyone => null,
        InteractionAudience.followers => context.l10n.noteRepliesFollowersOnly,
        InteractionAudience.limited => context.l10n.noteRepliesMentionedOnly,
      };

  Future<void> _editNote(BuildContext context, CoreApi api, Note note) async {
    // The copy of the page may be older than an edit made elsewhere.
    Map<String, dynamic>? current;
    try {
      current = await api.fetchCachedObject(note.id);
    } on CoreApiException catch (error) {
      debugPrint('Post to edit not read: $error');
    }
    final audience = await _resolveAudience(api, note);
    if (!context.mounted) return;
    if (audience == null) {
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.noteEditMissingAudience)));
      return;
    }
    final latest = current == null ? null : Note.tryParse(current);
    if (latest != null && latest.contentHtml != note.contentHtml) {
      NoteEdits.add(note, latest);
    }
    final attachments =
        (latest == null ? audience.objectMap : current)?['attachment'] ??
            [for (final a in note.attachments) a.toJson()];
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ComposeScreen(
        appState: widget.appState,
        editing: PostToEdit(
          note: latest ?? note,
          to: audience.to,
          cc: audience.cc,
          attachments: attachments is List ? attachments : [attachments],
        ),
      ),
    ));
  }

  Future<void> _deleteNote(BuildContext context, CoreApi api, Note note) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.noteDeleteTitle),
        content: Text(context.l10n.noteDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(context.l10n.activityCancel)),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.noteDeleteConfirm),
          ),
        ],
      ),
    );
    if (ok != true) return;
    final audience = await _resolveAudience(api, note);
    if (audience == null) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.noteDeleteMissingAudience)));
      return;
    }
    try {
      await api.deleteNote(
        objectId: note.id,
        to: audience.to,
        cc: audience.cc,
        objectType: audience.objectType,
      );
      if (!mounted) return;
      NoteEdits.delete(note.id);
      setState(() {
        _myLikeId = null;
        _myAnnounceId = null;
        _myEmojiIds.clear();
        _replying = false;
      });
      if (!context.mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.settingsOk)));
    } catch (e) {
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
    }
  }

  Future<void> _loadMyReactions(CoreApi api, String objectId) async {
    if (_myReactionsLoading) return;
    final oid = objectId.trim();
    if (oid.isEmpty) return;
    _myReactionsLoading = true;
    try {
      final resp = await api.fetchMyReactions(oid);
      if (!mounted) return;
      final likeId = (resp['like'] as String?)?.trim();
      final announceId = (resp['announce'] as String?)?.trim();
      final emojis = <String, String>{};
      final list = resp['emojis'];
      if (list is List) {
        for (final it in list) {
          if (it is! Map) continue;
          final m = it.cast<String, dynamic>();
          final id = (m['id'] as String?)?.trim();
          final content = (m['content'] as String?)?.trim();
          if (id == null || id.isEmpty || content == null || content.isEmpty) {
            continue;
          }
          emojis[content] = id;
        }
      }
      setState(() {
        // A like just sent stays on while the core has no id for it.
        _myLikeId = likeId != null && likeId.isNotEmpty
            ? likeId
            : (_myLikeId == '' ? '' : null);
        _myAnnounceId = announceId != null && announceId.isNotEmpty
            ? announceId
            : (_myAnnounceId == '' ? '' : null);
        _myEmojiIds
          ..clear()
          ..addAll(emojis);
      });
    } catch (_) {
      // Best-effort: ignore if unavailable.
    } finally {
      _myReactionsLoading = false;
    }
  }

  Future<void> _loadFlags(String noteId) async {
    final id = noteId.trim();
    if (id.isEmpty) return;
    final bookmarked = await NoteFlagsStore.contains('bookmark', id);
    final muted = await NoteFlagsStore.contains('mute', id);
    if (!mounted) return;
    setState(() {
      _bookmarked = bookmarked;
      _muted = muted;
    });
  }

  Map<String, dynamic> _savedActivity() {
    final raw = widget.rawActivity;
    if (raw != null) return raw;
    final note = widget.item.note;
    return <String, dynamic>{
      'type': 'Create',
      'actor': widget.item.actor,
      'object': <String, dynamic>{
        'type': 'Note',
        'id': note.id,
        'attributedTo': note.attributedTo,
        'content': note.contentHtml,
        'summary': note.summary,
        'sensitive': note.sensitive,
        'published': note.published,
        if (note.inReplyTo.isNotEmpty) 'inReplyTo': note.inReplyTo,
        'attachment': [
          for (final a in note.attachments) a.toJson(),
        ],
        'tag': [
          for (final tag in note.hashtags) {'type': 'Hashtag', 'name': '#$tag'}
        ],
      },
    };
  }

  Future<void> _toggleFlag(
      BuildContext context, String key, String noteId) async {
    final id = noteId.trim();
    if (id.isEmpty) return;
    final next = await NoteFlagsStore.toggle(key, id);
    if (key == 'bookmark') {
      if (next) {
        await SavedNotesStore.add(_savedActivity());
      } else {
        await SavedNotesStore.remove(id);
      }
    }
    if (!mounted) return;
    setState(() {
      if (key == 'bookmark') _bookmarked = next;
      if (key == 'mute') _muted = next;
      if (key == 'mute' && next) _showReplies = false;
    });
  }

  /// Everybody can read what is at the top of a profile.
  bool get _isPublic {
    final object = widget.rawActivity?['object'];
    if (object is! Map) return true;
    final audience = [object['to'], object['cc']]
        .expand((value) => value is List ? value : [value])
        .nonNulls;
    return audience.isEmpty ||
        audience.any((value) => '$value'.endsWith('Public'));
  }

  /// Puts the post at the top of the own profile, or takes it away.
  Future<void> _togglePin(
      BuildContext context, CoreApi api, String noteId) async {
    final l = context.l10n;
    final messenger = ScaffoldMessenger.of(context);
    final pin = !PinnedPosts.instance.contains(noteId);
    String message;
    try {
      final done = await PinnedPosts.instance.setPinned(api, noteId, pin);
      message = !done
          ? l.notePinFull
          : pin
              ? l.notePinned
              : l.noteUnpinned;
    } catch (e) {
      message = l.settingsErr(e.toString());
    }
    messenger.showSnackBar(SnackBar(content: Text(message)));
  }

  Future<void> _toggleLike(BuildContext context, CoreApi api, String objectId,
      String objectActor) async {
    if (_myLikeId != null) {
      final prev = _myLikeId;
      setState(() => _myLikeId = null);
      _applyLocalDelta(likeDelta: -1);
      try {
        await api.undoReaction(
            innerType: 'Like',
            objectId: objectId,
            objectActor: objectActor,
            innerId: prev!.isEmpty ? null : prev);
      } catch (e) {
        if (mounted) setState(() => _myLikeId = prev);
        _applyLocalDelta(likeDelta: 1);
        if (!context.mounted) return;
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
        return;
      }
    } else {
      // Empty id: liked here, id not known yet.
      setState(() => _myLikeId = '');
      _applyLocalDelta(likeDelta: 1);
      try {
        await api.like(objectId: objectId, objectActor: objectActor);
      } catch (e) {
        if (mounted) setState(() => _myLikeId = null);
        _applyLocalDelta(likeDelta: -1);
        if (!context.mounted) return;
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
        return;
      }
    }
    await _reacted(api, objectId);
  }

  Future<void> _toggleBoost(BuildContext context, CoreApi api, String objectId,
      String objectActor) async {
    if (_myAnnounceId != null) {
      final prev = _myAnnounceId;
      setState(() => _myAnnounceId = null);
      _applyLocalDelta(boostDelta: -1);
      try {
        await api.undoReaction(
            innerType: 'Announce',
            objectId: objectId,
            objectActor: objectActor,
            innerId: prev!.isEmpty ? null : prev);
      } catch (e) {
        if (mounted) setState(() => _myAnnounceId = prev);
        _applyLocalDelta(boostDelta: 1);
        if (!context.mounted) return;
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
        return;
      }
    } else {
      setState(() => _myAnnounceId = '');
      _applyLocalDelta(boostDelta: 1);
      try {
        await api.boost(objectId: objectId, public: true);
      } catch (e) {
        if (mounted) setState(() => _myAnnounceId = null);
        _applyLocalDelta(boostDelta: -1);
        if (!context.mounted) return;
        ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
        return;
      }
    }
    await _reacted(api, objectId);
  }

  Future<void> _toggleEmoji(BuildContext context, CoreApi api, String objectId,
      String objectActor, String emoji) async {
    final em = emoji.trim();
    if (em.isEmpty) return;
    final existing = _myEmojiIds[em];
    // Not sent yet: the second tap of a double tap.
    if (existing != null && existing.isEmpty) return;
    String? icon;
    if (existing != null) {
      _myEmojiIds.remove(em);
      _applyLocalDelta(emoji: em, emojiDelta: -1);
    } else {
      _myEmojiIds[em] = '';
      icon = _pictureOf(em);
      _applyLocalDelta(emoji: em, emojiDelta: 1, icon: icon);
    }
    try {
      if (existing != null) {
        await api.undoReaction(
            innerType: 'EmojiReact',
            objectId: objectId,
            objectActor: objectActor,
            innerId: existing,
            content: em);
      } else {
        icon ??= em.startsWith(':') ? (await EmojiStore.read())[em] : null;
        await api.react(
            objectId: objectId,
            objectActor: objectActor,
            emoji: em,
            icon: icon);
        // Drawn with its picture, now that it is known.
        if (icon != null) _applyLocalDelta(emoji: em, icon: icon);
        // For the picker: the reaction is given even if this cannot be kept.
        unawaited(ReactionStore.add(em).onError<Object>(
            (e, _) => debugPrint('Recent reactions not saved: $e')));
      }
    } catch (e) {
      if (!mounted) return;
      if (existing != null) {
        _myEmojiIds[em] = existing;
      } else {
        _myEmojiIds.remove(em);
      }
      _applyLocalDelta(emoji: em, emojiDelta: existing != null ? 1 : -1);
      if (!context.mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
      return;
    }
    await _reacted(api, objectId);
  }

  /// The picture of a custom emoji, as the post or a reaction to it gives it.
  String? _pictureOf(String emoji) {
    for (final e in _stats.emojis) {
      if (e.emoji == emoji && e.icon.isNotEmpty) return e.icon;
    }
    for (final e in widget.item.note.emojis) {
      if (e.name.trim() == emoji) return e.iconUrl.trim();
    }
    return null;
  }

  /// What this account gave to the post changed: the other cards of the same
  /// post show it too.
  Future<void> _reacted(CoreApi api, String objectId) async {
    await _loadMyReactions(api, objectId);
    _reacting = true;
    PostUpdates.reacted(objectId);
    _reacting = false;
  }

  bool _reacting = false;

  /// What was heard of the post since the page received it.
  PostUpdate? get _update => PostUpdates.of(widget.item.note.id);

  _ReactionStats get _stats {
    final counts = _update?.reactions ??
        switch (widget.item.reactionCounts) {
          [] => switch (widget.rawActivity?['fedi3ReactionCounts']) {
              final List counts => counts,
              _ => const <dynamic>[],
            },
          final counts => counts,
        };
    if (!identical(counts, _statsSource)) {
      _statsSource = counts;
      _readStats = _ReactionStats.read(counts);
    }
    return _readStats;
  }

  List<dynamic>? _statsSource;
  _ReactionStats _readStats = const _ReactionStats();

  void _applyLocalDelta(
      {int likeDelta = 0,
      int boostDelta = 0,
      String? emoji,
      String? icon,
      int emojiDelta = 0}) {
    if (!mounted) return;
    PostUpdates.setReactions(
        widget.item,
        _stats
            .changed(
                likes: likeDelta,
                boosts: boostDelta,
                emoji: emoji,
                icon: icon,
                emojis: emojiDelta)
            .toJson());
  }

  /// Opens under the post who liked or boosted it, or the posts that quote it. The
  /// same number again closes the list.
  void _toggleList(CoreApi api, String noteId, String kind, {String? content}) {
    if (_listOpen == kind && _listContent == content) {
      setState(() => _listOpen = null);
      return;
    }
    setState(() {
      _listOpen = kind;
      _listContent = content;
      _listPeople = kind == 'quotes'
          ? null
          : api.fetchReactionActors(
              objectId: noteId, type: kind, content: content);
      _listPosts = kind != 'quotes'
          ? null
          : api.fetchNoteReplies(noteId, limit: 50, quotes: true).then((resp) =>
              [
                for (final item in resp['items'] as List<dynamic>? ?? const [])
                  if (item is Map)
                    if (TimelineItem.tryFromActivity(
                            item.cast<String, dynamic>())
                        case final quote?)
                      quote,
              ]..sort((a, b) => a.note.published.compareTo(b.note.published)));
    });
  }

  /// Opens or closes the replies under the post.
  void _setRepliesShown(CoreApi api, bool show) {
    setState(() => _showReplies = show);
    if (show && widget.appState.isRunning) _loadReplies(api);
  }

  /// The replies that this device holds first, then those that their servers
  /// give.
  Future<void> _loadReplies(CoreApi api, {bool network = true}) async {
    if (_repliesLoading || (network && _repliesLooking)) return;
    final id = widget.item.note.id;
    bool show() {
      if (mounted) setState(() {});
      return mounted && _showReplies;
    }

    setState(() {
      _repliesLoading = true;
      _thread.put(widget.item);
    });
    await _thread.load(api, id,
        onLevel: show, maxLevels: _InlineReplies.levels);
    if (!mounted) return;
    setState(() {
      _repliesLoading = false;
      if (network) _repliesLooking = _showReplies;
    });
    if (!network || !_repliesLooking) return;
    try {
      final more = await api.fetchNoteReplies(id, limit: 1, network: true);
      _thread.addMissing(more['missing']);
      if (mounted && (more['fetched'] as int? ?? 0) > 0) {
        await _thread.load(api, id,
            onLevel: show, maxLevels: _InlineReplies.levels);
      }
    } on CoreApiException catch (e) {
      // What is on the device stays on screen.
      debugPrint('Replies not read from their servers: $e');
    } finally {
      if (mounted) setState(() => _repliesLooking = false);
    }
  }

  String _formatPublished(BuildContext context, String published) {
    final s = published.trim();
    if (s.isEmpty) return '';
    final dt = DateTime.tryParse(s);
    if (dt == null) return '';
    return formatTimeShort(context, dt.toLocal());
  }

  /// `@user@host`, the fediverse handle people recognise, instead of the raw
  /// actor URL.
  String _handleLabel(String actorUrl, String? preferredUsername) {
    final uri = Uri.tryParse(actorUrl);
    final host = uri?.host ?? '';
    final user = (preferredUsername ?? '').trim();
    if (user.isNotEmpty) {
      return host.isEmpty ? '@$user' : '@$user@$host';
    }
    final fallback = _fallbackActorLabel(actorUrl);
    return fallback.contains('@') ? '@$fallback' : fallback;
  }

  String _fallbackActorLabel(String url) {
    final uri = Uri.tryParse(url);
    if (uri == null) return url;
    final host = uri.host;
    if (uri.pathSegments.isNotEmpty &&
        uri.pathSegments.first == 'users' &&
        uri.pathSegments.length >= 2) {
      return '${uri.pathSegments[1]}@$host';
    }
    return host;
  }
}

class _Avatar extends StatelessWidget {
  const _Avatar({
    required this.url,
    required this.size,
    this.showStatus = false,
    this.statusKey,
    this.look,
  });

  final String url;
  final double size;
  final bool showStatus;
  final String? statusKey;

  /// Its frame stands still here.
  final ProfileStyle? look;

  @override
  Widget build(BuildContext context) {
    return AvatarFrameView(
      style: look ?? const ProfileStyle(),
      size: size,
      child: StatusAvatar(
        imageUrl: url,
        size: size,
        showStatus: showStatus,
        statusKey: statusKey,
      ),
    );
  }
}

class _NoteAudience {
  const _NoteAudience({
    required this.to,
    required this.cc,
    required this.objectType,
    required this.objectMap,
  });

  final List<String> to;
  final List<String> cc;
  final String objectType;
  final Map<String, dynamic>? objectMap;
}
