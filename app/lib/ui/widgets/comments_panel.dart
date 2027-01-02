/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../../utils/mfm_codec.dart';
import '../screens/profile_screen.dart';
import '../theme/ui_tokens.dart';
import '../utils/note_text.dart';
import '../utils/time_ago.dart';
import 'fedi3_ui.dart';
import 'mention_suggestions.dart';
import 'network_error_card.dart';
import 'skeleton.dart';
import 'status_avatar.dart';

/// The replies to a post as a plain list of comments, with the field to write
/// one. It has no page of its own: a reel keeps playing beside it.
class CommentsPanel extends StatefulWidget {
  const CommentsPanel({
    super.key,
    required this.appState,
    required this.note,
    required this.onClose,
    required this.onOpenThread,
  });

  final AppState appState;
  final Note note;
  final VoidCallback onClose;
  final VoidCallback onOpenThread;

  @override
  State<CommentsPanel> createState() => _CommentsPanelState();
}

class _CommentsPanelState extends State<CommentsPanel> {
  final _items = <Note>[];
  final _text = TextEditingController();
  final _focus = FocusNode();
  final _scroll = ScrollController();
  String? _cursor;
  String? _error;
  bool _loading = false;
  bool _sending = false;

  /// The comment being answered; the reel itself when null.
  Note? _answering;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(() {
      if (_scroll.position.extentAfter < 400 && _cursor != null) {
        unawaited(_load());
      }
    });
    unawaited(_load());
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    _scroll.dispose();
    super.dispose();
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null || !widget.appState.isRunning
        ? null
        : CoreApi(config: cfg);
  }

  Future<void> _load({bool reset = false}) async {
    final api = _api;
    if (_loading) return;
    if (api == null) {
      setState(() => _error = context.l10n.coreOffline);
      return;
    }
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final resp = await api.fetchNoteReplies(widget.note.id,
          cursor: reset ? null : _cursor);
      if (!mounted) return;
      final raw = resp['items'];
      final next = (resp['next'] as String?)?.trim() ?? '';
      setState(() {
        if (reset) _items.clear();
        final known = {for (final note in _items) note.id};
        for (final entry in raw is List ? raw : const []) {
          if (entry is! Map) continue;
          final note =
              TimelineItem.tryFromActivity(entry.cast<String, dynamic>())?.note;
          if (note != null && known.add(note.id)) _items.add(note);
        }
        _cursor = next.isEmpty || next == _cursor ? null : next;
      });
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _send() async {
    final text = _text.text.trim();
    final api = _api;
    if (text.isEmpty || api == null || _sending) return;
    final target = _answering ?? widget.note;
    setState(() => _sending = true);
    try {
      await api.postNote(
        content: MfmCodec.toHtml(text),
        public: true,
        mediaIds: const [],
        inReplyTo: target.id,
        replyToActor: target.attributedTo,
      );
      if (!mounted) return;
      _text.clear();
      _focus.unfocus();
      setState(() => _answering = null);
      await _load(reset: true);
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(
          content: Text(e is CoreApiException && e.isInteractionRefused
              ? context.l10n.interactionRefused
              : context.l10n.settingsErr(e.toString()))));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  void _answer(Note note) {
    setState(() => _answering = note);
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: scheme.surface,
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 4, 4),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    context.l10n.reelsComments,
                    style: Theme.of(context)
                        .textTheme
                        .titleMedium
                        ?.copyWith(fontWeight: FontWeight.w700),
                  ),
                ),
                IconButton(
                  tooltip: context.l10n.visualDiscussion,
                  onPressed: widget.onOpenThread,
                  icon: const Icon(Icons.open_in_full_rounded, size: 20),
                ),
                IconButton(
                  tooltip: MaterialLocalizations.of(context).closeButtonTooltip,
                  onPressed: widget.onClose,
                  icon: const Icon(Icons.close_rounded),
                ),
              ],
            ),
          ),
          const Divider(height: 1),
          Expanded(child: _list(context)),
          const Divider(height: 1),
          _composer(context),
        ],
      ),
    );
  }

  Widget _list(BuildContext context) => ListenableBuilder(
        listenable: ModerationStore.instance,
        builder: (context, _) {
          final items = [
            for (final note in _items)
              if (!ModerationStore.instance.hides(note.attributedTo)) note,
          ];
          if (items.isEmpty) {
            if (_error != null) {
              return SingleChildScrollView(
                padding: const EdgeInsets.all(12),
                child: NetworkErrorCard(
                    message: _error, onRetry: _load, compact: true),
              );
            }
            return SingleChildScrollView(
              child: _loading
                  ? Skeleton.rows(count: 4, avatar: 36)
                  : Padding(
                      padding: const EdgeInsets.all(16),
                      child: EmptyState(
                        icon: Icons.mode_comment_outlined,
                        title: context.l10n.commentsEmpty,
                      ),
                    ),
            );
          }
          return ListView.builder(
            controller: _scroll,
            padding: const EdgeInsets.symmetric(vertical: 8),
            itemCount: items.length,
            itemBuilder: (context, index) => _Comment(
              key: ValueKey(items[index].id),
              appState: widget.appState,
              note: items[index],
              onAnswer: () => _answer(items[index]),
            ),
          );
        },
      );

  Widget _composer(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final answering = _answering;
    return SafeArea(
      top: false,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (answering != null)
            Padding(
              padding: const EdgeInsets.only(left: 16),
              child: Row(
                children: [
                  Expanded(
                    child: Text(
                      l.storyReplyTo(_userOf(answering.attributedTo)),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                          fontSize: UiTokens.textMeta,
                          color: scheme.onSurfaceVariant),
                    ),
                  ),
                  IconButton(
                    tooltip: l.cancel,
                    visualDensity: VisualDensity.compact,
                    onPressed: () => setState(() => _answering = null),
                    icon: const Icon(Icons.close_rounded, size: 18),
                  ),
                ],
              ),
            ),
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 4, 8),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                Expanded(
                  child: MentionSuggestions(
                    controller: _text,
                    focusNode: _focus,
                    child: TextField(
                      controller: _text,
                      focusNode: _focus,
                      enabled: !_sending,
                      minLines: 1,
                      maxLines: 4,
                      textCapitalization: TextCapitalization.sentences,
                      decoration: InputDecoration(
                        hintText: l.commentsHint,
                        hintStyle: TextStyle(
                            color: scheme.onSurface.withValues(alpha: 0.8)),
                        isDense: true,
                        filled: true,
                        border: OutlineInputBorder(
                          borderRadius:
                              BorderRadius.circular(UiTokens.radiusCard),
                          borderSide: BorderSide.none,
                        ),
                      ),
                    ),
                  ),
                ),
                ValueListenableBuilder(
                  valueListenable: _text,
                  builder: (context, value, _) => IconButton(
                    tooltip: l.activitySend,
                    color: scheme.primary,
                    onPressed:
                        value.text.trim().isEmpty || _sending ? null : _send,
                    icon: const Icon(Icons.send_rounded),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

String _userOf(String actor) =>
    Uri.tryParse(actor)?.pathSegments.lastOrNull ?? actor;

class _Comment extends StatefulWidget {
  const _Comment({
    super.key,
    required this.appState,
    required this.note,
    required this.onAnswer,
  });

  final AppState appState;
  final Note note;
  final VoidCallback onAnswer;

  @override
  State<_Comment> createState() => _CommentState();
}

class _CommentState extends State<_Comment> {
  late final Future<ActorProfile?> _author =
      ActorRepository.instance.getActor(widget.note.attributedTo);
  late final String _body = noteHtmlToPlainText(widget.note.contentHtml);

  void _openProfile() => Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => ProfileScreen(
            appState: widget.appState, actorUrl: widget.note.attributedTo),
      ));

  @override
  Widget build(BuildContext context) {
    final note = widget.note;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final published = DateTime.tryParse(note.published);
    final warning = note.summary.trim();
    return FutureBuilder<ActorProfile?>(
      future: _author,
      builder: (context, snapshot) {
        final user = snapshot.data?.preferredUsername ?? '';
        return Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 4),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              GestureDetector(
                onTap: _openProfile,
                child: StatusAvatar(
                    imageUrl: snapshot.data?.iconUrl ?? '', size: 36),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text.rich(
                      TextSpan(children: [
                        TextSpan(
                          text:
                              user.isEmpty ? _userOf(note.attributedTo) : user,
                          style: const TextStyle(fontWeight: FontWeight.w700),
                        ),
                        if (published != null)
                          TextSpan(
                            text: '  ${formatTimeShort(context, published)}',
                            style: TextStyle(color: muted),
                          ),
                      ]),
                      style: const TextStyle(fontSize: UiTokens.textMeta),
                    ),
                    const SizedBox(height: 2),
                    // A warning stands for the text it covers: the whole post
                    // is one tap away, in the discussion.
                    Text(
                      warning.isEmpty ? _body : warning,
                      style: TextStyle(
                        fontSize: UiTokens.textBody,
                        height: 1.35,
                        fontStyle: warning.isEmpty ? null : FontStyle.italic,
                      ),
                    ),
                    if (note.attachments.isNotEmpty)
                      Padding(
                        padding: const EdgeInsets.only(top: 2),
                        child: Icon(Icons.attach_file_rounded,
                            size: 16, color: muted),
                      ),
                    TextButton(
                      onPressed: widget.onAnswer,
                      style: TextButton.styleFrom(
                        padding: EdgeInsets.zero,
                        minimumSize: const Size(48, 32),
                        alignment: Alignment.centerLeft,
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        foregroundColor: muted,
                        textStyle: Theme.of(context)
                            .textTheme
                            .labelMedium
                            ?.copyWith(fontWeight: FontWeight.w600),
                      ),
                      child: Text(context.l10n.activityReply),
                    ),
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}
