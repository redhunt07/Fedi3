/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/private_post.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../utils/mfm_codec.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../widgets/private_post_card.dart';

/// A private post with its answers and the field to answer it.
class PrivatePostScreen extends StatefulWidget {
  const PrivatePostScreen({
    super.key,
    required this.appState,
    required this.post,
    this.answer = false,
  });

  final AppState appState;
  final PrivatePost post;

  /// Opens with the keyboard on the answer.
  final bool answer;

  @override
  State<PrivatePostScreen> createState() => _PrivatePostScreenState();
}

class _PrivatePostScreenState extends State<PrivatePostScreen> {
  final _text = TextEditingController();
  final _focus = FocusNode();
  StreamSubscription<CoreEvent>? _stream;
  late PrivatePost _post = widget.post;
  List<PrivatePost> _answers = const [];
  bool _sending = false;

  /// The friend the answer is for, when the author answers one of them.
  String? _to;
  String _toName = '';

  /// The same for every try of one answer, so that it is not sent twice.
  String _clientId = _newClientId();

  static String _newClientId() =>
      'a${DateTime.now().microsecondsSinceEpoch.toRadixString(36)}';

  @override
  void initState() {
    super.initState();
    _load();
    if (widget.answer) {
      WidgetsBinding.instance
          .addPostFrameCallback((_) => _focus.requestFocus());
    }
    final cfg = widget.appState.config;
    if (cfg != null) {
      _stream = CoreEventStream(config: cfg)
          .stream(kind: 'chat', reconnect: true)
          .listen((event) {
        if (event.activityId == _post.threadId) _load();
      }, onError: (_) {});
    }
  }

  @override
  void dispose() {
    _stream?.cancel();
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null ? null : CoreApi(config: cfg);
  }

  Future<void> _load() async {
    final api = _api;
    if (api == null) return;
    try {
      final (post, answers) = await api.fetchPrivateReplies(_post.id);
      if (!mounted) return;
      if (post == null) {
        // Deleted, here or by its author.
        Navigator.of(context).maybePop();
        return;
      }
      setState(() {
        _post = post;
        _answers = answers;
      });
    } catch (_) {
      // What is shown stays; the next event reads again.
    }
  }

  Future<void> _answerTo(PrivatePost answer) async {
    String name = answer.author;
    try {
      name = (await ActorRepository.instance.getActor(answer.author))
              ?.displayName ??
          name;
    } catch (_) {
      // The address is shown instead.
    }
    if (!mounted) return;
    setState(() {
      _to = answer.author;
      _toName = name;
    });
    _focus.requestFocus();
  }

  Future<void> _send() async {
    final api = _api;
    final text = _text.text.trim();
    if (api == null || text.isEmpty || _sending) return;
    setState(() => _sending = true);
    try {
      await api.sendPrivatePost(
        html: MfmCodec.toHtml(text),
        replyTo: _post.id,
        to: _to,
        clientId: _clientId,
      );
      if (!mounted) return;
      _text.clear();
      _clientId = _newClientId();
      setState(() => _to = null);
      await _load();
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.composeErrGeneric('$e'))));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  /// Says who will read the answer, before it is written.
  String _readers(BuildContext context) {
    final l = context.l10n;
    if (!_post.friends) return l.privateAnswerCommunity;
    if (!_post.mine) return l.privateAnswerAuthorOnly;
    return _to == null
        ? l.privateAnswerAllFriends
        : l.privateAnswerOnlyTo(_toName);
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final edge = postsEdgeToEdge(context);
    // In the thread of the local account, what a friend wrote can be answered
    // to that friend alone.
    final ownFriends = _post.friends && _post.mine;
    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(
        title: Text(_post.friends
            ? l.privateFriends
            : (_post.threadTitle.isEmpty
                ? l.privateCommunity
                : _post.threadTitle)),
      ),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: Column(
            children: [
              Expanded(
                child: ListView(
                  padding: edge
                      ? const EdgeInsets.only(bottom: 16)
                      : const EdgeInsets.all(16),
                  children: [
                    PrivatePostCard(
                      appState: widget.appState,
                      post: _post,
                      onChanged: _load,
                      onReply: _focus.requestFocus,
                    ),
                    for (final answer in _answers)
                      Padding(
                        padding:
                            EdgeInsets.symmetric(horizontal: edge ? 14 : 18),
                        child: PrivatePostCard(
                          key: ValueKey(answer.id),
                          appState: widget.appState,
                          post: answer,
                          answer: true,
                          onChanged: _load,
                          onReply: ownFriends && !answer.mine
                              ? () => _answerTo(answer)
                              : null,
                        ),
                      ),
                  ],
                ),
              ),
              Material(
                color: scheme.surface,
                child: SafeArea(
                  top: false,
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Icon(Icons.lock_rounded,
                                size: 13, color: scheme.onSurfaceVariant),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Text(
                                _readers(context),
                                style: TextStyle(
                                    color: scheme.onSurfaceVariant,
                                    fontSize: UiTokens.textCaption),
                              ),
                            ),
                            if (_to != null)
                              InkWell(
                                onTap: () => setState(() => _to = null),
                                child: Padding(
                                  padding: const EdgeInsets.all(4),
                                  child: Icon(Icons.close_rounded,
                                      size: 16, color: scheme.onSurfaceVariant),
                                ),
                              ),
                          ],
                        ),
                        const SizedBox(height: 6),
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.end,
                          children: [
                            Expanded(
                              child: TextField(
                                controller: _text,
                                focusNode: _focus,
                                minLines: 1,
                                maxLines: 5,
                                textCapitalization:
                                    TextCapitalization.sentences,
                                decoration: InputDecoration(
                                  hintText: l.privateAnswerHint,
                                  isDense: true,
                                  border: OutlineInputBorder(
                                    borderRadius: BorderRadius.circular(
                                        UiTokens.radiusInput),
                                  ),
                                ),
                                onChanged: (_) => setState(() {}),
                              ),
                            ),
                            const SizedBox(width: 4),
                            IconButton.filled(
                              tooltip: l.activityReply,
                              onPressed: _sending || _text.text.trim().isEmpty
                                  ? null
                                  : _send,
                              icon: _sending
                                  ? const SizedBox(
                                      width: 18,
                                      height: 18,
                                      child: CircularProgressIndicator(
                                          strokeWidth: 2),
                                    )
                                  : const Icon(Icons.send_rounded),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
