/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'core_config.dart';
import 'relay_directory.dart';

/// An invitation to Fedi3: who invites and the relay they use.
///
/// It travels as `https://<relay>/invite/<user>`, a page any browser can open,
/// and as `fedi3://invite?relay=<relay>&user=<user>`, which opens the app. It
/// carries public data only: no token and no permission on the relay.
class InviteLink {
  const InviteLink._({required this.relayBase, required this.username});

  /// HTTPS base URL of the relay, without a trailing slash.
  final String relayBase;
  final String username;

  static final RegExp _user = RegExp(r'^[a-z0-9_-]{1,64}$');

  String get host => Uri.parse(relayBase).host;
  String get handle => '@$username@$host';
  String get actorUrl => '$relayBase/users/$username';
  String get webUrl => '$relayBase/invite/$username';

  RelayDirectoryEntry get relay => RelayDirectoryEntry(
        url: relayBase,
        ws: relayBase.replaceFirst('https://', 'wss://'),
        name: host,
        operator: '',
        contact: '',
        region: null,
        added: '',
      );

  /// The invitation of the signed-in account, or null when its relay has no
  /// public HTTPS address to share.
  static InviteLink? forConfig(CoreConfig config) =>
      _build(config.publicBaseUrl, config.username);

  /// Accepts both forms, also inside a shared message. Null when [raw] holds
  /// no valid invitation.
  static InviteLink? tryParse(String raw) {
    final match = RegExp(r'(https|fedi3)://\S+', caseSensitive: false)
        .firstMatch(raw.trim());
    final uri = match == null ? null : Uri.tryParse(match.group(0)!);
    if (uri == null) return null;
    try {
      if (uri.scheme == 'fedi3') {
        if (uri.host != 'invite') return null;
        return _build(
            uri.queryParameters['relay'], uri.queryParameters['user']);
      }
      final segments = uri.pathSegments.where((s) => s.isNotEmpty).toList();
      if (segments.length != 2 || segments.first != 'invite') return null;
      return _build(uri.replace(path: '').origin, segments.last);
    } on FormatException {
      // Malformed percent-encoding.
      return null;
    } on ArgumentError {
      return null;
    }
  }

  static InviteLink? _build(String? relay, String? user) {
    final name = (user ?? '').trim().toLowerCase();
    final uri = Uri.tryParse((relay ?? '').trim());
    if (uri == null ||
        uri.scheme != 'https' ||
        uri.host.isEmpty ||
        uri.userInfo.isNotEmpty ||
        uri.path.replaceAll('/', '').isNotEmpty ||
        !_user.hasMatch(name)) {
      return null;
    }
    return InviteLink._(relayBase: uri.origin, username: name);
  }

  @override
  bool operator ==(Object other) =>
      other is InviteLink &&
      other.relayBase == relayBase &&
      other.username == username;

  @override
  int get hashCode => Object.hash(relayBase, username);
}
