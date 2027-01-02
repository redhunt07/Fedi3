/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart'
    show defaultTargetPlatform, TargetPlatform;
import 'package:material_ui/material_ui.dart';

import '../../utils/plain_letters.dart';
import '../../l10n/gen/app_localizations.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../services/background_service.dart';
import '../utils/open_url.dart';
import '../../state/app_state.dart';
import '../../state/peer_presence_store.dart';
import '../utils/reselect.dart';
import '../widgets/account_switcher.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/feed_video.dart';
import '../widgets/presence_selector.dart';
import '../widgets/settings_group.dart';
import 'audio_settings_screen.dart';
import 'backup_screen.dart';
import 'client_updates_screen.dart';
import 'dev_core_screen.dart';
import 'edit_config_screen.dart';
import 'follow_import_screen.dart';
import 'follow_requests_screen.dart';
import 'invite_screen.dart';
import 'starter_packs_screen.dart';
import 'moderation_settings_screen.dart';
import 'networking_settings_screen.dart';
import 'pairing_screen.dart';
import 'privacy_settings_screen.dart';
import 'relays_screen.dart';
import 'profile_edit_screen.dart';
import 'saved_screen.dart';
import 'scheduled_posts_screen.dart';
import 'security_settings_screen.dart';
import 'translation_settings_screen.dart';
import 'ui_settings_screen.dart';
import '../theme/ui_tokens.dart';

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

/// A row of the settings, which the search can find too.
class _Entry {
  const _Entry(
    this.icon,
    this.title, {
    this.subtitle = '',
    this.page,
    this.onTap,
    this.contains = const [],
    this.danger = false,
  }) : assert(page != null || onTap != null);

  final IconData icon;
  final String title;
  final String subtitle;
  final Widget Function()? page;
  final VoidCallback? onTap;

  /// Titles of the settings on its page.
  final List<String> contains;
  final bool danger;
}

class _SettingsScreenState extends State<SettingsScreen> with ReselectAware {
  final _search = TextEditingController();
  final _scroll = ScrollController();

  @override
  void onReselect() => scrollToStart(_scroll);

  @override
  void dispose() {
    _search.dispose();
    _scroll.dispose();
    super.dispose();
  }

  Future<void> _setPresence(PresenceStatus status) async {
    await widget.appState.updatePrefs(
      (current) => current.copyWith(presenceStatus: presenceStatusName(status)),
    );
    await PeerPresenceStore.instance.setSelfStatus(status);
  }

