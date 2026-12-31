/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/gen/app_localizations.dart';
import '../../../l10n/l10n_ext.dart';
import 'message_parts.dart';

/// What to say about the people that write: in a direct chat it is clear who.
String typingLabel(AppLocalizations l10n, List<String> names,
    {required bool group}) {
  if (!group) return l10n.chatTypingDirect;
  return switch (names) {
    [final one] => l10n.chatTyping(_firstName(one)),
    [final one, final two] =>
      l10n.chatTypingTwo(_firstName(one), _firstName(two)),
    _ => l10n.chatTypingMany,
  };
}

/// The line is short: a surname would push out what the person is doing.
String _firstName(String name) {
  final first = name.trim().split(RegExp(r'\s+')).first;
  return RegExp(r'\p{L}{2}', unicode: true).hasMatch(first)
      ? first
      : name.trim();
}

/// Moving dots and who is writing, in place of the line below a name.
class TypingLine extends StatelessWidget {
  const TypingLine({
    super.key,
    required this.names,
    required this.group,
    required this.style,
  });

  final List<String> names;
  final bool group;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.primary;
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        TypingDots(color: color, size: 5),
        const SizedBox(width: 3),
        Flexible(
          child: Text(
            typingLabel(context.l10n, names, group: group),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: (style ?? const TextStyle())
                .copyWith(color: color, letterSpacing: -0.1),
          ),
        ),
      ],
    );
  }
}
