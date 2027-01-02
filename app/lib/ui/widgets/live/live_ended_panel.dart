/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../theme/ui_tokens.dart';
import '../status_avatar.dart';

/// What a viewer sees when the live is over: it covers the whole screen, says
/// whose live ended and offers one evident way out.
class LiveEndedPanel extends StatelessWidget {
  const LiveEndedPanel({
    super.key,
    required this.title,
    required this.message,
    required this.onClose,
    this.avatarUrl = '',
    this.onOpenProfile,
  });

  final String title;
  final String message;
  final String avatarUrl;
  final VoidCallback onClose;
  final VoidCallback? onOpenProfile;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return Semantics(
      liveRegion: true,
      child: ColoredBox(
        color: const Color(0xFF0B0B0F),
        child: SafeArea(
          child: Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(28),
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 360),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Center(
                      child: Container(
                        padding: const EdgeInsets.all(3),
                        decoration: const BoxDecoration(
                          shape: BoxShape.circle,
                          gradient: LinearGradient(colors: [
                            Color(UiTokens.brandViolet),
                            Color(UiTokens.brandCyan),
                          ]),
                        ),
                        child: Container(
                          padding: const EdgeInsets.all(3),
                          decoration: const BoxDecoration(
                            shape: BoxShape.circle,
                            color: Color(0xFF0B0B0F),
                          ),
                          child: StatusAvatar(imageUrl: avatarUrl, size: 92),
                        ),
                      ),
                    ),
                    const SizedBox(height: 22),
                    Text(
                      title,
                      textAlign: TextAlign.center,
                      style: const TextStyle(
                        color: Colors.white,
                        fontSize: UiTokens.textDisplay,
                        fontWeight: FontWeight.w800,
                      ),
                    ),
                    const SizedBox(height: 8),
                    Text(
                      message,
                      textAlign: TextAlign.center,
                      style: const TextStyle(
                          color: Colors.white70, fontSize: UiTokens.textBody),
                    ),
                    const SizedBox(height: 28),
                    FilledButton(
                      autofocus: true,
                      style: FilledButton.styleFrom(
                        backgroundColor: Colors.white,
                        foregroundColor: Colors.black,
                        minimumSize: const Size.fromHeight(50),
                      ),
                      onPressed: onClose,
                      child: Text(l10n.liveEndedClose),
                    ),
                    if (onOpenProfile != null) ...[
                      const SizedBox(height: 8),
                      TextButton(
                        style: TextButton.styleFrom(
                          foregroundColor: Colors.white,
                          minimumSize: const Size.fromHeight(46),
                        ),
                        onPressed: onOpenProfile,
                        child: Text(l10n.reelsViewProfile),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
