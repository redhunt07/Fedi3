/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/ui_prefs.dart';
import '../../state/app_state.dart';
import '../widgets/settings_group.dart';

class TranslationSettingsScreen extends StatefulWidget {
  const TranslationSettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<TranslationSettingsScreen> createState() =>
      _TranslationSettingsScreenState();
}

class _TranslationSettingsScreenState extends State<TranslationSettingsScreen> {
  late final TextEditingController _authKeyCtrl = TextEditingController();
  late final TextEditingController _deeplxCtrl = TextEditingController();
  final FocusNode _authFocus = FocusNode();
  final FocusNode _deeplxFocus = FocusNode();

  @override
  void dispose() {
    _authKeyCtrl.dispose();
    _deeplxCtrl.dispose();
    _authFocus.dispose();
    _deeplxFocus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.appState,
      builder: (context, _) {
        final prefs = widget.appState.prefs;
        if (!_authFocus.hasFocus &&
            _authKeyCtrl.text != prefs.translationAuthKey) {
          _authKeyCtrl.text = prefs.translationAuthKey;
        }
        if (!_deeplxFocus.hasFocus &&
            _deeplxCtrl.text != prefs.translationDeepLxUrl) {
          _deeplxCtrl.text = prefs.translationDeepLxUrl;
        }
        final target = _targetLabel(context, prefs.localeTag);
        final provider = prefs.translationProvider;

        return Scaffold(
          appBar: AppBar(title: Text(context.l10n.translationTitle)),
          body: SettingsPage(
            children: [
              SettingsGroup(
                // What the chosen service needs, then the language it writes.
                hint:
                    '${provider == TranslationProvider.deepl ? context.l10n.translationDeepLHint : context.l10n.translationDeepLXHint}\n'
                    '${context.l10n.translationTargetLabel(target)}',
                children: [
                  SettingsChoice<TranslationProvider>(
                    title: context.l10n.translationProviderLabel,
                    value: provider,
                    options: {
                      TranslationProvider.deepl:
                          context.l10n.translationProviderDeepL,
                      TranslationProvider.deeplx:
                          context.l10n.translationProviderDeepLX,
                    },
                    onChanged: (value) => widget.appState.updatePrefs(
                        (current) =>
                            current.copyWith(translationProvider: value)),
                  ),
                  if (provider == TranslationProvider.deepl) ...[
                    SettingsBody(
                      title: context.l10n.translationAuthKeyLabel,
                      child: TextField(
                        controller: _authKeyCtrl,
                        focusNode: _authFocus,
                        obscureText: true,
                        onChanged: (v) => widget.appState.updatePrefs(
                            (current) =>
                                current.copyWith(translationAuthKey: v.trim())),
                        decoration: InputDecoration(
                            hintText: context.l10n.translationAuthKeyHint),
                      ),
                    ),
                    SettingsSwitch(
                      title: context.l10n.translationUseProLabel,
                      subtitle: context.l10n.translationUseProHint,
                      value: prefs.translationUsePro,
                      onChanged: (v) => widget.appState.updatePrefs(
                          (current) => current.copyWith(translationUsePro: v)),
                    ),
                  ],
                  if (provider == TranslationProvider.deeplx)
                    SettingsBody(
                      title: context.l10n.translationDeepLXUrlLabel,
                      child: TextField(
                        controller: _deeplxCtrl,
                        focusNode: _deeplxFocus,
                        onChanged: (v) => widget.appState.updatePrefs(
                            (current) => current.copyWith(
                                translationDeepLxUrl: v.trim())),
                        decoration: InputDecoration(
                            hintText: context.l10n.translationDeepLXUrlHint),
                      ),
                    ),
                  SettingsSlider(
                    title: context.l10n.translationTimeoutLabel,
                    label: context.l10n.translationTimeoutValue(
                        (prefs.translationTimeoutMs / 1000).round()),
                    value: prefs.translationTimeoutMs.toDouble(),
                    min: 2000,
                    max: 60000,
                    divisions: 29,
                    onChanged: (v) => widget.appState.updatePrefs((current) =>
                        current.copyWith(translationTimeoutMs: v.round())),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }

  String _targetLabel(BuildContext context, String tag) {
    final t = tag.trim();
    if (t.isNotEmpty) return t.toUpperCase();
    return Localizations.localeOf(context).languageCode.toUpperCase();
  }
}
