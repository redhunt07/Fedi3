/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../../l10n/gen/app_localizations.dart';

/// Words for a change to a group, null when [action] is not known.
String? chatSystemNotice(AppLocalizations l10n, String? action) =>
    switch (action) {
      'create_group' => l10n.chatGroupCreated,
      'rename' => l10n.chatGroupRenamed,
      'add_member' => l10n.chatMemberAdded,
      'remove_member' => l10n.chatMemberRemoved,
      'leave' => l10n.chatMemberLeft,
      'delete_thread' => l10n.chatThreadDeleted,
      _ => null,
    };
