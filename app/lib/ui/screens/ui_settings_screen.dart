/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/ui_prefs.dart';
import '../../state/app_state.dart';
import '../widgets/feed_video.dart';
import '../widgets/settings_group.dart';
import 'emoji_palette_screen.dart';
import 'gif_settings_screen.dart';
import '../theme/ui_tokens.dart';

class UiSettingsScreen extends StatelessWidget {
  const UiSettingsScreen({super.key, required this.appState});

  final AppState appState;

  static const _accents = <int>[
    0xFF4AA8FF,
    0xFF7B61FF,
    0xFF00C2A8,
    0xFFFF5C5C,
    0xFFFFC542,
    0xFF00A2FF,
  ];

  void _push(BuildContext context, Widget page) =>
      Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: appState,
      builder: (context, _) {
        final l10n = context.l10n;
        final prefs = appState.prefs;
        return Scaffold(
          appBar: AppBar(title: Text(l10n.uiSettingsTitle)),
          body: SettingsPage(
            children: [
              SettingsGroup(
                hint: l10n.uiFontSizeHint,
                children: [
                  SettingsChoice<UiThemeMode>(
                    icon: Icons.dark_mode_outlined,
                    title: l10n.uiTheme,
                    value: prefs.themeMode,
                    options: {
                      UiThemeMode.system: l10n.uiThemeSystem,
                      UiThemeMode.light: l10n.uiThemeLight,
                      UiThemeMode.dark: l10n.uiThemeDark,
                    },
                    onChanged: (value) => appState.updatePrefs(
                        (current) => current.copyWith(themeMode: value)),
                  ),
                  SettingsBody(
                    title: l10n.uiAccent,
                    child: Wrap(
                      spacing: 14,
                      runSpacing: 10,
                      children: [
                        for (final (index, color) in _accents.indexed)
                          _AccentDot(
                            color: Color(color),
                            label: '${l10n.settingsAccentName} ${index + 1}',
                            selected: color == prefs.accent,
                            onTap: () => appState.updatePrefs(
                                (current) => current.copyWith(accent: color)),
                          ),
                      ],
                    ),
                  ),
                  SettingsChoice<String>(
                    icon: Icons.language_rounded,
                    title: l10n.uiLanguage,
                    value: prefs.localeTag.trim(),
                    options: {
                      '': l10n.uiLanguageSystem,
                      'en': 'English',
                      'it': 'Italiano',
                    },
                    onChanged: (value) => appState.updatePrefs(
                        (current) => current.copyWith(localeTag: value)),
                  ),
                  SettingsChoice<UiDensity>(
                    icon: Icons.density_medium_rounded,
                    title: l10n.uiDensity,
                    value: prefs.density,
                    options: {
                      UiDensity.normal: l10n.uiDensityNormal,
                      UiDensity.compact: l10n.uiDensityCompact,
                    },
                    onChanged: (value) => appState.updatePrefs(
                        (current) => current.copyWith(density: value)),
                  ),
                  SettingsSlider(
                    title: l10n.uiFontSize,
                    label: '${(prefs.textScale * 100).round()}%',
                    value: prefs.textScale,
                    min: 0.85,
                    max: 1.25,
                    divisions: 8,
                    onChanged: (value) => appState.updatePrefs(
                        (current) => current.copyWith(textScale: value)),
                  ),
                ],
              ),
              SettingsGroup(
                children: [
                  // Computers never play videos by themselves in the feed.
                  if (FeedVideoStage.supported)
                    SettingsSwitch(
                      icon: Icons.play_circle_outline_rounded,
                      title: l10n.uiAutoplayTitle,
                      subtitle: l10n.uiAutoplayHint,
                      value: prefs.mediaAutoplay,
                      onChanged: (value) => appState.updatePrefs(
                          (current) => current.copyWith(mediaAutoplay: value)),
                    ),
                  SettingsChoice<MediaQuality>(
                    icon: Icons.high_quality_outlined,
                    title: l10n.mediaQualityTitle,
                    value: prefs.mediaQuality,
                    options: {
                      MediaQuality.standard: l10n.mediaQualityStandard,
                      MediaQuality.high: l10n.mediaQualityHigh,
                    },
                    onChanged: (value) => appState.updatePrefs(
                        (current) => current.copyWith(mediaQuality: value)),
                  ),
                  SettingsRow(
                    icon: Icons.gif_box_outlined,
                    title: l10n.gifSettingsTitle,
                    subtitle: l10n.gifSettingsHint,
                    onTap: () =>
                        _push(context, GifSettingsScreen(appState: appState)),
                  ),
                ],
              ),
              SettingsGroup(
                children: [
                  SettingsRow(
                    icon: Icons.emoji_emotions_outlined,
                    title: l10n.uiEmojiPaletteTitle,
                    subtitle: l10n.uiEmojiPaletteHint,
                    onTap: () => _push(context, const EmojiPaletteScreen()),
                  ),
                  SettingsRow(
                    icon: Icons.apps_rounded,
                    title: l10n.uiEmojiPickerTitle,
                    subtitle: l10n.uiEmojiPickerHint,
                    onTap: () => _push(
                        context, _EmojiPickerSettings(appState: appState)),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}

class _AccentDot extends StatelessWidget {
  const _AccentDot({
    required this.color,
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final Color color;
  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Semantics(
        button: true,
        selected: selected,
        label: label,
        child: InkResponse(
          radius: 26,
          onTap: onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 160),
            width: 40,
            height: 40,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: color,
              border: Border.all(
                color: selected
                    ? Theme.of(context).colorScheme.onSurface
                    : Colors.transparent,
                width: 3,
              ),
            ),
            child: selected
                ? const Icon(Icons.check_rounded, size: 20, color: Colors.white)
                : null,
          ),
        ),
      );
}

class _EmojiPickerSettings extends StatelessWidget {
  const _EmojiPickerSettings({required this.appState});

  final AppState appState;

  static const _samples = [
    '😀',
    '😄',
    '😍',
    '🥳',
    '✨',
    '🔥',
    '👍',
    '❤️',
    '🙏',
    '👀',
    '😂',
    '🤔'
  ];

  void _preset(double scale, int columns) => appState.updatePrefs((current) =>
      current.copyWith(emojiPickerScale: scale, emojiPickerColumns: columns));

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: appState,
        builder: (context, _) {
          final l10n = context.l10n;
          final prefs = appState.prefs;
          return Scaffold(
            appBar: AppBar(title: Text(l10n.uiEmojiPickerTitle)),
            body: SettingsPage(
              children: [
                SettingsGroup(
                  title: l10n.uiEmojiPickerPreviewLabel,
                  children: [SettingsBody(child: _preview(context, prefs))],
                ),
                SettingsGroup(
                  children: [
                    SettingsBody(
                      title: l10n.uiEmojiPickerPresetLabel,
                      child: Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: [
                          OutlinedButton(
                            onPressed: () => _preset(0.85, 10),
                            child: Text(l10n.uiEmojiPickerPresetCompact),
                          ),
                          OutlinedButton(
                            onPressed: () => _preset(1, 8),
                            child: Text(l10n.uiEmojiPickerPresetComfort),
                          ),
                          OutlinedButton(
                            onPressed: () => _preset(1.3, 6),
                            child: Text(l10n.uiEmojiPickerPresetLarge),
                          ),
                        ],
                      ),
                    ),
                    SettingsSlider(
                      title: l10n.uiEmojiPickerSizeLabel,
                      label: '${(prefs.emojiPickerScale * 100).round()}%',
                      value: prefs.emojiPickerScale,
                      min: 0.7,
                      max: 1.6,
                      divisions: 9,
                      onChanged: (value) => appState.updatePrefs((current) =>
                          current.copyWith(emojiPickerScale: value)),
                    ),
                    SettingsSlider(
                      title: l10n.uiEmojiPickerColumnsLabel,
                      label: '${prefs.emojiPickerColumns}',
                      value: prefs.emojiPickerColumns.toDouble(),
                      min: 5,
                      max: 12,
                      divisions: 7,
                      onChanged: (value) => appState.updatePrefs((current) =>
                          current.copyWith(emojiPickerColumns: value.round())),
                    ),
                    SettingsChoice<EmojiPickerStyle>(
                      title: l10n.uiEmojiPickerStyleLabel,
                      value: prefs.emojiPickerStyle,
                      options: {
                        EmojiPickerStyle.image: l10n.uiEmojiPickerStyleImage,
                        EmojiPickerStyle.text: l10n.uiEmojiPickerStyleText,
                      },
                      onChanged: (value) => appState.updatePrefs((current) =>
                          current.copyWith(emojiPickerStyle: value)),
                    ),
                  ],
                ),
              ],
            ),
          );
        },
      );

  Widget _preview(BuildContext context, UiPrefs prefs) => LayoutBuilder(
        builder: (context, box) {
          const spacing = 8.0;
          final columns = prefs.emojiPickerColumns.clamp(4, 12);
          final size = ((box.maxWidth - spacing * (columns - 1)) / columns)
              .clamp(24.0, 64.0);
          return Wrap(
            spacing: spacing,
            runSpacing: spacing,
            children: [
              for (final emoji in _samples)
                Container(
                  width: size,
                  height: size,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color:
                        Theme.of(context).colorScheme.surfaceContainerHighest,
                    borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
                  ),
                  child: Text(emoji,
                      style: TextStyle(
                          fontSize: (20.0 * prefs.emojiPickerScale)
                              .clamp(16.0, 30.0))),
                ),
            ],
          );
        },
      );
}
