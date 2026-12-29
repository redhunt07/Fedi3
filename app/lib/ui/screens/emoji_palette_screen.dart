/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/emoji_palette_store.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/settings_group.dart';

class EmojiPaletteScreen extends StatefulWidget {
  const EmojiPaletteScreen({super.key});

  @override
  State<EmojiPaletteScreen> createState() => _EmojiPaletteScreenState();
}

class _EmojiPaletteScreenState extends State<EmojiPaletteScreen> {
  final TextEditingController _input = TextEditingController();
  List<String> _palette = const [];

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _input.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final list = await EmojiPaletteStore.read();
    if (!mounted) return;
    setState(() => _palette = list);
  }

  Future<void> _save() async {
    await EmojiPaletteStore.write(_palette);
  }

  void _add() {
    final e = _input.text.trim();
    if (e.isEmpty) return;
    setState(() {
      _palette = [..._palette, e];
      _input.clear();
    });
    _save();
  }

  void _removeAt(int index) {
    setState(() {
      _palette = [..._palette]..removeAt(index);
    });
    _save();
  }

  void _swap(int a, int b) {
    if (a < 0 || b < 0 || a >= _palette.length || b >= _palette.length) return;
    final list = [..._palette];
    final tmp = list[a];
    list[a] = list[b];
    list[b] = tmp;
    setState(() => _palette = list);
    _save();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.uiEmojiPaletteTitle)),
      body: SettingsPage(
        children: [
          SettingsGroup(
            children: [
              Padding(
                padding: const EdgeInsets.all(12),
                child: Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: _input,
                        decoration: InputDecoration(
                          hintText: context.l10n.emojiPaletteAddLabel,
                          helperText: context.l10n.emojiPaletteAddHint,
                        ),
                        onSubmitted: (_) => _add(),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Padding(
                      // Level with the field, not with its helper line.
                      padding: const EdgeInsets.only(bottom: 22),
                      child: FilledButton(
                        onPressed: _add,
                        child: Text(context.l10n.emojiPaletteAddButton),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          if (_palette.isEmpty)
            EmptyState(
              icon: Icons.emoji_emotions_outlined,
              title: context.l10n.emojiPaletteEmpty,
            )
          else
            SettingsGroup(
              children: [
                for (var i = 0; i < _palette.length; i++)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 2, 6, 2),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(_palette[i],
                              style: const TextStyle(fontSize: 22)),
                        ),
                        IconButton(
                          tooltip: context.l10n.composeMoveUp,
                          onPressed: i == 0 ? null : () => _swap(i, i - 1),
                          icon: const Icon(Icons.keyboard_arrow_up_rounded),
                        ),
                        IconButton(
                          tooltip: context.l10n.composeMoveDown,
                          onPressed: i == _palette.length - 1
                              ? null
                              : () => _swap(i, i + 1),
                          icon: const Icon(Icons.keyboard_arrow_down_rounded),
                        ),
                        IconButton(
                          tooltip: context.l10n.feedsListRemove,
                          onPressed: () => _removeAt(i),
                          icon: const Icon(Icons.delete_outline_rounded),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
        ],
      ),
    );
  }
}
