/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_link.dart';
import '../../state/app_state.dart';

/// What can be done with a chat from its list, from the chat and from its page.

String selfActorOf(AppState app) {
  final cfg = app.config;
  if (cfg == null) return '';
  return '${cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '')}'
      '/users/${cfg.username}';
}

Future<bool> confirmChatAction(
  BuildContext context, {
  required String title,
  required String hint,
  required String action,
}) async =>
    await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: Text(hint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(context.l10n.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(action)),
        ],
      ),
    ) ??
    false;

Future<void> toggleChatMuted(AppState app, String threadId) =>
    app.updatePrefs((current) {
      final muted = List.of(current.mutedChats);
      if (!muted.remove(threadId)) muted.add(threadId);
      return current.copyWith(mutedChats: muted);
    });

/// Asks, then leaves a group or deletes a chat; with [everybody] the group goes
/// for all its members. Returns whether the chat is gone.
Future<bool> removeChat(
  BuildContext context,
  AppState app, {
  required String threadId,
  required bool group,
  bool everybody = false,
  bool owner = false,
  bool member = true,
}) async {
  final cfg = app.config;
  if (cfg == null) return false;
  final l = context.l10n;
  final leave = group && !everybody;
  // Who is out already only deletes the history.
  final (title, hint) = everybody
      ? (l.chatDeleteGroup, l.chatDeleteGroupHint)
      : leave && member
          ? (
              l.chatLeaveGroup,
              owner ? l.groupLeaveOwnerHint : l.chatLeaveGroupHint,
            )
          : (l.chatDeleteThread, l.chatDeleteThreadHint);
  if (!await confirmChatAction(context,
      title: title, hint: hint, action: title)) {
    return false;
  }
  try {
    final api = CoreApi(config: cfg);
    if (leave) {
      await api.leaveChatThread(threadId: threadId);
    } else {
      await api.deleteChatThread(threadId: threadId);
    }
    return true;
  } catch (e) {
    if (context.mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l.err('$e'))));
    }
    return false;
  }
}

/// Asks, then takes the messages of a chat off the devices of this account.
Future<bool> clearChat(
    BuildContext context, AppState app, String threadId) async {
  final cfg = app.config;
  if (cfg == null) return false;
  final l = context.l10n;
  if (!await confirmChatAction(context,
      title: l.chatClear, hint: l.chatClearHint, action: l.chatClear)) {
    return false;
  }
  try {
    await CoreApi(config: cfg).clearChatThread(threadId: threadId);
    return true;
  } catch (e) {
    if (context.mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l.err('$e'))));
    }
    return false;
  }
}

/// Uses an invitation link. Returns whether this account is in the group already.
Future<bool> joinGroup(
    BuildContext context, AppState app, ChatLink link) async {
  final cfg = app.config;
  final l = context.l10n;
  final messenger = ScaffoldMessenger.of(context);
  void say(String text) =>
      messenger.showSnackBar(SnackBar(content: Text(text)));
  if (cfg == null) return false;
  if (!link.complete) {
    say(l.chatJoinOldLink);
    return false;
  }
  try {
    final answer = await CoreApi(config: cfg)
        .joinChatThread(threadId: link.threadId, key: link.key, by: link.by);
    if (answer['joined'] == true) return true;
    say(l.chatJoinSent);
  } catch (e) {
    say(l.err('$e'));
  }
  return false;
}
