/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';

/// Rows that belong together, on one surface with thin lines between them.
class SettingsGroup extends StatelessWidget {
  const SettingsGroup({
    super.key,
    this.title,
    this.hint,
    required this.children,
  });

  final String? title;

  /// Explains the whole group, below it.
  final String? hint;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    if (children.isEmpty) return const SizedBox.shrink();
    final scheme = Theme.of(context).colorScheme;
    final muted =
        TextStyle(color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta);
    return Padding(
      padding: const EdgeInsets.only(bottom: 22),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (title != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
              child: Semantics(
                header: true,
                child: Text(
                  title!,
                  style: muted.copyWith(fontWeight: FontWeight.w700),
                ),
              ),
            ),
          Material(
            color: scheme.surface,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              side: BorderSide(color: scheme.outlineVariant),
            ),
            clipBehavior: Clip.antiAlias,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final (index, child) in children.indexed) ...[
                  if (index > 0) const Divider(height: 1, indent: 16),
                  child,
                ],
              ],
            ),
          ),
          if (hint != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
              child: Text(hint!, style: muted),
            ),
        ],
      ),
    );
  }
}

/// A row that opens something, or shows a value.
class SettingsRow extends StatelessWidget {
  const SettingsRow({
    super.key,
    required this.title,
    this.subtitle,
    this.icon,
    this.value,
    this.trailing,
    this.onTap,
    this.danger = false,
  });

  final String title;
  final String? subtitle;
  final IconData? icon;

  /// Current choice, on the right.
  final String? value;

  /// Replaces the arrow.
  final Widget? trailing;
  final VoidCallback? onTap;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = danger ? scheme.error : null;
    final muted = scheme.onSurfaceVariant;
    return ListTile(
      minTileHeight: 52,
      contentPadding: const EdgeInsets.symmetric(horizontal: 16),
      horizontalTitleGap: 14,
      leading: icon == null ? null : Icon(icon, color: color ?? muted),
      title: Text(title,
          style: TextStyle(
              fontSize: UiTokens.textTitle,
              fontWeight: FontWeight.w500,
              color: color)),
      subtitle: subtitle == null || subtitle!.isEmpty
          ? null
          : Text(subtitle!,
              style: TextStyle(fontSize: UiTokens.textMeta, color: muted)),
      trailing: trailing ??
          (value == null && onTap == null
              ? null
              : Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (value != null)
                      ConstrainedBox(
                        constraints: BoxConstraints(
                            maxWidth: MediaQuery.sizeOf(context).width * 0.35),
                        child: Text(
                          value!,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                              fontSize: UiTokens.textLabel, color: muted),
                        ),
                      ),
                    if (onTap != null && !danger)
                      Icon(Icons.chevron_right_rounded, color: muted),
                  ],
                )),
      onTap: onTap,
    );
  }
}

/// A row with a switch; the whole of it can be tapped.
class SettingsSwitch extends StatelessWidget {
  const SettingsSwitch({
    super.key,
    required this.title,
    required this.value,
    required this.onChanged,
    this.subtitle,
    this.icon,
  });

  final String title;
  final String? subtitle;
  final IconData? icon;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return SwitchListTile(
      contentPadding: const EdgeInsets.symmetric(horizontal: 16),
      secondary: icon == null ? null : Icon(icon, color: muted),
      title: Text(title,
          style: const TextStyle(
              fontSize: UiTokens.textTitle, fontWeight: FontWeight.w500)),
      subtitle: subtitle == null
          ? null
          : Text(subtitle!,
              style: TextStyle(fontSize: UiTokens.textMeta, color: muted)),
      value: value,
      onChanged: onChanged,
    );
  }
}

/// One of a few values, chosen from a sheet that closes by itself.
class SettingsChoice<T> extends StatelessWidget {
  const SettingsChoice({
    super.key,
    required this.title,
    required this.value,
    required this.options,
    required this.onChanged,
    this.subtitle,
    this.icon,
  });

  final String title;
  final String? subtitle;
  final IconData? icon;
  final T value;
  final Map<T, String> options;
  final ValueChanged<T>? onChanged;

