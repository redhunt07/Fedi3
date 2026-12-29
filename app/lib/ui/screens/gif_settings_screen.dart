/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../widgets/settings_group.dart';

class GifSettingsScreen extends StatefulWidget {
  const GifSettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<GifSettingsScreen> createState() => _GifSettingsScreenState();
}

class _GifSettingsScreenState extends State<GifSettingsScreen> {
  static const String _defaultGiphyKey = 'JqCEl4nBczyPxQPX7ooxoQIzsKhnsi2e';
  late final TextEditingController _keyCtrl = TextEditingController();
  final FocusNode _keyFocus = FocusNode();

  @override
  void dispose() {
    _keyCtrl.dispose();
    _keyFocus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.appState,
      builder: (context, _) {
        final prefs = widget.appState.prefs;
        if (!_keyFocus.hasFocus && _keyCtrl.text != prefs.gifApiKey) {
          _keyCtrl.text = prefs.gifApiKey;
        }
        return Scaffold(
          appBar: AppBar(title: Text(context.l10n.gifSettingsTitle)),
          body: SettingsPage(
            children: [
              SettingsGroup(
                hint: context.l10n.gifProviderHint,
                children: [
                  SettingsBody(
                    title: context.l10n.gifApiKeyLabel,
                    child: TextField(
                      controller: _keyCtrl,
                      focusNode: _keyFocus,
                      obscureText: true,
                      onChanged: (v) => widget.appState.updatePrefs(
                          (current) => current.copyWith(gifApiKey: v.trim())),
                      decoration: InputDecoration(
                        hintText: context.l10n.gifApiKeyHint,
                      ),
                    ),
                  ),
                  if (prefs.gifApiKey.trim().isEmpty)
                    SettingsRow(
                      icon: Icons.key_outlined,
                      title: context.l10n.gifSettingsUseDefault,
                      subtitle: context.l10n.gifSettingsDefaultHint,
                      onTap: () => widget.appState.updatePrefs((current) =>
                          current.copyWith(gifApiKey: _defaultGiphyKey)),
                    ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}
