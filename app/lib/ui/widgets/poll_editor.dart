/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/poll.dart';
import '../theme/ui_tokens.dart';

/// The poll of the post being written. Tells its listeners every change.
class PollEditorController extends ChangeNotifier {
  PollEditorController([PollDraft? draft])
      : multiple = draft?.multiple ?? false,
        duration = draft?.duration ?? const Duration(days: 1) {
    for (final option in draft?.options ?? const ['', '']) {
      _add(option);
    }
    while (options.length < pollMinOptions) {
      _add('');
    }
  }

  final options = <TextEditingController>[];
  bool multiple;
  Duration duration;

  void _add(String text) => options
      .add(TextEditingController(text: text)..addListener(notifyListeners));

  bool get canAdd => options.length < pollMaxOptions;
  bool get canRemove => options.length > pollMinOptions;

  void add() {
    if (!canAdd) return;
    _add('');
    notifyListeners();
  }

  void removeAt(int index) {
    if (!canRemove) return;
    options.removeAt(index).dispose();
    notifyListeners();
  }

  void setMultiple(bool value) {
    multiple = value;
    notifyListeners();
  }

  void setDuration(Duration value) {
    duration = value;
    notifyListeners();
  }

  PollDraft get draft => PollDraft(
        options: [for (final option in options) option.text],
        multiple: multiple,
        duration: duration,
      );

  @override
  void dispose() {
    for (final option in options) {
      option.dispose();
    }
    super.dispose();
  }
}

String pollDurationLabel(BuildContext context, Duration duration) {
  final l10n = context.l10n;
  if (duration.inDays >= 1) return l10n.pollDurationDays(duration.inDays);
  if (duration.inHours >= 1) return l10n.pollDurationHours(duration.inHours);
  return l10n.pollDurationMinutes(duration.inMinutes);
}

/// Panel of the composer to write the options of a poll, how long it lasts
/// and whether more than one answer can be given.
class PollEditor extends StatelessWidget {
  const PollEditor({
    super.key,
    required this.controller,
    required this.enabled,
    required this.onRemove,
  });

  final PollEditorController controller;
  final bool enabled;
  final VoidCallback onRemove;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return ListenableBuilder(
      listenable: controller,
      builder: (context, _) => Container(
        padding: const EdgeInsets.fromLTRB(14, 6, 6, 12),
        decoration: BoxDecoration(
          color: scheme.surfaceContainerHighest.withAlpha(120),
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          border: Border.all(color: scheme.outlineVariant),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(Icons.poll_outlined, size: 20, color: scheme.primary),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(l10n.pollTitle,
                      style: const TextStyle(fontWeight: FontWeight.w700)),
                ),
                IconButton(
                  tooltip: l10n.pollRemove,
                  visualDensity: VisualDensity.compact,
                  color: scheme.onSurfaceVariant,
                  onPressed: enabled ? onRemove : null,
                  icon: const Icon(Icons.close_rounded, size: 20),
                ),
              ],
            ),
            for (final (i, option) in controller.options.indexed)
              Padding(
                key: ObjectKey(option),
                padding: const EdgeInsets.only(top: 8, right: 8),
                child: TextField(
                  controller: option,
                  enabled: enabled,
                  textInputAction: TextInputAction.next,
                  inputFormatters: [
                    LengthLimitingTextInputFormatter(pollMaxOptionChars),
                    FilteringTextInputFormatter.singleLineFormatter,
                  ],
                  decoration: InputDecoration(
                    isDense: true,
                    labelText: l10n.pollOptionLabel(i + 1),
                    suffixIcon: controller.canRemove
                        ? IconButton(
                            tooltip: l10n.pollOptionRemove,
                            onPressed:
                                enabled ? () => controller.removeAt(i) : null,
                            icon: const Icon(
                                Icons.remove_circle_outline_rounded,
                                size: 20),
                          )
                        : null,
                  ),
                ),
              ),
            const SizedBox(height: 8),
            Padding(
              padding: const EdgeInsets.only(right: 8),
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  if (controller.canAdd)
                    ActionChip(
                      avatar: const Icon(Icons.add_rounded, size: 18),
                      label: Text(l10n.pollAddOption),
                      onPressed: enabled ? controller.add : null,
                    ),
                  PopupMenuButton<Duration>(
                    enabled: enabled,
                    tooltip: l10n.pollDurationTitle,
                    initialValue: controller.duration,
                    onSelected: controller.setDuration,
                    itemBuilder: (context) => [
                      for (final duration in PollDraft.durations)
                        PopupMenuItem(
                          value: duration,
                          child: Text(pollDurationLabel(context, duration)),
                        ),
                    ],
                    // The chip is the look, the menu button takes the tap.
                    child: IgnorePointer(
                      child: Chip(
                        avatar: const Icon(Icons.timer_outlined, size: 18),
                        label: Text(l10n.pollLasts(
                            pollDurationLabel(context, controller.duration))),
                      ),
                    ),
                  ),
                  FilterChip(
                    label: Text(l10n.pollMultiple),
                    selected: controller.multiple,
                    onSelected: enabled ? controller.setMultiple : null,
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
