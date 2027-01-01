/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

import '../model/chat_link.dart';
import '../model/invite_link.dart';

/// The invitation that opened the app, until a screen uses it.
class InviteInbox extends ValueNotifier<InviteLink?> {
  InviteInbox._() : super(null);

  static final InviteInbox instance = InviteInbox._();

  /// The invitation to a group that opened the app. It waits for an account.
  final ValueNotifier<ChatLink?> group = ValueNotifier(null);

  /// Returns whether [raw] is an invitation.
  bool offer(String raw) {
    final link = ChatLink.tryParse(raw);
    if (link != null) {
      group.value = link;
      return true;
    }
    final invite = InviteLink.tryParse(raw);
    if (invite == null) return false;
    value = invite;
    return true;
  }

  InviteLink? take() {
    final invite = value;
    value = null;
    return invite;
  }
}
