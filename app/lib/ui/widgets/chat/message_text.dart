/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

import '../../../services/actor_repository.dart';
import '../../../services/mention_resolver.dart';
import '../../../state/app_state.dart';
import '../../../utils/chat_text.dart';
import '../../screens/profile_screen.dart';
import '../../utils/open_url.dart';
import '../custom_emoji_text.dart';
import '../mention_pill.dart';

/// The text of a chat message: custom emoji are drawn, web addresses open and
/// named accounts become a [MentionPill].
class ChatMessageText extends StatefulWidget {
  const ChatMessageText(
    this.text, {
    super.key,
    required this.appState,
    required this.emojis,
    required this.style,
    this.people = const [],
    this.onDark = false,
  });

  final AppState appState;
  final String text;
  final Map<String, String> emojis;
  final TextStyle style;

  /// Who is in the chat: known without asking anybody, also by `@name` alone.
  final Iterable<ActorProfile> people;

  /// Inside one of the coloured bubbles.
  final bool onDark;

  @override
  State<ChatMessageText> createState() => _ChatMessageTextState();
}

class _ChatMessageTextState extends State<ChatMessageText> {
  List<ChatTextPart> _parts = const [];

  /// One for each link of [_parts].
  final Map<LinkPart, TapGestureRecognizer> _taps = {};

  /// Account of each mention; null when nobody has that address.
  final Map<String, String?> _actors = {};

  @override
  void initState() {
    super.initState();
    _parse();
  }

  @override
  void didUpdateWidget(ChatMessageText old) {
    super.didUpdateWidget(old);
    if (old.text != widget.text) _parse();
  }

  @override
  void dispose() {
    _forgetTaps();
    super.dispose();
  }

  void _forgetTaps() {
    for (final tap in _taps.values) {
      tap.dispose();
    }
    _taps.clear();
  }

  void _parse() {
    _forgetTaps();
    _actors.clear();
    _parts = parseChatText(widget.text);
    for (final part in _parts) {
      if (part is LinkPart) {
        _taps[part] = TapGestureRecognizer()
          ..onTap = () => unawaited(_open(part.url));
      } else if (part is MentionPart && part.host.isNotEmpty) {
        if (_member(part) == null) unawaited(_resolve(part));
      }
    }
  }

  Future<void> _resolve(MentionPart part) async {
    final known = MentionResolver.instance.peek(part.username, part.host);
    if (known != null) {
      _actors[part.text] = known;
      return;
    }
    final text = widget.text;
    final actor =
        await MentionResolver.instance.resolve(part.username, part.host);
    if (!mounted || text != widget.text) return;
    setState(() => _actors[part.text] = actor);
  }

  String? _member(MentionPart part) {
    final name = part.username.toLowerCase();
    final handle = '$name@${part.host}';
    for (final p in widget.people) {
      if (part.host.isEmpty
          ? p.preferredUsername.toLowerCase() == name
          : p.handle.toLowerCase() == handle) {
        return p.id;
      }
    }
    return null;
  }

  static final _profilePath = RegExp(r'^/(?:@|users/)[^/]+/?$');

  Future<void> _open(String url) async {
    final uri = Uri.tryParse(url);
    if (uri != null && _profilePath.hasMatch(uri.path)) {
      final config = widget.appState.config;
      if (config != null) {
        final profile = await ActorRepository.instance.getActor(url);
        if (!mounted) return;
        if (profile != null) {
          unawaited(Navigator.of(context).push(MaterialPageRoute<void>(
              builder: (_) => ProfileScreen(
                  appState: widget.appState, actorUrl: profile.id))));
          return;
        }
      }
    }
    await openUrlExternal(url);
  }

  InlineSpan? _mention(MentionPart part) {
    final actor = _member(part) ?? _actors[part.text];
    // While its server is asked the short name is already there; what turns
    // out not to be an account stays as it was written.
    if (actor == null &&
        (part.host.isEmpty || _actors.containsKey(part.text))) {
      return null;
    }
    return WidgetSpan(
      alignment: PlaceholderAlignment.middle,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 1),
        child: MentionPill(
          appState: widget.appState,
          actorUrl: actor ?? '',
          label: part.text,
          solid: widget.onDark,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final linkColor = widget.onDark
        ? widget.style.color
        : Theme.of(context).colorScheme.primary;
    final linkStyle = TextStyle(
      color: linkColor,
      decoration: TextDecoration.underline,
      decorationColor: linkColor?.withAlpha(150),
    );
    return Text.rich(TextSpan(
      style: widget.style,
      children: [
        for (final part in _parts)
          ...switch (part) {
            LinkPart() => [
                TextSpan(
                    text: part.text, style: linkStyle, recognizer: _taps[part]),
              ],
            MentionPart() => [_mention(part) ?? TextSpan(text: part.text)],
            PlainPart() => CustomEmojiText.spans(context, part.text,
                emojis: widget.emojis, style: widget.style),
          },
      ],
    ));
  }
}
