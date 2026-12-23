/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/widgets.dart';

import '../../l10n/l10n_ext.dart';

/// Words for a change to a group, null when [action] is not known.
String? chatSystemNotice(BuildContext context, String? action) =>
    switch (action) {
      'create_group' => context.l10n.chatGroupCreated,
      'rename' => context.l10n.chatGroupRenamed,
      'add_member' => context.l10n.chatMemberAdded,
      'remove_member' => context.l10n.chatMemberRemoved,
      'leave' => context.l10n.chatMemberLeft,
      'delete_thread' => context.l10n.chatThreadDeleted,
      _ => null,
    };