  List<(String, List<_Entry>)> _groups(BuildContext context, CoreConfig cfg) {
    final l10n = context.l10n;
    final app = widget.appState;
    return [
      (
        l10n.settingsAccount,
        [
          _Entry(Icons.person_outline_rounded, l10n.profileEditTitle,
              page: () => ProfileEditScreen(appState: app)),
          _Entry(Icons.person_add_alt_1_outlined, l10n.settingsFollowRequests,
              page: () => FollowRequestsScreen(appState: app)),
          _Entry(Icons.bookmark_border_rounded, l10n.savedTitle,
              page: () => SavedScreen(appState: app)),
          _Entry(Icons.event_note_outlined, l10n.scheduledTitle,
              page: () => ScheduledPostsScreen(appState: app)),
          _Entry(Icons.qr_code_2_rounded, l10n.inviteTitle,
              page: () => InviteScreen(appState: app)),
          _Entry(Icons.group_add_outlined, l10n.starterTitle,
              page: () => StarterPacksScreen(appState: app)),
          _Entry(Icons.playlist_add_rounded, l10n.followImportTitle,
              subtitle: l10n.followImportTileHint,
              page: () => FollowImportScreen(appState: app)),
        ]
      ),
      (
        l10n.settingsPrivacySection,
        [
          _Entry(Icons.lock_outline_rounded, l10n.privacyTitle,
              subtitle: l10n.privacyHint,
              page: () => PrivacySettingsScreen(appState: app),
              contains: [
                l10n.privacyLockedAccount,
                l10n.telemetryEnabled,
                l10n.telemetryMonitoringEnabled,
              ]),
          _Entry(Icons.shield_outlined, l10n.securityTitle,
              subtitle: l10n.securityHint,
              page: () => SecuritySettingsScreen(appState: app),
              contains: [
                l10n.appLockTitle,
                if (BackgroundService.supported) l10n.backgroundServiceTitle,
                l10n.resetAppBackup,
                l10n.securityInternalToken,
              ]),
          _Entry(Icons.block_rounded, l10n.moderationTitle,
              subtitle: l10n.moderationHintTitle,
              page: () => ModerationSettingsScreen(appState: app)),
          _Entry(Icons.gavel_rounded, l10n.contentRulesTitle,
              subtitle: l10n.contentRulesHint,
              onTap: () => unawaited(openUrlExternal(
                  'https://github.com/redhunt07/Fedi3/blob/main/docs/'
                  '${l10n.localeName == 'it' ? 'it/' : ''}content_rules.md'))),
        ]
      ),
      (
        l10n.settingsLookSection,
        [
          _Entry(Icons.palette_outlined, l10n.uiSettingsTitle,
              page: () => UiSettingsScreen(appState: app),
              contains: [
                l10n.uiTheme,
                l10n.uiAccent,
                l10n.uiLanguage,
                l10n.uiFontSize,
                l10n.uiDensity,
                l10n.mediaQualityTitle,
                if (FeedVideoStage.supported) l10n.uiAutoplayTitle,
                l10n.gifSettingsTitle,
                l10n.uiEmojiPaletteTitle,
                l10n.uiEmojiPickerTitle,
              ]),
          _Entry(Icons.translate_rounded, l10n.translationTitle,
              page: () => TranslationSettingsScreen(appState: app)),
          // Audio routing is a desktop concern: Android picks the route
          // through the system audio policy during a call.
          if (defaultTargetPlatform == TargetPlatform.linux ||
              defaultTargetPlatform == TargetPlatform.windows ||
              defaultTargetPlatform == TargetPlatform.macOS)
            _Entry(Icons.headphones_rounded, l10n.audioSettingsTitle,
                page: () => AudioSettingsScreen(appState: app)),
          _Entry(Icons.system_update_alt_rounded, l10n.clientUpdatesTitle,
              page: () => const ClientUpdatesScreen()),
        ]
      ),
      (
        l10n.settingsDevicesSection,
        [
          // The device that is already signed in shows the QR code, the new
          // one scans it.
          _Entry(Icons.devices_rounded, l10n.settingsLinkDevice,
              subtitle: l10n.settingsLinkDeviceHint,
              page: () => PairingScreen(appState: app)),
          _Entry(Icons.archive_outlined, l10n.backupTitle,
              subtitle: l10n.backupHint,
              page: () => BackupScreen(appState: app)),
        ]
      ),
      (
        '',
        [
          _Entry(Icons.tune_rounded, l10n.settingsAdvanced,
              subtitle: l10n.settingsAdvancedPageHint,
              page: () => _AdvancedScreen(
                  title: l10n.settingsAdvanced,
                  entries: _advanced(l10n, cfg),
                  open: _open)),
          _Entry(Icons.logout_rounded, l10n.settingsLogout,
              subtitle: l10n.settingsLogoutHint,
              danger: true,
              onTap: () => _removeAccount(this.context, cfg)),
        ]
      ),
    ];
  }

  /// What most people never need.
  List<_Entry> _advanced(AppLocalizations l10n, CoreConfig cfg) {
    final app = widget.appState;
    return [
      _Entry(Icons.dns_outlined, l10n.settingsServerConfig,
          subtitle: '${cfg.username}@${cfg.domain}',
          page: () => EditConfigScreen(appState: app)),
      _Entry(Icons.lan_outlined, l10n.networkingTitle,
          subtitle: l10n.networkingHintTitle,
          page: () => NetworkingSettingsScreen(appState: app),
          contains: [
            l10n.networkingPublicDiscovery,
            l10n.networkingPeerExchange,
            l10n.networkingDeviceSync,
          ]),
      _Entry(Icons.hub_outlined, l10n.navRelays,
          subtitle: l10n.settingsRelaysHint,
          page: () => RelaysScreen(appState: app),
          contains: [
            l10n.resilTitle,
            l10n.backupRelayTitle,
            l10n.migrateTitle,
          ]),
      _Entry(Icons.terminal_rounded, l10n.settingsAdvancedDev,
          subtitle: l10n.settingsAdvancedDevHint,
          page: () => DevCoreScreen(appState: app)),
    ];
  }

