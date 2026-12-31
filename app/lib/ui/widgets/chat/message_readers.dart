/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/actor_repository.dart';
import '../../../state/app_state.dart';
import '../person_tile.dart';
import 'chat_avatar.dart';
import 'message_parts.dart';

/// "Today, 14:32": when a message was read.
String readTime(BuildContext context, int atMs) {
  final at = DateTime.fromMillisecondsSinceEpoch(atMs);
  final time = MaterialLocalizations.of(context).formatTimeOfDay(
    TimeOfDay.fromDateTime(at),
    alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context),
  );
  return '${DaySeparator.label(context, at)}, $time';
}

/// A member of the chat, for the list of who read a message.
class MessageReader {
  const MessageReader({
    required this.actor,
    required this.name,
    this.profile,
    this.readAtMs,
    this.note,
  });

  final String actor;
  final String name;
  final ActorProfile? profile;

  /// Null as long as the message was not read.
  final int? readAtMs;

  /// How far the message got, for who has not read it.
  final String? note;
}

/// Pictures of the first readers, one over the other.
class ReaderAvatars extends StatelessWidget {
  const ReaderAvatars(this.readers, {super.key});

  final List<MessageReader> readers;

  static const _size = 26.0;
  static const _step = 18.0;

  @override
  Widget build(BuildContext context) {
    final shown = readers.take(3).toList(growable: false);
    if (shown.isEmpty) return const SizedBox.shrink();
    return SizedBox(
      width: _size + _step * (shown.length - 1),
      height: _size,
      child: Stack(
        children: [
          for (final (i, reader) in shown.indexed)
            Positioned(
              left: i * _step,
              child: ChatAvatar(
                name: reader.name,
                imageUrl: reader.profile?.iconUrl ?? '',
                size: _size,
              ),
            ),
        ],
      ),
    );
  }
}

/// Who read a message of a group, and who has not yet.
class MessageReadersSheet extends StatelessWidget {
  const MessageReadersSheet({
    super.key,
    required this.appState,
    required this.readers,
    required this.others,
  });

  final AppState appState;
  final List<MessageReader> readers;
  final List<MessageReader> others;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    Widget heading(String text) => Padding(
          padding: const EdgeInsets.fromLTRB(16, 6, 16, 4),
          child: Text(
            text,
            style: Theme.of(context).textTheme.titleSmall?.copyWith(
                color: scheme.onSurfaceVariant, fontWeight: FontWeight.w700),
          ),
        );
    Widget person(MessageReader reader) => PersonTile(
          appState: appState,
          actorUrl: reader.actor,
          profile: reader.profile,
          title: reader.name,
          subtitle: reader.readAtMs == null
              ? reader.note
              : readTime(context, reader.readAtMs!),
          trailing: reader.readAtMs == null
              ? null
              : Icon(Icons.done_all_rounded, size: 18, color: scheme.primary),
        );
    return ConstrainedBox(
      constraints:
          BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.7),
      child: ListView(
        shrinkWrap: true,
        padding: const EdgeInsets.only(bottom: 12),
        children: [
          if (readers.isNotEmpty) heading(l10n.chatSeenBy(readers.length)),
          for (final reader in readers) person(reader),
          if (others.isNotEmpty) heading(l10n.chatSeenNotYet),
          for (final other in others) person(other),
        ],
      ),
    );
  }
}
