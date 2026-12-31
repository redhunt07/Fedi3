/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../screens/profile_screen.dart';
import 'status_avatar.dart';

/// `@user@host` of an account, from its profile or, without one, its address.
String actorHandle(String actorUrl, ActorProfile? profile) {
  final uri = Uri.tryParse(actorUrl);
  final user = profile?.preferredUsername ??
      (uri == null || uri.pathSegments.isEmpty ? '' : uri.pathSegments.last);
  final host = uri?.host ?? '';
  if (user.isEmpty) return host.isEmpty ? actorUrl : '@$host';
  return host.isEmpty ? '@$user' : '@$user@$host';
}

/// One account in a list of people: picture, name, address, and what can be
/// done with it on the right. A tap opens the profile.
class PersonTile extends StatelessWidget {
  const PersonTile({
    super.key,
    required this.appState,
    required this.actorUrl,
    this.profile,
    this.lookUp = true,
    this.title,
    this.subtitle,
    this.trailing,
    this.showStatus = true,
    this.badge,
  });

  final AppState appState;
  final String actorUrl;

  /// Already known to the list; without it the tile looks the account up.
  final ActorProfile? profile;

  /// False when the list loads the profiles by itself.
  final bool lookUp;

  /// Shown until the name is known. Default: the address.
  final String? title;

  /// Replaces the address below the name.
  final String? subtitle;
  final Widget? trailing;
  final bool showStatus;

  /// Over the bottom corner of the picture.
  final Widget? badge;

  static Future<ActorProfile?> _find(String actorUrl) async {
    try {
      return await ActorRepository.instance.getActor(actorUrl);
    } catch (_) {
      // The address is shown instead of the name.
      return null;
    }
  }

  @override
  Widget build(BuildContext context) {
    if (profile != null || !lookUp) return _tile(context, profile);
    return FutureBuilder<ActorProfile?>(
      future: _find(actorUrl),
      builder: (context, snapshot) => _tile(context, snapshot.data),
    );
  }

  Widget _tile(BuildContext context, ActorProfile? profile) {
    final handle = actorHandle(actorUrl, profile);
    final name = profile?.displayName.trim() ?? '';
    final below = subtitle ?? (name.isEmpty && title == null ? null : handle);
    final picture = StatusAvatar(
      imageUrl: profile?.iconUrl ?? '',
      size: 42,
      showStatus: showStatus,
      statusKey: actorUrl,
    );
    return ListTile(
      minTileHeight: 60,
      contentPadding: const EdgeInsets.symmetric(horizontal: 16),
      horizontalTitleGap: 12,
      leading: badge == null
          ? picture
          : Stack(
              clipBehavior: Clip.none,
              children: [
                picture,
                Positioned(right: -5, bottom: -3, child: badge!),
              ],
            ),
      title: Text(
        name.isNotEmpty ? name : (title ?? handle),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: const TextStyle(fontWeight: FontWeight.w700),
      ),
      subtitle: below == null
          ? null
          : Text(below, maxLines: 1, overflow: TextOverflow.ellipsis),
      trailing: trailing,
      onTap: () => Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => ProfileScreen(appState: appState, actorUrl: actorUrl),
      )),
    );
  }
}
