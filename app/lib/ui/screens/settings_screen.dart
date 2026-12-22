/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart'
    show defaultTargetPlatform, TargetPlatform;
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../../state/peer_presence_store.dart';
import '../theme/ui_tokens.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/presence_selector.dart';
import 'audio_settings_screen.dart';
import 'backup_screen.dart';
import 'client_updates_screen.dart';
import 'dev_core_screen.dart';
import 'edit_config_screen.dart';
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
import 'security_settings_screen.dart';
import 'translation_settings_screen.dart';
import 'ui_settings_screen.dart';

class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  Future<void> _setPresence(PresenceStatus status) async {
    await widget.appState.updatePrefs(
      (current) => current.copyWith(presenceStatus: presenceStatusName(status)),
    );
    await PeerPresenceStore.instance.setSelfStatus(status);
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.appState,
      builder: (context, _) {
        final cfg = widget.appState.config!;

        return Scaffold(
          appBar: AppBar(title: Text(context.l10n.settingsTitle)),
          body: Center(
            child: SizedBox(
              width: UiTokens.contentMaxWidth,
              child: ListView(
                // Keep the last entries clear of the system navigation bar.
                padding: EdgeInsets.fromLTRB(
                    20, 16, 20, 24 + MediaQuery.paddingOf(context).bottom),
                children: [
                  _accountHeader(context, cfg),
                  if (widget.appState.lastError != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 10),
                      child: Text(
                        widget.appState.lastError!,
                        style: TextStyle(
                          color: Theme.of(context).colorScheme.error,
                        ),
                      ),
                    ),
                  _section(context, context.l10n.presenceTitle),
                  GlassPanel(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          context.l10n.presenceHint,
                          style: TextStyle(
                            color:
                                Theme.of(context).colorScheme.onSurfaceVariant,
                            fontSize: 12,
                          ),
                        ),
                        const SizedBox(height: 12),
                        PresenceSelector(
                          selected: presenceFromString(
                            widget.appState.prefs.presenceStatus,
                          ),
                          onChanged: _setPresence,
                        ),
                      ],
                    ),
                  ),
                  _section(context, context.l10n.settingsAccount),
                  _tile(
                    context,
                    icon: Icons.badge_outlined,
                    title: context.l10n.profileEditTitle,
                    subtitle: context.l10n.profileEditHint,
                    onTap: () => _push(
                      context,
                      ProfileEditScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.person_add_alt_1_outlined,
                    title: context.l10n.settingsFollowRequests,
                    subtitle: context.l10n.settingsFollowRequestsHint,
                    onTap: () => _push(
                      context,
                      FollowRequestsScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.bookmark_border_rounded,
                    title: context.l10n.savedTitle,
                    subtitle: context.l10n.savedHint,
                    onTap: () =>
                        _push(context, SavedScreen(appState: widget.appState)),
                  ),
                  _tile(
                    context,
                    icon: Icons.qr_code_2_rounded,
                    title: context.l10n.inviteTitle,
                    subtitle: context.l10n.inviteTileHint,
                    onTap: () =>
                        _push(context, InviteScreen(appState: widget.appState)),
                  ),
                  _tile(
                    context,
                    icon: Icons.group_add_outlined,
                    title: context.l10n.starterTitle,
                    subtitle: context.l10n.starterTileHint,
                    onTap: () => _push(
                      context,
                      StarterPacksScreen(appState: widget.appState),
                    ),
                  ),
                  _section(context, context.l10n.settingsDevicesSection),
                  _tile(
                    context,
                    icon: Icons.devices_rounded,
                    title: context.l10n.settingsLinkDevice,
                    subtitle: context.l10n.settingsLinkDeviceHint,
                    onTap: () => _linkDevice(context, cfg),
                  ),
                  _tile(
                    context,
                    icon: Icons.archive_outlined,
                    title: context.l10n.backupTitle,
                    subtitle: context.l10n.backupHint,
                    onTap: () =>
                        _push(context, BackupScreen(appState: widget.appState)),
                  ),
                  _section(context, context.l10n.privacyTitle),
                  _tile(
                    context,
                    icon: Icons.lock_outline_rounded,
                    title: context.l10n.privacyTitle,
                    subtitle: context.l10n.privacyHint,
                    onTap: () => _push(
                      context,
                      PrivacySettingsScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.gavel_rounded,
                    title: context.l10n.moderationTitle,
                    subtitle: context.l10n.moderationHintTitle,
                    onTap: () => _push(
                      context,
                      ModerationSettingsScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.shield_outlined,
                    title: context.l10n.securityTitle,
                    subtitle: context.l10n.securityHint,
                    onTap: () => _push(
                      context,
                      SecuritySettingsScreen(appState: widget.appState),
                    ),
                  ),
                  _section(context, context.l10n.uiSettingsTitle),
                  _tile(
                    context,
                    icon: Icons.palette_outlined,
                    title: context.l10n.uiSettingsTitle,
                    subtitle: context.l10n.uiSettingsHint,
                    onTap: () => _push(
                      context,
                      UiSettingsScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.translate_rounded,
                    title: context.l10n.translationTitle,
                    subtitle: context.l10n.translationHint,
                    onTap: () => _push(
                      context,
                      TranslationSettingsScreen(appState: widget.appState),
                    ),
                  ),
                  // Audio routing is a desktop concern: Android picks the route
                  // through the system audio policy during a call.
                  if (defaultTargetPlatform == TargetPlatform.linux ||
                      defaultTargetPlatform == TargetPlatform.windows ||
                      defaultTargetPlatform == TargetPlatform.macOS)
                    _tile(
                      context,
                      icon: Icons.headphones_rounded,
                      title: context.l10n.audioSettingsTitle,
                      subtitle: context.l10n.audioSettingsHint,
                      onTap: () => _push(
                        context,
                        AudioSettingsScreen(appState: widget.appState),
                      ),
                    ),
                  _section(context, context.l10n.networkingTitle),
                  _tile(
                    context,
                    icon: Icons.dns_outlined,
                    title: context.l10n.settingsServerConfig,
                    subtitle: '${cfg.username}@${cfg.domain}',
                    onTap: () => _push(
                      context,
                      EditConfigScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.lan_outlined,
                    title: context.l10n.networkingTitle,
                    subtitle: context.l10n.networkingHintTitle,
                    onTap: () => _push(
                      context,
                      NetworkingSettingsScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.hub_rounded,
                    title: context.l10n.navRelays,
                    subtitle: context.l10n.settingsRelaysHint,
                    onTap: () =>
                        _push(context, RelaysScreen(appState: widget.appState)),
                  ),
                  _section(context, context.l10n.settingsAdvancedDev),
                  _tile(
                    context,
                    icon: Icons.system_update_alt,
                    title: context.l10n.clientUpdatesTitle,
                    subtitle: context.l10n.clientUpdatesHint,
                    onTap: () => _push(context, const ClientUpdatesScreen()),
                  ),
                  _tile(
                    context,
                    icon: Icons.terminal_rounded,
                    title: context.l10n.settingsAdvancedDev,
                    subtitle: context.l10n.settingsAdvancedDevHint,
                    onTap: () => _push(
                      context,
                      DevCoreScreen(appState: widget.appState),
                    ),
                  ),
                  _tile(
                    context,
                    icon: Icons.logout_rounded,
                    title: context.l10n.settingsLogout,
                    subtitle: context.l10n.settingsLogoutHint,
                    danger: true,
                    onTap: () => _removeAccount(context, cfg),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _accountHeader(BuildContext context, CoreConfig cfg) {
    final scheme = Theme.of(context).colorScheme;
    final running = widget.appState.isRunning;
    return Container(
      padding: const EdgeInsets.all(UiTokens.padCard),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [
            scheme.primary.withAlpha(46),
            scheme.secondary.withAlpha(28),
          ],
        ),
        border: Border.all(color: scheme.primary.withAlpha(70)),
      ),
      child: Row(
        children: [
          CircleAvatar(
            radius: 26,
            backgroundColor: scheme.primary.withAlpha(40),
            // The profile picture when there is one, the initial otherwise.
            foregroundImage: cfg.iconUrl.trim().isEmpty
                ? null
                : ResizeImage(NetworkImage(cfg.iconUrl.trim()), width: 156),
            onForegroundImageError:
                cfg.iconUrl.trim().isEmpty ? null : (_, __) {},
            child: Text(
              cfg.username.isEmpty
                  ? '?'
                  : cfg.username.characters.first.toUpperCase(),
              style: Theme.of(context).textTheme.titleLarge?.copyWith(
                    color: scheme.onSurface,
                    fontWeight: FontWeight.w800,
                  ),
            ),
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  cfg.username,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context)
                      .textTheme
                      .titleMedium
                      ?.copyWith(fontWeight: FontWeight.w700),
                ),
                Text(
                  cfg.domain,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context).textTheme.labelSmall?.copyWith(
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                ),
                const SizedBox(height: 4),
                Row(
                  children: [
                    StatusDot(
                      color: running
                          ? const Color(0xFF3DDC97)
                          : const Color(0xFFF2A33A),
                      size: 7,
                    ),
                    const SizedBox(width: 6),
                    Flexible(
                      child: Text(
                        running
                            ? context.l10n.coreOnline
                            : context.l10n.coreOffline,
                        style: Theme.of(context).textTheme.labelSmall,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _section(BuildContext context, String title) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(4, 20, 4, 8),
      child: Text(
        title.toUpperCase(),
        style: Theme.of(context).textTheme.labelSmall?.copyWith(
              letterSpacing: 1.1,
              fontWeight: FontWeight.w800,
              color: Theme.of(context).colorScheme.onSurfaceVariant,
            ),
      ),
    );
  }

  Widget _tile(
    BuildContext context, {
    required IconData icon,
    required String title,
    required String subtitle,
    required VoidCallback onTap,
    bool danger = false,
  }) {
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: GlassPanel(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        onTap: onTap,
        child: Row(
          children: [
            Container(
              width: 34,
              height: 34,
              decoration: BoxDecoration(
                borderRadius: BorderRadius.circular(11),
                color: danger ? scheme.error : null,
                gradient: danger
                    ? null
                    : LinearGradient(
                        begin: Alignment.topLeft,
                        end: Alignment.bottomRight,
                        colors: [
                          scheme.primary.withAlpha(220),
                          const Color(UiTokens.brandCyan).withAlpha(190),
                        ],
                      ),
              ),
              child: Icon(icon, size: 18, color: Colors.white),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                      fontWeight: FontWeight.w800,
                      fontSize: 13,
                    ),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    subtitle,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 11,
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                ],
              ),
            ),
            Icon(
              Icons.chevron_right_rounded,
              size: 18,
              color: scheme.onSurfaceVariant,
            ),
          ],
        ),
      ),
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
      _push(context, SecuritySettingsScreen(appState: widget.appState));
    } else if (choice == 'remove') {
      await widget.appState.stopCore();
      await widget.appState.clearConfig();
    }
  }

  void _linkDevice(BuildContext context, CoreConfig cfg) {
    // The already logged-in client shows the QR; the new device scans it.
    _push(context, PairingScreen(appState: widget.appState));
  }

  void _push(BuildContext context, Widget page) {
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));
  }
}
