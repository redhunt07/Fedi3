/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../services/actor_repository.dart';
import '../../services/people_search.dart';
import '../theme/ui_tokens.dart';
import 'custom_emoji_text.dart';
import 'status_avatar.dart';

/// The mention being written in [text] when the cursor is at [cursor]: where its
/// `@` is and what follows it. Null when the cursor is not in a mention.
({int start, String typed})? mentionAt(String text, int cursor) {
  if (cursor < 0 || cursor > text.length) return null;
  final match = _mention.firstMatch(text.substring(0, cursor));
  if (match == null) return null;
  final typed = match.group(1)!;
  return (start: cursor - typed.length - 1, typed: typed);
}

// An `@` in the middle of a word is an e-mail address, not a mention.
final _mention = RegExp(
    r'(?<![\p{L}\p{N}_.@/-])@([\p{L}\p{N}_][\p{L}\p{N}_.-]*(?:@[\w.-]*)?)$',
    unicode: true);

/// Proposes people while a mention is written in the text field [child]: after
/// `@` and a letter a list opens next to the cursor, and who is chosen becomes
/// `@name@server`. Arrows, Enter, Tab and Esc work from the keyboard.
class MentionSuggestions extends StatefulWidget {
  const MentionSuggestions({
    super.key,
    required this.controller,
    required this.focusNode,
    required this.child,
    this.first = const [],
    this.network = true,
  });

  final TextEditingController controller;
  final FocusNode focusNode;
  final Widget child;

  /// Who comes before everybody else, such as the members of a chat.
  final Iterable<ActorProfile> first;

  /// Also asks the relay. Without it nothing of what is typed leaves the device.
  final bool network;

  @override
  State<MentionSuggestions> createState() => _MentionSuggestionsState();
}

class _MentionSuggestionsState extends State<MentionSuggestions> {
  static const _shown = 6;
  static const _rowHeight = 52.0;

  final _portal = OverlayPortalController();
  Timer? _debounce;
  ScrollPosition? _scroll;
  List<ActorProfile> _people = const [];
  int _selected = 0;

