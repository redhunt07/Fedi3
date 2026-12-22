/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/invite_link.dart';
import '../theme/ui_tokens.dart';
import '../widgets/pairing_scanner.dart';

/// Reads an invitation from the camera (phones) or from a pasted link and
/// returns it to the caller.
class InviteInputScreen extends StatefulWidget {
  const InviteInputScreen({super.key});

  @override
  State<InviteInputScreen> createState() => _InviteInputScreenState();
}

class _InviteInputScreenState extends State<InviteInputScreen> {
  final _link = TextEditingController();
  bool _invalid = false;
  bool _done = false;

  bool get _canScan =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;

  @override
  void dispose() {
    _link.dispose();
    super.dispose();
  }

  void _submit(String raw) {
    if (_done) return;
    final invite = InviteLink.tryParse(raw);
    if (invite == null) {
      setState(() => _invalid = true);
      return;
    }
    // The scanner reports the same code many times: leave only once.
    _done = true;
    Navigator.of(context).pop(invite);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return Scaffold(
      appBar: AppBar(title: Text(l10n.inviteHaveOne)),
      body: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 480),
          child: Padding(
            padding: const EdgeInsets.all(UiTokens.padScreen),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (_canScan)
                  Expanded(
                    child: ClipRRect(
                      borderRadius:
                          BorderRadius.circular(UiTokens.radiusCardSm),
                      child: PairingScanner(enabled: !_done, onCode: _submit),
                    ),
                  ),
                const SizedBox(height: 16),
                TextField(
                  controller: _link,
                  autofocus: !_canScan,
                  keyboardType: TextInputType.url,
                  textInputAction: TextInputAction.go,
                  onSubmitted: _submit,
                  decoration: InputDecoration(
                    labelText: l10n.inviteLinkLabel,
                    hintText: 'https://relay.example/invite/alice',
                    errorText: _invalid ? l10n.inviteInvalid : null,
                  ),
                ),
                const SizedBox(height: 12),
                FilledButton(
                  onPressed: () => _submit(_link.text),
                  child: Text(l10n.inviteContinue),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
