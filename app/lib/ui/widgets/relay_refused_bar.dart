/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../screens/edit_config_screen.dart';
import '../theme/ui_tokens.dart';

/// Shown on every section while the relay refuses the token of this device.
class RelayRefusedBar extends StatelessWidget {
  const RelayRefusedBar({super.key, required this.appState});

  final AppState appState;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: appState,
        builder: (context, _) {
          if (!appState.relayRefused) return const SizedBox.shrink();
          final scheme = Theme.of(context).colorScheme;
          return Material(
            color: scheme.errorContainer,
            child: InkWell(
              onTap: () => _explain(context),
              child: Padding(
                padding:
                    const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
                child: Row(
                  children: [
                    Icon(Icons.cloud_off_outlined,
                        size: 20, color: scheme.onErrorContainer),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            context.l10n.relayRefusedTitle,
                            style: TextStyle(
                                fontWeight: FontWeight.w600,
                                color: scheme.onErrorContainer),
                          ),
                          Text(
                            context.l10n.relayRefusedFix,
                            style: TextStyle(
                                fontSize: UiTokens.textMeta,
                                color: scheme.onErrorContainer),
                          ),
                        ],
                      ),
                    ),
                    Icon(Icons.chevron_right_rounded,
                        color: scheme.onErrorContainer),
                  ],
                ),
              ),
            ),
          );
        },
      );

  Future<void> _explain(BuildContext context) async {
    final open = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.relayRefusedTitle),
        scrollable: true,
        content: Text(context.l10n.relayRefusedHint),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.close),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.relayRefusedOpen),
          ),
        ],
      ),
    );
    if (open != true || !context.mounted) return;
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => EditConfigScreen(appState: appState),
    ));
  }
}
