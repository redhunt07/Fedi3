/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:share_plus/share_plus.dart';

import '../../core/core_http.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/invite_link.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';

/// Shows the invitation of the signed-in account as a QR code and a link.
class InviteScreen extends StatefulWidget {
  const InviteScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<InviteScreen> createState() => _InviteScreenState();
}

class _InviteScreenState extends State<InviteScreen> {
  late final InviteLink? _invite;

  /// True when the relay answers but has no invitation page: it runs a version
  /// older than the app, so the link would lead to an error.
  bool _relayOutdated = false;

  @override
  void initState() {
    super.initState();
    final config = widget.appState.config;
    _invite = config == null ? null : InviteLink.forConfig(config);
    unawaited(_checkPage());
  }

  Future<void> _checkPage() async {
    final invite = _invite;
    if (invite == null) return;
    try {
      final response = await CoreHttp.client
          .get(Uri.parse(invite.webUrl))
          .timeout(CoreHttp.totalTimeout);
      if (mounted && response.statusCode == 404) {
        setState(() => _relayOutdated = true);
      }
    } catch (_) {
      // Offline: the link can still be shared.
    }
  }

  Future<void> _copy(InviteLink invite) async {
    await Clipboard.setData(ClipboardData(text: invite.webUrl));
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(context.l10n.noteLinkCopied)));
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final invite = _invite;
    final phone = defaultTargetPlatform == TargetPlatform.android ||
        defaultTargetPlatform == TargetPlatform.iOS;
    return Scaffold(
      appBar: AppBar(title: Text(l10n.inviteTitle)),
      body: invite == null
          ? EmptyState(
              icon: Icons.link_off_rounded,
              title: l10n.inviteTitle,
              message: l10n.inviteUnavailable,
            )
          : Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 440),
                child: ListView(
                  padding: const EdgeInsets.all(UiTokens.padScreen),
                  children: [
                    Text(
                      l10n.inviteHint,
                      textAlign: TextAlign.center,
                      style: TextStyle(color: scheme.onSurfaceVariant),
                    ),
                    const SizedBox(height: 20),
                    Center(
                      child: Container(
                        padding: const EdgeInsets.all(14),
                        decoration: BoxDecoration(
                          color: Colors.white,
                          borderRadius:
                              BorderRadius.circular(UiTokens.radiusCardSm),
                        ),
                        child: QrImageView(
                          data: invite.webUrl,
                          size: 220,
                          backgroundColor: Colors.white,
                        ),
                      ),
                    ),
                    const SizedBox(height: 16),
                    Text(
                      invite.handle,
                      textAlign: TextAlign.center,
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                    const SizedBox(height: 4),
                    SelectableText(
                      invite.webUrl,
                      textAlign: TextAlign.center,
                      style: TextStyle(
                          color: scheme.onSurfaceVariant,
                          fontSize: UiTokens.textMeta),
                    ),
                    if (_relayOutdated) ...[
                      const SizedBox(height: 12),
                      Text(
                        l10n.inviteRelayOutdated,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: scheme.error),
                      ),
                    ],
                    const SizedBox(height: 24),
                    if (phone) ...[
                      FilledButton.icon(
                        onPressed: () => SharePlus.instance.share(ShareParams(
                            text: l10n.inviteShareText(invite.webUrl))),
                        icon: const Icon(Icons.share_outlined),
                        label: Text(l10n.inviteShare),
                      ),
                      const SizedBox(height: 10),
                      OutlinedButton.icon(
                        onPressed: () => _copy(invite),
                        icon: const Icon(Icons.copy_rounded),
                        label: Text(l10n.noteCopyLink),
                      ),
                    ] else
                      FilledButton.icon(
                        onPressed: () => _copy(invite),
                        icon: const Icon(Icons.copy_rounded),
                        label: Text(l10n.noteCopyLink),
                      ),
                  ],
                ),
              ),
            ),
    );
  }
}