  void _open(BuildContext context, _Entry entry) {
    final page = entry.page;
    if (page == null) return entry.onTap!();
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page()));
  }

  /// Rows whose title, explanation or page speaks of [query].
  List<Widget> _found(
      BuildContext context, String query, Iterable<_Entry> entries) {
    bool matches(String text) => plainLetters(text).contains(query);
    return [
      for (final entry in entries) ...[
        if (matches(entry.title) || matches(entry.subtitle))
          _row(context, entry),
        for (final inside in entry.contains)
          if (matches(inside))
            SettingsRow(
              icon: entry.icon,
              title: inside,
              subtitle: entry.title,
              onTap: () => _open(context, entry),
            ),
      ],
    ];
  }

  Widget _row(BuildContext context, _Entry entry) => SettingsRow(
        icon: entry.icon,
        title: entry.title,
        subtitle: entry.subtitle,
        danger: entry.danger,
        onTap: () => _open(context, entry),
      );

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge([widget.appState, _search]),
      builder: (context, _) {
        final l10n = context.l10n;
        final cfg = widget.appState.config!;
        final groups = _groups(context, cfg);
        final query = plainLetters(_search.text.trim());
        final found = query.isEmpty
            ? const <Widget>[]
            : _found(context, query, [
                for (final (_, rows) in groups) ...rows,
                _Entry(Icons.person_add_alt_1_outlined, l10n.accountsAdd,
                    subtitle: l10n.accountsAddHint,
                    onTap: () => changeAccount(context, widget.appState)),
                ..._advanced(l10n, cfg)
              ]);
        return Scaffold(
          appBar: AppBar(title: Text(l10n.settingsTitle)),
          body: SettingsPage(
            controller: _scroll,
            children: [
              TextField(
                controller: _search,
                textInputAction: TextInputAction.search,
                decoration: InputDecoration(
                  hintText: l10n.settingsSearchHint,
                  prefixIcon: const Icon(Icons.search_rounded),
                  suffixIcon: query.isEmpty
                      ? null
                      : IconButton(
                          tooltip: l10n.cancel,
                          onPressed: _search.clear,
                          icon: const Icon(Icons.close_rounded),
                        ),
                ),
              ),
              const SizedBox(height: 18),
              if (query.isNotEmpty) ...[
                SettingsGroup(children: found),
                if (found.isEmpty)
                  Padding(
                    padding: const EdgeInsets.all(24),
                    child: Text(l10n.settingsNothingFound,
                        textAlign: TextAlign.center),
                  ),
              ] else ...[
                _accountHeader(context, cfg),
                SettingsGroup(
                  title: l10n.accountsTitle,
                  hint: widget.appState.otherAccounts.isEmpty
                      ? null
                      : l10n.accountsHint,
                  children: [
                    if (widget.appState.otherAccounts.isNotEmpty)
                      AccountRows(appState: widget.appState),
                    SettingsRow(
                      icon: Icons.person_add_alt_1_outlined,
                      title: l10n.accountsAdd,
                      subtitle: l10n.accountsAddHint,
                      onTap: widget.appState.switchingAccount
                          ? null
                          : () => changeAccount(context, widget.appState),
                    ),
                  ],
                ),
                if (widget.appState.lastError != null)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(16, 0, 16, 22),
                    child: Text(
                      widget.appState.lastError!,
                      style:
                          TextStyle(color: Theme.of(context).colorScheme.error),
                    ),
                  ),
                SettingsGroup(
                  title: l10n.presenceTitle,
                  hint: l10n.presenceHint,
                  children: [
                    Padding(
                      padding: const EdgeInsets.all(12),
                      child: PresenceSelector(
                        selected: presenceFromString(
                            widget.appState.prefs.presenceStatus),
                        onChanged: _setPresence,
                      ),
                    ),
                  ],
                ),
                for (final (title, rows) in groups)
                  SettingsGroup(
                    title: title.isEmpty ? null : title,
                    children: [for (final row in rows) _row(context, row)],
                  ),
              ],
            ],
          ),
        );
      },
    );
  }

  /// Who is signed in. A tap opens the profile to change it.
  Widget _accountHeader(BuildContext context, CoreConfig cfg) {
    final scheme = Theme.of(context).colorScheme;
    final muted =
        TextStyle(fontSize: UiTokens.textLabel, color: scheme.onSurfaceVariant);
    final running = widget.appState.isRunning;
    final refused = widget.appState.relayRefused;
    final name = cfg.displayName.trim();
    return SettingsGroup(
      children: [
        InkWell(
          onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
              builder: (_) => ProfileEditScreen(appState: widget.appState))),
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Row(
              children: [
                ChatAvatar(
                  name: name.isEmpty ? cfg.username : name,
                  imageUrl: cfg.iconUrl,
                  size: 60,
                ),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        name.isEmpty ? cfg.username : name,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                            fontSize: UiTokens.textHeading,
                            fontWeight: FontWeight.w700),
                      ),
                      Text('@${cfg.username}@${cfg.domain}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: muted),
                      const SizedBox(height: 4),
                      Row(
                        children: [
                          StatusDot(
                            color: running && !refused
                                ? const Color(UiTokens.online)
                                : const Color(UiTokens.away),
                            size: 8,
                          ),
                          const SizedBox(width: 6),
                          Flexible(
                            child: Text(
                              refused
                                  ? context.l10n.relayRefusedShort
                                  : running
                                      ? context.l10n.coreOnline
                                      : context.l10n.coreOffline,
                              style:
                                  muted.copyWith(fontSize: UiTokens.textMeta),
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
                Icon(Icons.chevron_right_rounded,
                    color: scheme.onSurfaceVariant),
              ],
            ),
          ),
        ),
      ],
    );
  }

  /// Deleting the identity cannot be undone, so the recovery key is offered first.
  Future<void> _removeAccount(BuildContext context, CoreConfig cfg) async {
    final l = context.l10n;
    final choice = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        icon: Icon(Icons.warning_amber_rounded,
            color: Theme.of(context).colorScheme.error),
        title: Text(l.resetAppTitle),
        content: Text(l.resetAppHint('@${cfg.username}@${cfg.domain}')),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.cancel),
          ),
          TextButton(
            style: TextButton.styleFrom(
                foregroundColor: Theme.of(context).colorScheme.error),
            onPressed: () => Navigator.of(context).pop('remove'),
            child: Text(l.resetAppAction),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop('recovery'),
            child: Text(l.resetAppBackup),
          ),
        ],
      ),
    );
    if (!context.mounted) return;
    if (choice == 'recovery') {
      await Navigator.of(context).push(MaterialPageRoute<void>(
          builder: (_) => SecuritySettingsScreen(appState: widget.appState)));
    } else if (choice == 'remove') {
      await widget.appState.removeAccount();
    }
  }
}

class _AdvancedScreen extends StatelessWidget {
  const _AdvancedScreen(
      {required this.title, required this.entries, required this.open});

  final String title;
  final List<_Entry> entries;
  final void Function(BuildContext context, _Entry entry) open;

  @override
  Widget build(BuildContext context) => Scaffold(
        appBar: AppBar(title: Text(title)),
        body: SettingsPage(
          children: [
            SettingsGroup(
              children: [
                for (final entry in entries)
                  SettingsRow(
                    icon: entry.icon,
                    title: entry.title,
                    subtitle: entry.subtitle,
                    onTap: () => open(context, entry),
                  ),
              ],
            ),
          ],
        ),
      );
}
