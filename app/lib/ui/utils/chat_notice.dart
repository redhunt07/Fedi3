/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../../l10n/gen/app_localizations.dart';
import '../../model/chat_models.dart';

/// Words for a change to a group, null when [action] is not known.
String? chatSystemNotice(AppLocalizations l10n, String? action) =>
    switch (action) {
      'create_group' => l10n.chatGroupCreated,
      'rename' => l10n.chatGroupRenamed,
      'add_member' => l10n.chatMemberAdded,
      'remove_member' => l10n.chatMemberRemoved,
      'leave' => l10n.chatMemberLeft,
      'delete_thread' => l10n.chatThreadDeleted,
      'about' => l10n.chatGroupAboutChanged,
      'photo' => l10n.chatGroupPhotoChanged,
      'rules' => l10n.chatGroupRulesChanged,
      'promote' => l10n.chatGroupPromoted,
      'demote' => l10n.chatGroupDemoted,
      'transfer' => l10n.chatGroupTransferred,
      _ => null,
    };

/// The same change with who made it and who it is about, for the chat itself.
String? chatNotice(
  AppLocalizations l10n,
  ChatPayload payload, {
  required String sender,
  required String self,
  required String Function(String actor) nameOf,
}) {
  final who = nameOf(sender);
  final own = '${sender == self}';
  final targets = payload.targets ?? const <String>[];
  final names = targets
      .map((actor) => actor == self ? l10n.chatYou : nameOf(actor))
      .join(', ');
  final title = payload.title?.trim() ?? '';
  final named = names.isNotEmpty;
  return switch (payload.action) {
    'create_group' => l10n.chatNoticeCreated(own, who),
    'rename' when title.isNotEmpty => l10n.chatNoticeRenamed(own, who, title),
    'add_member' when named => l10n.chatNoticeAdded(own, who, names),
    'remove_member' when named => l10n.chatNoticeRemoved(own, who, names),
    'leave' => l10n.chatNoticeLeft(own, who),
    'about' => l10n.chatNoticeAbout(own, who),
    'photo' => l10n.chatNoticePhoto(own, who),
    'rules' => l10n.chatNoticeRules(own, who),
    'promote' when named => l10n.chatNoticePromoted(own, who, names),
    'demote' when named => l10n.chatNoticeDemoted(own, who, names),
    'transfer' when named => l10n.chatNoticeTransferred(own, who, names),
    final action => chatSystemNotice(l10n, action),
  };
}
