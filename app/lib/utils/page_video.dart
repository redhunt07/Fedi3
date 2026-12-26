/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:html/parser.dart' as html_parser;

/// Whether the name of the file at [path] is the one of a video.
bool looksLikeVideoFile(String path) => const {
      '.mp4',
      '.webm',
      '.mov',
      '.m4v',
      '.ogv',
      '.mkv',
      '.m3u8',
      '.mpd',
    }.any(path.toLowerCase().endsWith);

/// The first video of a page that a player can open.
///
/// Pages also announce their web player, the subtitles and the pictures of the
/// article in the same places: an address counts only when its name or the type
/// declared beside it says that it is a video. [resolve] gives the full address,
/// or null when it must not be used.
String? videoInPage(
  String html, {
  required String? Function(String raw) resolve,
}) {
  String? video(String? raw, {String? type}) {
    final url = resolve(raw?.trim() ?? '');
    if (url == null) return null;
    final declared = type?.trim().toLowerCase() ?? '';
    final isVideo = looksLikeVideoFile(Uri.parse(url).path) ||
        declared.startsWith('video/') ||
        declared.contains('mpegurl');
    return isVideo ? url : null;
  }

  Iterable<Map<Object, String>> tags(String name) =>
      RegExp('<$name\\s[^>]*>', caseSensitive: false)
          .allMatches(html)
          .map((m) => html_parser.parseFragment(m[0]).children.firstOrNull)
          .nonNulls
          .map((e) => e.attributes);

  final meta = <String, String>{};
  for (final tag in tags('meta')) {
    final key = (tag['property'] ?? tag['name'] ?? '').trim().toLowerCase();
    final content = tag['content']?.trim() ?? '';
    if (content.isNotEmpty) meta.putIfAbsent(key, () => content);
  }
  for (final (key, type) in const [
    ('og:video:secure_url', 'og:video:type'),
    ('og:video:url', 'og:video:type'),
    ('og:video', 'og:video:type'),
    ('twitter:player:stream', 'twitter:player:stream:content_type'),
  ]) {
    final found = video(meta[key], type: meta[type]);
    if (found != null) return found;
  }
  for (final tag in tags('video')) {
    // The element itself says that it is a video.
    final found = video(tag['src'], type: 'video/');
    if (found != null) return found;
  }
  for (final tag in tags('source')) {
    final found = video(tag['src'], type: tag['type']);
    if (found != null) return found;
  }
  for (final m in RegExp(r'"contentUrl"\s*:\s*"([^"]+)"').allMatches(html)) {
    final found = video(m[1]?.replaceAll(r'\/', '/'));
    if (found != null) return found;
  }
  return null;
}
