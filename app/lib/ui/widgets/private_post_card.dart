/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mime/mime.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_models.dart';
import '../../model/note_models.dart';
import '../../model/private_post.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../screens/media_viewer_screen.dart';
import '../screens/profile_screen.dart';
import '../theme/ui_tokens.dart';
import '../utils/chat_media_url.dart';
import '../utils/html_links.dart';
import '../utils/media_url.dart';
import '../utils/open_url.dart';
import '../utils/post_layout.dart';
import '../utils/save_media.dart';
import '../utils/time_ago.dart';
import 'inline_media_tile.dart';
import 'reaction_picker.dart';
import 'status_avatar.dart';
import 'fedi3_ui.dart';

const _heart = '❤️';

/// A post for friends or for a community. It looks like a public post, with a
/// lock that names who reads it, and offers only what stays private: a
/// reaction and an answer. It cannot be boosted, quoted or linked.
class PrivatePostCard extends StatefulWidget {
  const PrivatePostCard({
    super.key,
    required this.appState,
    required this.post,
    required this.onChanged,
    this.onOpen,
    this.onReply,
    this.answer = false,
  });

  final AppState appState;
  final PrivatePost post;

  /// The post was deleted or its reactions changed: the list reads it again.
  final VoidCallback onChanged;

  /// Opens the post with its answers; null where it is already open.
  final VoidCallback? onOpen;

  /// Starts an answer; for an answer of a friend, an answer to them.
  final VoidCallback? onReply;

  /// An answer under a post: lighter, without a frame of its own.
  final bool answer;

  @override
  State<PrivatePostCard> createState() => _PrivatePostCardState();
}

class _PrivatePostCardState extends State<PrivatePostCard> {
  ActorProfile? _author;
  ActorProfile? _to;
  bool _open = false;
  bool _busy = false;

  /// Reactions as the user left them, until the core confirms.
  List<PrivateReaction>? _reactions;

  PrivatePost get _post => widget.post;

  @override
  void initState() {
    super.initState();
    _loadPeople();
  }

  @override
  void didUpdateWidget(PrivatePostCard old) {
    super.didUpdateWidget(old);
    if (old.post.reactions != _post.reactions) _reactions = null;
    if (old.post.author != _post.author || old.post.to != _post.to) {
      _loadPeople();
    }
  }

  Future<void> _loadPeople() async {
    final author = await _actor(_post.author);
    final to = _post.to == null ? null : await _actor(_post.to!);
    if (!mounted) return;
    setState(() {
      _author = author;
      _to = to;
    });
  }

  static Future<ActorProfile?> _actor(String url) async {
    try {
      return await ActorRepository.instance.getActor(url);
    } catch (_) {
      // The name falls back to the address.
      return null;
    }
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null ? null : CoreApi(config: cfg);
  }

  List<PrivateReaction> get _shown => _reactions ?? _post.reactions;

