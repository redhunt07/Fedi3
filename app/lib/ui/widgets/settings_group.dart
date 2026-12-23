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
              fontSize: 16, fontWeight: FontWeight.w500, color: color)),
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
                          style: TextStyle(fontSize: 14, color: muted),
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
          style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w500)),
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
  Widget build(BuildContext context) => SettingsRow(
        title: title,
        subtitle: subtitle,
        icon: icon,
        value: options[value],
        onTap: onChanged == null ? null : () => _pick(context),
      );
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
