/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../../utils/muted_words.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';

/// Mutes or unmutes [word] and says so, with a way back.
Future<void> setWordMuted(
  BuildContext context,
  AppState appState,
  String word,
  bool muted,
) async {
  final config = appState.config;
  if (config == null) return;
  final api = CoreApi(config: config);
  final l = context.l10n;
  final messenger = ScaffoldMessenger.of(context);
  void say(String text, {VoidCallback? undo}) {
    messenger.hideCurrentSnackBar();
    messenger.showSnackBar(SnackBar(
      content: Text(text),
      action:
          undo == null ? null : SnackBarAction(label: l.undo, onPressed: undo),
    ));
  }

  final store = ModerationStore.instance;
  try {
    final stored = await store.setWordMuted(api, word, muted);
    say(
      muted ? l.muteWordsMuted(stored) : l.muteWordsUnmuted(stored),
      undo: () =>
          store.setWordMuted(api, stored, !muted).catchError((Object _) => ''),
    );
  } catch (e) {
    say(l.err('$e'));
  }
}

/// The hashtags of a post as muted entries (`#tag`), each one once.
Set<String> _entries(List<String> hashtags) =>
    hashtags.map((tag) => MutedWords.normalize('#$tag')).nonNulls.toSet();

/// How many hashtags of a post its menu offers to mute: the rest are in the sheet.
const _menuHashtags = 3;

/// Entries for the menu of a post, a [PopupMenuButton] whose value type is
/// [Object]: its first hashtags, one tap each, then the sheet for any word.
/// A hashtag gives `(tag, muted)` as value, the sheet `'words'`.
List<PopupMenuEntry<Object>> mutedWordMenuEntries(
    BuildContext context, List<String> hashtags) {
  final l = context.l10n;
  final store = ModerationStore.instance;
  PopupMenuItem<Object> entry(Object value, String label) => PopupMenuItem(
        value: value,
        child: Row(
          children: [
            const Icon(Icons.volume_off_outlined, size: 20),
            const SizedBox(width: 12),
            Flexible(child: Text(label, overflow: TextOverflow.ellipsis)),
          ],
        ),
      );
  final tags = _entries(hashtags).take(_menuHashtags);
  return [
    for (final tag in tags)
      store.isWordMuted(tag)
          ? entry((tag, false), l.noteUnmuteHashtag(tag))
          : entry((tag, true), l.noteMuteHashtag(tag)),
    entry('words', l.noteMuteWords),
  ];
}

/// Opens the muted words, with the hashtags of a post one tap away.
Future<void> showMutedWords(
  BuildContext context,
  AppState appState, {
  List<String> hashtags = const [],
}) =>
    showAppSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => Padding(
        // The field stays above the keyboard.
        padding:
            EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                context.l10n.muteWordsTitle,
                style: Theme.of(context)
                    .textTheme
                    .titleMedium
                    ?.copyWith(fontWeight: FontWeight.w800),
              ),
              const SizedBox(height: 12),
              MutedWordsEditor(appState: appState, hashtags: hashtags),
            ],
          ),
        ),
      ),
    );

/// The muted words and hashtags: a field to add one, and each with its way
/// back. The same in the sheet of a post and in the settings.
class MutedWordsEditor extends StatefulWidget {
  const MutedWordsEditor({
    super.key,
    required this.appState,
    this.hashtags = const [],
  });

  final AppState appState;

  /// Hashtags of the post the editor was opened from, without the `#`.
  final List<String> hashtags;

  @override
  State<MutedWordsEditor> createState() => _MutedWordsEditorState();
}

class _MutedWordsEditorState extends State<MutedWordsEditor> {
  final _store = ModerationStore.instance;
  final _field = TextEditingController();
  String? _error;

  @override
  void initState() {
    super.initState();
    final config = widget.appState.config;
    if (config != null && widget.appState.isRunning) {
      // The list may have changed on another device.
      _store.loadWords(CoreApi(config: config)).catchError((Object _) {});
    }
  }

  @override
  void dispose() {
    _field.dispose();
    super.dispose();
  }

  Future<void> _add() async {
    final word = MutedWords.normalize(_field.text);
    if (word == null) {
      setState(() => _error = context.l10n.muteWordsInvalid);
      return;
    }
    setState(() => _error = null);
    _field.clear();
    await setWordMuted(context, widget.appState, word, true);
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final hint =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    return ListenableBuilder(
      listenable: _store,
      builder: (context, _) {
        final suggested = _entries(widget.hashtags);
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(l.muteWordsHint, style: hint),
            if (suggested.isNotEmpty) ...[
              const SizedBox(height: 16),
              Text(l.muteWordsInPost,
                  style: const TextStyle(fontWeight: FontWeight.w700)),
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  for (final tag in suggested)
                    FilterChip(
                      label: Text(tag),
                      avatar: _store.isWordMuted(tag)
                          ? null
                          : const Icon(Icons.volume_off_outlined, size: 18),
                      selected: _store.isWordMuted(tag),
                      onSelected: (muted) =>
                          setWordMuted(context, widget.appState, tag, muted),
                    ),
                ],
              ),
            ],
            const SizedBox(height: 16),
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: TextField(
                    controller: _field,
                    autocorrect: false,
                    textInputAction: TextInputAction.done,
                    maxLength: 80,
                    decoration: InputDecoration(
                      hintText: l.muteWordsField,
                      errorText: _error,
                      counterText: '',
                      isDense: true,
                    ),
                    onSubmitted: (_) => _add(),
                  ),
                ),
                const SizedBox(width: 8),
                FilledButton(onPressed: _add, child: Text(l.muteWordsAdd)),
              ],
            ),
            const SizedBox(height: 12),
            if (_store.words.isEmpty)
              Text(l.muteWordsNone, style: hint)
            else
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  for (final word in _store.words)
                    InputChip(
                      key: ValueKey(word),
                      label: Text(word),
                      deleteButtonTooltipMessage: l.muteWordsRemove(word),
                      onDeleted: () =>
                          setWordMuted(context, widget.appState, word, false),
                    ),
                ],
              ),
          ],
        );
      },
    );
  }
}
