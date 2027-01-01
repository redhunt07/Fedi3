/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// An invitation to a group: `fedi3://chat/<group>?by=<member>&key=<secret>`.
///
/// The members named there let in whoever shows the key.
class ChatLink {
  const ChatLink({required this.threadId, required this.key, required this.by});

  final String threadId;

  /// Empty in the links made before 1.0.4, which let nobody in.
  final String key;
  final List<String> by;

  bool get complete => key.isNotEmpty && by.isNotEmpty;

  static final RegExp _thread =
      RegExp(r'^urn:fedi3:chat:(?!dm:)[A-Za-z0-9_-]+$');

  /// Also inside a shared message. Null when [raw] holds no such link.
  static ChatLink? tryParse(String raw) {
    final match =
        RegExp(r'fedi3://chat/\S+', caseSensitive: false).firstMatch(raw);
    final uri = match == null ? null : Uri.tryParse(match.group(0)!);
    if (uri == null) return null;
    try {
      final thread = Uri.decodeComponent(uri.path.replaceFirst('/', ''));
      if (!_thread.hasMatch(thread)) return null;
      return ChatLink(
        threadId: thread,
        key: uri.queryParameters['key']?.trim() ?? '',
        by: [
          for (final actor in uri.queryParametersAll['by'] ?? const <String>[])
            if (Uri.tryParse(actor)?.scheme.startsWith('http') ?? false) actor,
        ],
      );
    } on FormatException {
      return null;
    } on ArgumentError {
      // Malformed percent-encoding.
      return null;
    }
  }
}
