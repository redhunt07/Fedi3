/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../theme/ui_tokens.dart';

class NetworkErrorCard extends StatelessWidget {
  const NetworkErrorCard({
    super.key,
    this.message,
    this.title,
    this.hint,
    this.onRetry,
    this.compact = false,
  });

  final String? message;
  final String? title;
  final String? hint;
  final VoidCallback? onRetry;
  final bool compact;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: EdgeInsets.all(compact ? 12 : 16),
      decoration: BoxDecoration(
        color: scheme.error.withAlpha(18),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        border: Border.all(color: scheme.error.withAlpha(70)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(Icons.cloud_off_outlined, color: scheme.error),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title ?? l10n.networkErrorTitle,
                    style: const TextStyle(fontWeight: FontWeight.w700)),
                const SizedBox(height: 4),
                Text(hint ?? l10n.networkErrorHint),
                if (message != null && message!.trim().isNotEmpty) ...[
                  const SizedBox(height: 8),
                  Text(
                    message!,
                    style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textMeta,
                    ),
                  ),
                ],
                if (onRetry != null) ...[
                  const SizedBox(height: 12),
                  FilledButton.tonal(
                    onPressed: onRetry,
                    child: Text(l10n.networkErrorRetry),
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }
}
