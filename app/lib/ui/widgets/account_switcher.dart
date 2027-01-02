/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/account_store.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import 'chat/chat_avatar.dart';

/// Opens [account], or prepares a new sign-in when it is null, and tells the
/// person when that is not possible right now.
Future<void> changeAccount(
  BuildContext context,
  AppState app, {
  AccountSummary? account,
}) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  final l10n = context.l10n;
  if (app.coreHeld) {
    messenger?.showSnackBar(SnackBar(content: Text(l10n.accountsBusyCall)));
    return;
  }
  try {
    await (account == null
        ? app.beginAddAccount()
        : app.switchAccount(account.id));
  } catch (error) {
    messenger?.showSnackBar(
        SnackBar(content: Text(l10n.accountsSwitchFailed(error.toString()))));
  }
}

/// The other accounts of this device, one row each: a tap opens it.
class AccountRows extends StatelessWidget {
  const AccountRows({super.key, required this.appState});

  final AppState appState;

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final busy = appState.switchingAccount;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final account in appState.otherAccounts)
          ListTile(
            minTileHeight: 60,
            contentPadding: const EdgeInsets.symmetric(horizontal: 16),
            horizontalTitleGap: 14,
            enabled: !busy,
            leading: ChatAvatar(
                name: account.title, imageUrl: account.iconUrl, size: 40),
            title: Text(account.title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                    fontSize: UiTokens.textTitle, fontWeight: FontWeight.w500)),
            subtitle: Text(account.handle,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontSize: UiTokens.textMeta, color: muted)),
            trailing: Tooltip(
              message: context.l10n.accountsSwitchTo(account.handle),
              child: Icon(Icons.swap_horiz_rounded, color: muted),
            ),
            onTap: () => changeAccount(context, appState, account: account),
          ),
      ],
    );
  }
}