  Future<void> _react(String emoji) async {
    final api = _api;
    if (api == null || _busy) return;
    final current = _shown;
    final mine = current.any((r) => r.reaction == emoji && r.mine);
    final next = <PrivateReaction>[
      for (final r in current)
        if (r.reaction != emoji)
          r
        else if (r.count > 1 || !mine)
          PrivateReaction(
              reaction: emoji, count: r.count + (mine ? -1 : 1), mine: !mine),
      if (!current.any((r) => r.reaction == emoji))
        PrivateReaction(reaction: emoji, count: 1, mine: true),
    ];
    if (!mine) HapticFeedback.selectionClick();
    setState(() {
      _busy = true;
      _reactions = next;
    });
    try {
      await api.sendChatReaction(
          messageId: _post.id, reaction: emoji, remove: mine);
      widget.onChanged();
    } catch (e) {
      if (!mounted) return;
      setState(() => _reactions = current);
      _snack(context.l10n.composeErrGeneric(e.toString()));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _pickReaction() async {
    final emoji = await ReactionPicker.show(context,
        noteEmojis: const [], prefs: widget.appState.prefs);
    if (emoji != null && emoji.trim().isNotEmpty) await _react(emoji.trim());
  }

  Future<void> _delete() async {
    final l = context.l10n;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.privateDeleteTitle),
        content: Text(l.privateDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: MenuRow(
                  icon: Icons.delete_outline_rounded,
                  label: l.privateDelete,
                  danger: true)),
        ],
      ),
    );
    final api = _api;
    if (sure != true || api == null) return;
    try {
      await api.deleteChatMessage(messageId: _post.id);
      widget.onChanged();
    } catch (e) {
      if (mounted) _snack(context.l10n.composeErrGeneric(e.toString()));
    }
  }

  void _snack(String text) {
    ScaffoldMessenger.maybeOf(context)
        ?.showSnackBar(SnackBar(content: Text(text)));
  }

  void _openProfile() {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) =>
          ProfileScreen(appState: widget.appState, actorUrl: _post.author),
    ));
  }

  static String _handle(String actorUrl, ActorProfile? profile) {
    final uri = Uri.tryParse(actorUrl);
    final user = profile?.preferredUsername ??
        (uri == null || uri.pathSegments.isEmpty ? '' : uri.pathSegments.last);
    return '@$user@${uri?.host ?? ''}';
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final edge = postsEdgeToEdge(context);
    final side = widget.answer ? 0.0 : (edge ? 14.0 : 18.0);
    final name = _author?.displayName ?? _handle(_post.author, null);
    final hidden = _post.summary.isNotEmpty && !_open;
    final liked = _shown.any((r) => r.reaction == _heart && r.mine);
    final likes = _shown
        .where((r) => r.reaction == _heart)
        .fold<int>(0, (sum, r) => sum + r.count);
    final others = _shown.where((r) => r.reaction != _heart).toList();

    final body = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: EdgeInsets.fromLTRB(
              side, widget.answer ? 10 : (edge ? 12 : 16), side, 0),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  GestureDetector(
                    onTap: _openProfile,
                    child: StatusAvatar(
                      imageUrl: _author?.iconUrl ?? '',
                      size: widget.answer ? 32 : 40,
                      showStatus: true,
                      statusKey: _author?.statusKey,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        const SizedBox(height: 2),
                        Row(
                          children: [
                            Flexible(
                              child: Text(
                                name,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                    fontWeight: FontWeight.w700,
                                    fontSize: UiTokens.textBody,
                                    letterSpacing: -0.2),
                              ),
                            ),
                            if (!widget.answer) ...[
                              const SizedBox(width: 8),
                              _AudienceBadge(post: _post),
                            ],
                          ],
                        ),
                        const SizedBox(height: 2),
                        Text(
                          '${_handle(_post.author, _author)}'
                          ' · ${formatTimeShort(context, _post.createdAt)}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                              color: scheme.onSurfaceVariant,
                              fontSize: UiTokens.textMeta),
                        ),
                      ],
                    ),
                  ),
                  if (_post.mine)
                    PopupMenuButton<String>(
                      tooltip: l.noteMoreActions,
                      icon: Icon(Icons.more_horiz_rounded,
                          color: scheme.onSurfaceVariant),
                      onSelected: (_) => _delete(),
                      itemBuilder: (context) => [
                        PopupMenuItem(
                            value: 'delete',
                            child: MenuRow(
                                icon: Icons.delete_outline_rounded,
                                label: l.privateDelete,
                                danger: true)),
                      ],
                    ),
                ],
              ),
              if (_post.to != null) ...[
                const SizedBox(height: 8),
                Text(
                  l.privateAnswerOnlyTo(
                      _to?.displayName ?? _handle(_post.to!, null)),
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textMeta),
                ),
              ],
              const SizedBox(height: 10),
              if (_post.summary.isNotEmpty)
                _Warning(
                  text: _post.summary,
                  open: _open,
                  onToggle: () => setState(() => _open = !_open),
                ),
              if (!hidden && _post.html.trim().isNotEmpty)
                HtmlWidget(
                  _post.html,
                  enableCaching: true,
                  customStylesBuilder: htmlLinkStyles(context),
                  onTapUrl: (url) async {
                    if (isAllowedExternalUrl(url)) await openUrlExternal(url);
                    return true;
                  },
                ),
            ],
          ),
        ),
        if (!hidden && _post.attachments.isNotEmpty)
          Padding(
            padding: EdgeInsets.fromLTRB(edge && !widget.answer ? 0 : side, 12,
                edge && !widget.answer ? 0 : side, 0),
            child: _Attachments(
              appState: widget.appState,
              attachments: _post.attachments,
              square: !(edge && !widget.answer),
            ),
          ),
        Padding(
          padding: EdgeInsets.fromLTRB(side, 4, side, edge ? 6 : 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (others.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 6),
                  child: Wrap(
                    spacing: 6,
                    runSpacing: 6,
                    children: [
                      for (final r in others)
                        FilterChip(
                          visualDensity: VisualDensity.compact,
                          selected: r.mine,
                          showCheckmark: false,
                          label: Text('${r.reaction} ${r.count}'),
                          onSelected: (_) => _react(r.reaction),
                        ),
                    ],
                  ),
                ),
              Transform.translate(
                offset: const Offset(-10, 0),
                child: Row(
                  children: [
                    _Action(
                      tooltip: l.activityLike,
                      icon: liked
                          ? Icons.favorite_rounded
                          : Icons.favorite_border_rounded,
                      color: liked ? const Color(UiTokens.like) : null,
                      count: likes,
                      onTap: () => _react(_heart),
                    ),
                    if (widget.onReply != null)
                      _Action(
                        tooltip: l.activityReply,
                        icon: Icons.mode_comment_outlined,
                        count: _post.replies,
                        onTap: widget.onReply!,
                      ),
                    _Action(
                      tooltip: l.activityReact,
                      icon: Icons.add_reaction_outlined,
                      onTap: _pickReaction,
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );

    if (widget.answer) return body;
    if (edge) {
      return Material(
        color: Colors.transparent,
        shape: Border(bottom: BorderSide(color: scheme.outlineVariant)),
        child: InkWell(onTap: widget.onOpen, child: body),
      );
    }
    return Card(
      elevation: 0,
      child: InkWell(
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        onTap: widget.onOpen,
        child: body,
      ),
    );
  }
}

/// The lock beside the author: who reads the post.
class _AudienceBadge extends StatelessWidget {
  const _AudienceBadge({required this.post});

  final PrivatePost post;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final label = post.friends
        ? context.l10n.privateFriends
        : (post.threadTitle.isEmpty
            ? context.l10n.privateCommunity
            : post.threadTitle);
    return Flexible(
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: BoxDecoration(
          color: scheme.primary.withAlpha(22),
          borderRadius: BorderRadius.circular(UiTokens.radiusPill),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(post.friends ? Icons.star_rounded : Icons.lock_rounded,
                size: 13, color: scheme.primary),
            const SizedBox(width: 4),
            Flexible(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                    color: scheme.primary,
                    fontSize: UiTokens.textCaption,
                    fontWeight: FontWeight.w700),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Warning extends StatelessWidget {
  const _Warning(
      {required this.text, required this.open, required this.onToggle});

  final String text;
  final bool open;
  final VoidCallback onToggle;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 8),
      padding: const EdgeInsets.fromLTRB(12, 4, 4, 4),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest.withAlpha(140),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: Row(
        children: [
          Icon(Icons.warning_amber_rounded,
              size: 18, color: scheme.onSurfaceVariant),
          const SizedBox(width: 8),
          Expanded(child: Text(text)),
          TextButton(
            onPressed: onToggle,
            child: Text(open
                ? context.l10n.noteHideContent
                : context.l10n.noteShowContent),
          ),
        ],
      ),
    );
  }
}

class _Action extends StatelessWidget {
  const _Action({
    required this.tooltip,
    required this.icon,
    required this.onTap,
    this.color,
    this.count = 0,
  });

  final String tooltip;
  final IconData icon;
  final VoidCallback onTap;
  final Color? color;
  final int count;

  @override
  Widget build(BuildContext context) {
    final tint = color ?? Theme.of(context).colorScheme.onSurfaceVariant;
    return Tooltip(
      message: tooltip,
      child: InkResponse(
        radius: 24,
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minWidth: 44, minHeight: 44),
          padding: const EdgeInsets.symmetric(horizontal: 10),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 24, color: tint),
              if (count > 0) ...[
                const SizedBox(width: 5),
                Text(
                  '$count',
                  style: TextStyle(
                    fontSize: UiTokens.textMeta,
                    fontWeight: FontWeight.w600,
                    fontFeatures: const [FontFeature.tabularFigures()],
                    color: tint,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// The files of a private post. They are encrypted: only the local core opens
/// them, at an address that works on this device alone.
class _Attachments extends StatelessWidget {
  const _Attachments({
    required this.appState,
    required this.attachments,
    required this.square,
  });

  final AppState appState;
  final List<ChatAttachment> attachments;

  /// Rounded corners, where the media does not touch the edges of the screen.
  final bool square;

  static String _type(ChatAttachment a) {
    final type = a.mediaType.toLowerCase().trim();
    if (type.isNotEmpty && type != 'application/octet-stream') return type;
    return lookupMimeType(a.name ?? '') ?? type;
  }

  static bool _isMedia(ChatAttachment a) {
    final type = _type(a);
    return type.startsWith('image/') ||
        type.startsWith('video/') ||
        type.startsWith('audio/');
  }

  String _url(ChatAttachment a) {
    final cfg = appState.config;
    if (cfg != null && isEncryptedMediaReference(a.url)) {
      return encryptedMediaUrl(cfg, a, mediaType: _type(a));
    }
    return resolveLocalMediaUrl(cfg, a.url);
  }

  void _open(BuildContext context, List<ChatAttachment> media, int index) {
    final items = [
      for (final a in media) NoteAttachment(url: _url(a), mediaType: _type(a)),
    ];
    Navigator.of(context).push(mediaViewerRoute(MediaViewerScreen(
      appState: appState,
      url: items[index].url,
      mediaType: items[index].mediaType,
      attachments: items,
      initialIndex: index,
    )));
  }

  @override
  Widget build(BuildContext context) {
    final media = attachments.where(_isMedia).toList();
    final files = attachments.where((a) => !_isMedia(a)).toList();
    final radius = square ? 12.0 : 0.0;
    Widget tile(int index, {double? ratio}) {
      final a = media[index];
      return InlineMediaTile(
        url: _url(a),
        mediaType: _type(a),
        name: a.name,
        cacheWidth: media.length == 1 ? 960 : 480,
        borderRadius: radius,
        aspectRatio: ratio,
        blurhash: a.blurhash,
        poster: true,
        muted: true,
        onOpen: () => _open(context, media, index),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (media.length == 1)
          Builder(builder: (context) {
            final a = media.first;
            final known = (a.width ?? 0) > 0 && (a.height ?? 0) > 0;
            final ratio =
                (known ? a.width! / a.height! : 4 / 3).clamp(0.75, 1.9);
            return AspectRatio(
                aspectRatio: ratio, child: tile(0, ratio: ratio));
          })
        else if (media.isNotEmpty)
          GridView.count(
            crossAxisCount: 2,
            shrinkWrap: true,
            physics: const NeverScrollableScrollPhysics(),
            mainAxisSpacing: 3,
            crossAxisSpacing: 3,
            children: [for (var i = 0; i < media.length; i++) tile(i)],
          ),
        for (final a in files)
          ListTile(
            dense: true,
            leading: const Icon(Icons.insert_drive_file_outlined),
            title: Text(a.name ?? context.l10n.composeAttachments,
                maxLines: 1, overflow: TextOverflow.ellipsis),
            onTap: () => unawaited(
                saveMediaFile(context, url: _url(a), mediaType: a.mediaType)),
          ),
      ],
    );
  }
}
