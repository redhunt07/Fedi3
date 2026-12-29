/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:html/dom.dart';
import 'package:html/parser.dart' show parseFragment;

/// What an article may hold: text, pictures and links. Everything else a site
/// puts in its feed (scripts, frames, forms, players, styles) is dropped.
const Set<String> _removed = {
  'script', 'style', 'iframe', 'frame', 'object', 'embed', 'applet', 'form', //
  'input', 'button', 'select', 'textarea', 'noscript', 'svg', 'math', 'link',
  'meta', 'base', 'video', 'audio', 'source', 'track', 'canvas', 'template',
  'dialog', 'nav', 'head', 'title',
};

const Set<String> _keptAttributes = {
  'href', 'src', 'alt', 'title', 'width', 'height', 'colspan', 'rowspan', //
  'start', 'reversed', 'datetime', 'cite',
};

/// Where sites that load pictures late keep the real address.
const List<String> _lazySources = [
  'data-src',
  'data-lazy-src',
  'data-original',
  'data-orig-file',
];

String? _webUrl(String? raw, Uri? base) {
  final text = raw?.trim() ?? '';
  if (text.isEmpty || text.length > 2048) return null;
  final parsed = Uri.tryParse(text);
  if (parsed == null) return null;
  final url = base == null ? parsed : base.resolveUri(parsed);
  if (url.host.isEmpty) return null;
  final scheme = url.scheme.toLowerCase();
  return scheme == 'http' || scheme == 'https' ? url.toString() : null;
}

String _withoutQuery(String url) => url.split('?').first.split('#').first;

/// The file of a picture without what sites add for its size, so that the same
/// picture in two sizes is told to be one: `photo-300x200.jpg` and `photo.jpg`.
String _pictureKey(String url) {
  final path = Uri.tryParse(_withoutQuery(url))?.pathSegments ?? const [];
  if (path.isEmpty) return url;
  return path.last
      .toLowerCase()
      .replaceFirst(RegExp(r'-\d{2,4}x\d{2,4}(?=\.[a-z0-9]+$)'), '');
}

int? _pixels(Element element, String side) =>
    int.tryParse((element.attributes[side] ?? '').trim());

void _unwrap(Element element) {
  final parent = element.parentNode;
  if (parent == null) return;
  for (final child in element.nodes.toList()) {
    parent.insertBefore(child, element);
  }
  element.remove();
}

bool _isBlank(Element element) =>
    element.text.trim().replaceAll('\u00a0', '').isEmpty &&
    element.querySelector('img') == null;

String _plain(String text) =>
    text.replaceAll(RegExp(r'[\s\u00a0]+'), ' ').trim().toLowerCase();

final RegExp _readingTime =
    RegExp(r'^\d+\s*(min|mins|minute|minutes|minuti)\b.{0,12}$');

/// Characters of text that come before [target] in the article.
int _textBefore(Node root, Node target) {
  var count = 0;
  bool walk(Node node) {
    if (identical(node, target)) return true;
    if (node is Text) count += node.text.trim().length;
    for (final child in node.nodes) {
      if (walk(child)) return true;
    }
    return false;
  }

  walk(root);
  return count;
}

/// An article made ready by [cleanArticle].
class CleanArticle {
  const CleanArticle(this.html, {this.opensWithLead = false});

  final String html;

  /// The text opens with the picture of the article, which then needs no
  /// place of its own above it.
  final bool opensWithLead;
}