  /// What the list answers to, and the mention closed with Esc.
  String? _typed;
  int? _dismissedAt;
  int _generation = 0;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_onText);
    widget.focusNode.addListener(_onText);
  }

  @override
  void didUpdateWidget(MentionSuggestions old) {
    super.didUpdateWidget(old);
    if (old.controller != widget.controller) {
      old.controller.removeListener(_onText);
      widget.controller.addListener(_onText);
    }
    if (old.focusNode != widget.focusNode) {
      old.focusNode.removeListener(_onText);
      widget.focusNode.addListener(_onText);
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _scroll?.removeListener(_onScroll);
    _scroll = Scrollable.maybeOf(context)?.position?..addListener(_onScroll);
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _scroll?.removeListener(_onScroll);
    widget.controller.removeListener(_onText);
    widget.focusNode.removeListener(_onText);
    super.dispose();
  }

  /// The list stays next to the cursor.
  void _onScroll() {
    if (_people.isNotEmpty) setState(() {});
  }

  ({int start, String typed})? get _current {
    final value = widget.controller.value;
    if (!widget.focusNode.hasFocus || !value.selection.isCollapsed) return null;
    return mentionAt(value.text, value.selection.baseOffset);
  }

  void _onText() {
    final mention = _current;
    if (mention == null) _dismissedAt = null;
    if (mention == null || mention.start == _dismissedAt) return _close();
    if (mention.typed == _typed) return;
    _typed = mention.typed;
    _debounce?.cancel();
    final generation = ++_generation;
    // Who no longer fits goes away at once.
    _show([
      for (final p in _people)
        if (p.matches(mention.typed)) p
    ]);
    _debounce = Timer(const Duration(milliseconds: 200),
        () => unawaited(_search(mention.typed, generation)));
  }

  Future<void> _search(String typed, int generation) async {
    final config = ActorRepository.instance.core?.call();
    final first = widget.first.where((p) => p.matches(typed)).toList();
    bool current() => mounted && generation == _generation;
    if (!current()) return;
    if (config == null) return _show(first);
    final base = config.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    final self = '$base/users/${config.username.trim()}';
    final ids = {self, for (final p in first) p.id};
    try {
      final found = PeopleSearch(config).find(typed,
          // One letter says too little to ask the relay.
          source: widget.network && typed.length > 1 ? 'all' : 'local',
          limit: 12);
      await for (final step in found) {
        if (!current()) return;
        _show([
          ...first,
          for (final p in step.people)
            if (p.preferredUsername.isNotEmpty && !ids.contains(p.id)) p,
        ]);
      }
    } catch (_) {
      // Without suggestions the address can still be written by hand.
      if (current()) _show(first);
    }
  }

  void _show(List<ActorProfile> people) {
    final chosen = _people.elementAtOrNull(_selected)?.id;
    setState(() {
      _people = people.take(_shown).toList();
      // The row under the finger or the cursor does not change person.
      _selected = math.max(0, _people.indexWhere((p) => p.id == chosen));
    });
    if (_people.isEmpty) {
      _portal.hide();
    } else if (!_portal.isShowing) {
      _selected = 0;
      _portal.show();
    }
  }

  void _close() {
    _debounce?.cancel();
    _generation++;
    _typed = null;
    if (_people.isEmpty) return;
    _show(const []);
  }

  void _choose(ActorProfile person) {
    final mention = _current;
    if (mention == null) return;
    final value = widget.controller.value;
    final end = value.selection.baseOffset;
    // The rest of a word already written after the cursor is replaced too.
    final rest =
        RegExp(r'^[\w.@-]*').firstMatch(value.text.substring(end))![0]!.length;
    final after = value.text.substring(end + rest);
    final name = '@${person.handle}';
    final space = after.startsWith(RegExp(r'\s')) ? '' : ' ';
    widget.controller.value = TextEditingValue(
      text: '${value.text.substring(0, mention.start)}$name$space$after',
      selection:
          TextSelection.collapsed(offset: mention.start + name.length + 1),
    );
    _close();
  }

  KeyEventResult _onKey(FocusNode _, KeyEvent event) {
    if (_people.isEmpty || event is KeyUpEvent) return KeyEventResult.ignored;
    final keys = HardwareKeyboard.instance;
    if (keys.isControlPressed ||
        keys.isMetaPressed ||
        keys.isAltPressed ||
        keys.isShiftPressed) {
      return KeyEventResult.ignored;
    }
    switch (event.logicalKey) {
      case LogicalKeyboardKey.arrowDown:
        setState(() => _selected = (_selected + 1) % _people.length);
      case LogicalKeyboardKey.arrowUp:
        setState(() => _selected = (_selected - 1) % _people.length);
      case LogicalKeyboardKey.enter ||
            LogicalKeyboardKey.numpadEnter ||
            LogicalKeyboardKey.tab:
        _choose(_people[_selected]);
      case LogicalKeyboardKey.escape:
        _dismissedAt = _current?.start;
        _close();
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  /// Where the `@` is, in the coordinates of [overlay].
  Rect? _anchor(RenderBox overlay) {
    final field = widget.focusNode.context
        ?.findAncestorStateOfType<EditableTextState>()
        ?.renderEditable;
    final mention = _current;
    if (field == null || !field.attached || mention == null) return null;
    final at = field.getLocalRectForCaret(TextPosition(offset: mention.start));
    final rect = MatrixUtils.transformRect(field.getTransformTo(overlay), at);
    // A field shorter than its text keeps the cursor on a line that it shows.
    final visible = MatrixUtils.transformRect(
        field.getTransformTo(overlay), Offset.zero & field.size);
    final double top = rect.top.clamp(
        visible.top, math.max(visible.top, visible.bottom - rect.height));
    return Rect.fromLTWH(rect.left, top, rect.width, rect.height);
  }

  @override
  Widget build(BuildContext context) {
    return OverlayPortal.overlayChildLayoutBuilder(
      controller: _portal,
      overlayChildBuilder: (context, info) {
        final overlay =
            Overlay.of(this.context).context.findRenderObject() as RenderBox?;
        final anchor = overlay == null ? null : _anchor(overlay);
        if (anchor == null) return const SizedBox.shrink();
        return _place(context, anchor, info.overlaySize);
      },
      child: Focus(
        canRequestFocus: false,
        skipTraversal: true,
        onKeyEvent: _onKey,
        child: widget.child,
      ),
    );
  }

  Widget _place(BuildContext context, Rect anchor, Size size) {
    const gap = 6.0;
    final insets = MediaQuery.viewInsetsOf(context);
    final padding = MediaQuery.paddingOf(context);
    final bottom = size.height - insets.bottom;
    final wanted = _people.length * _rowHeight + 8;
    final below = bottom - anchor.bottom - gap * 2;
    final above = anchor.top - padding.top - gap * 2;
    final under = below >= wanted || below >= above;
    final height =
        math.min(wanted, math.max(_rowHeight, under ? below : above));
    final width = math.min(340.0, size.width - 24);
    return Stack(
      children: [
        Positioned(
          left: (anchor.left - 12).clamp(12, size.width - width - 12),
          top: under ? anchor.bottom + gap : null,
          bottom: under ? null : size.height - anchor.top + gap,
          width: width,
          height: height,
          // A click here must not take the cursor away from the text.
          child: TextFieldTapRegion(child: _list(context)),
        ),
      ],
    );
  }

  Widget _list(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      elevation: 6,
      color: scheme.surfaceContainerHigh,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(UiTokens.radiusInput),
        side: BorderSide(color: scheme.outlineVariant),
      ),
      child: ListView.builder(
        padding: const EdgeInsets.symmetric(vertical: 4),
        itemExtent: _rowHeight,
        itemCount: _people.length,
        itemBuilder: (context, index) {
          final person = _people[index];
          return InkWell(
            key: ValueKey('mention-${person.id}'),
            canRequestFocus: false,
            onTap: () => _choose(person),
            child: Ink(
              color: index == _selected ? scheme.primary.withAlpha(36) : null,
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Row(
                children: [
                  StatusAvatar(
                      imageUrl: person.iconUrl,
                      size: 34,
                      showStatus: false,
                      statusKey: person.statusKey),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        CustomEmojiText(
                          person.displayName,
                          emojis: person.emojis,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        Text(
                          '@${person.handle}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                              fontSize: UiTokens.textMeta,
                              color: scheme.onSurfaceVariant),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}