  Future<void> _pick(BuildContext context) async {
    final picked = await showAppSheet<(T,)>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => ListView(
        shrinkWrap: true,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 0, 24, 8),
            child: Text(title,
                style: Theme.of(context)
                    .textTheme
                    .titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
          ),
          for (final option in options.entries)
            ListTile(
              contentPadding: const EdgeInsets.symmetric(horizontal: 24),
              title: Text(option.value),
              selected: option.key == value,
              trailing:
                  option.key == value ? const Icon(Icons.check_rounded) : null,
              onTap: () => Navigator.of(context).pop((option.key,)),
            ),
        ],
      ),
    );
    if (picked != null) onChanged?.call(picked.$1);
  }

  @override
  Widget build(BuildContext context) {
    final chosen = options[value];
    // A long choice goes below the title, where it can be read in full.
    final below = subtitle == null && (chosen?.length ?? 0) > 16;
    return SettingsRow(
      title: title,
      subtitle: below ? chosen : subtitle,
      icon: icon,
      value: below ? null : chosen,
      onTap: onChanged == null ? null : () => _pick(context),
    );
  }
}

/// Scrolling body of a settings page, in one readable column.
class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.children, this.controller});

  final List<Widget> children;
  final ScrollController? controller;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
        builder: (context, box) {
          final side = ((box.maxWidth - UiTokens.contentMaxWidth) / 2)
              .clamp(16.0, double.infinity);
          return ListView(
            controller: controller,
            padding: EdgeInsets.fromLTRB(side, 12, side, 32),
            children: children,
          );
        },
      );
}

/// Something other than a row inside a [SettingsGroup], such as a field.
class SettingsBody extends StatelessWidget {
  const SettingsBody({super.key, this.title, required this.child});

  final String? title;
  final Widget child;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (title != null) ...[
              Text(title!,
                  style: const TextStyle(
                      fontSize: UiTokens.textTitle,
                      fontWeight: FontWeight.w500)),
              const SizedBox(height: 10),
            ],
            child,
          ],
        ),
      );
}

/// A value chosen on a line, with the value itself beside the title.
class SettingsSlider extends StatelessWidget {
  const SettingsSlider({
    super.key,
    required this.title,
    required this.label,
    required this.value,
    required this.min,
    required this.max,
    required this.divisions,
    required this.onChanged,
  });

  final String title;
  final String label;
  final double value;
  final double min;
  final double max;
  final int divisions;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
        child: Column(
          children: [
            Row(
              children: [
                Expanded(
                  child: Text(title,
                      style: const TextStyle(
                          fontSize: UiTokens.textTitle,
                          fontWeight: FontWeight.w500)),
                ),
                Text(label,
                    style: TextStyle(
                        fontSize: UiTokens.textLabel,
                        color: Theme.of(context).colorScheme.onSurfaceVariant)),
              ],
            ),
            Slider(
              value: value.clamp(min, max),
              min: min,
              max: max,
              divisions: divisions,
              label: label,
              onChanged: onChanged,
            ),
          ],
        ),
      );
}

/// Something the user should know about the page: a failure, a state that
/// limits what follows. Sits between groups, on their column.
class SettingsNotice extends StatelessWidget {
  const SettingsNotice({
    super.key,
    required this.text,
    this.detail,
    this.icon = Icons.info_outline_rounded,
    this.error = false,
    this.action,
  });

  final String text;

  /// The technical reason, smaller, below the text.
  final String? detail;
  final IconData icon;
  final bool error;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final tint = error ? scheme.error : scheme.primary;
    return Padding(
      padding: const EdgeInsets.only(bottom: 22),
      child: Container(
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(
          color: tint.withAlpha(20),
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          border: Border.all(color: tint.withAlpha(70)),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Icon(icon, size: 20, color: tint),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(text,
                      style: const TextStyle(
                          fontSize: UiTokens.textLabel, height: 1.35)),
                  if (detail != null && detail!.trim().isNotEmpty) ...[
                    const SizedBox(height: 4),
                    Text(
                      detail!,
                      style: TextStyle(
                        fontSize: UiTokens.textCaption,
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                  if (action != null) ...[const SizedBox(height: 10), action!],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Keeps a list or a form in the reading column of the app, centered on a
/// wide window, as the Home and the settings pages do.
class ContentColumn extends StatelessWidget {
  const ContentColumn({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: child,
        ),
      );
}