/// The text of an article ready to be shown.
///
/// Keeps paragraphs, headings, lists, quotes, tables, links and pictures, with
/// addresses made absolute from [baseUrl], the page of the article. A picture
/// is dropped when it is a tracking pixel or when [images] is off. What the
/// reader already shows above the text is not repeated: the [title] as a
/// first heading, the time it takes to read, and [leadImage] unless the text
/// opens with it, where it stays with its caption.
CleanArticle cleanArticle(
  String html, {
  String baseUrl = '',
  bool images = true,
  String leadImage = '',
  String title = '',
}) {
  final base = Uri.tryParse(baseUrl.trim());
  final absolute = base != null && base.hasScheme ? base : null;
  final fragment = parseFragment(html);
  final lead = leadImage.isEmpty ? '' : _pictureKey(leadImage);
  final leads = <Element>[];

  for (final element in fragment.querySelectorAll('*').toList()) {
    final name = element.localName ?? '';
    if (_removed.contains(name)) {
      element.remove();
      continue;
    }
    if (name == 'img') {
      final lazy = _lazySources
          .map((attribute) => element.attributes[attribute])
          .firstWhere((value) => value != null && value.trim().isNotEmpty,
              orElse: () => null);
      final src = _webUrl(lazy, absolute) ??
          _webUrl(element.attributes['src'], absolute);
      final width = _pixels(element, 'width');
      final height = _pixels(element, 'height');
      final pixel =
          (width != null && width <= 2) || (height != null && height <= 2);
      if (!images || src == null || pixel) {
        element.remove();
        continue;
      }
      element.attributes['src'] = src;
      if (_pictureKey(src) == lead) leads.add(element);
    }
    if (name == 'a') {
      final href = element.attributes['href']?.trim() ?? '';
      final mail = href.toLowerCase().startsWith('mailto:');
      final url = mail ? href : _webUrl(href, absolute);
      if (url == null) {
        _unwrap(element);
        continue;
      }
      element.attributes['href'] = url;
    }
    element.attributes.removeWhere(
        (key, _) => key is! String || !_keptAttributes.contains(key));
  }

  // The title and the reading time, when the site repeats them in the text.
  final wanted = _plain(title);
  for (final element
      in fragment.querySelectorAll('h1,h2,h3,p,div,span').toList()) {
    final heading = element.localName!.startsWith('h');
    // Only what holds nothing but its own few words.
    if (element.text.length > 300 || element.querySelector('img') != null) {
      continue;
    }
    final text = _plain(element.text);
    if ((heading && wanted.isNotEmpty && text == wanted) ||
        _readingTime.hasMatch(text)) {
      element.remove();
    }
  }

  // The picture of the article: where it is, if the text opens with it.
  var opensWithLead = false;
  for (final (index, element) in leads.indexed) {
    if (index == 0 && _textBefore(fragment, element) == 0) {
      opensWithLead = true;
    } else {
      element.remove();
    }
  }

  // What a picture says when pointed at becomes its caption.
  for (final image in fragment.querySelectorAll('img')) {
    final said = image.attributes['title']?.trim() ?? '';
    var inFigure = false;
    for (Node? up = image.parentNode; up != null; up = up.parentNode) {
      if (up is Element && up.localName == 'figure') inFigure = true;
    }
    if (said.length < 20 || inFigure) continue;
    final figure = Element.tag('figure');
    image.replaceWith(figure);
    figure
      ..append(image)
      ..append(Element.tag('figcaption')..text = said);
  }

  // What is left empty once pictures and players are gone.
  for (final name in [
    'figcaption',
    'figure',
    'a',
    'p',
    'li',
    'ul',
    'div',
    'span'
  ]) {
    for (final element in fragment.querySelectorAll(name).toList()) {
      if (_isBlank(element)) element.remove();
    }
  }
  // A caption left without its picture says nothing.
  for (final figure in fragment.querySelectorAll('figure').toList()) {
    if (figure.querySelector('img') == null) figure.remove();
  }
  return CleanArticle(fragment.outerHtml.trim(), opensWithLead: opensWithLead);
}

/// Whether what a feed gave is the article itself, not only its first lines.
/// A post that is a picture and little else, like a comic strip, is whole.
bool isFullArticle(String? contentHtml, String summary) {
  if (contentHtml == null) return false;
  final words = contentHtml
      .replaceAll(RegExp(r'<[^>]*>'), ' ')
      .split(RegExp(r'\s+'))
      .where((word) => word.isNotEmpty)
      .length;
  if (words < 12 && contentHtml.contains('<img')) return true;
  return words > 120 && contentHtml.length > summary.length * 1.5;
}
