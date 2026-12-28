/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:html/dom.dart' as dom;
import 'package:html/parser.dart' as html;

/// Text of a post as its author would type it: paragraphs and line breaks stay.
String noteHtmlToPlainText(String source) {
  final out = StringBuffer();
  void visit(dom.Node node) {
    if (node is dom.Text) {
      out.write(node.text.replaceAll(RegExp(r'\s+'), ' '));
      return;
    }
    final name = node is dom.Element ? node.localName : null;
    if (name == 'br') out.write('\n');
    node.nodes.forEach(visit);
    if (name == 'p' || name == 'blockquote' || name == 'pre') out.write('\n\n');
    if (name == 'li' || name == 'div') out.write('\n');
  }

  visit(html.parseFragment(source));
  return out
      .toString()
      .replaceAll(RegExp(r' *\n *'), '\n')
      .replaceAll(RegExp(r'\n{3,}'), '\n\n')
      .trim();
}

/// First web page linked by a post, for its preview card. Profiles, hashtags and
/// the addresses in [exclude] do not count.
String? firstLinkedPage(String source, {Set<String> exclude = const {}}) {
  if (!source.contains('http')) return null;
  bool isPage(String url) {
    final uri = Uri.tryParse(url);
    return uri != null &&
        (uri.scheme == 'http' || uri.scheme == 'https') &&
        uri.host.isNotEmpty &&
        !_isProfilePath(uri.path) &&
        !exclude.contains(url);
  }

  final fragment = html.parseFragment(source);
  for (final link in fragment.querySelectorAll('a[href]')) {
    final url = link.attributes['href']!.trim();
    if (!link.classes.contains('hashtag') && isPage(url)) return url;
  }
  // Addresses written as plain text; the final punctuation is of the sentence.
  for (final match
      in RegExp(r'https?://[^\s<>"]+').allMatches(fragment.text ?? '')) {
    final url = match[0]!.replaceFirst(RegExp(r"[.,;:!?'\)\]]+$"), '');
    if (isPage(url)) return url;
  }
  return null;
}

/// The hashtag that a link in a post points to, without its `#`, or null.
/// Covers the `#name` links the app makes and the `.../tags/name` links of
/// other servers, so a tap on either opens the hashtag in the app.
String? hashtagFromUrl(String url) {
  final u = url.trim();
  if (u.startsWith('#') && u.length > 1) return u.substring(1);
  final uri = Uri.tryParse(u);
  if (uri == null) return null;
  final segments = uri.pathSegments;
  if (segments.length >= 2 &&
      segments[segments.length - 2] == 'tags' &&
      segments.last.isNotEmpty) {
    try {
      return Uri.decodeComponent(segments.last);
    } catch (_) {
      return segments.last;
    }
  }
  return null;
}

bool looksLikeActorUrl(String url) {
  final uri = Uri.tryParse(url.trim());
  return uri != null && uri.host.isNotEmpty && _isProfilePath(uri.path);
}

bool _isProfilePath(String path) =>
    path.startsWith('/users/') || path.startsWith('/@');
