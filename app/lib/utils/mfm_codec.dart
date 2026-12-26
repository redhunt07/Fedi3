/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:html/dom.dart' as dom;
import 'package:html/parser.dart' as html;

/// Converts a Markdown/MFM subset into sanitized HTML for ActivityPub.
/// Supported blocks: headings, quotes, bullet/numbered lists, fenced code,
/// dividers and paragraphs. Inline: bold, italic, strike, code, links and a
/// small set of Misskey MFM style tokens.
class MfmCodec {
  static String toHtml(String input) {
    final raw = input.replaceAll('\r\n', '\n').replaceAll('\r', '\n').trim();
    if (raw.isEmpty) return '';

    final lines = raw.split('\n');
    final out = <String>[];
    var i = 0;
    while (i < lines.length) {
      final line = lines[i];
      if (line.trim().isEmpty) {
        i++;
        continue;
      }
      if (line.trimLeft().startsWith('```')) {
        i++;
        final code = <String>[];
        while (i < lines.length && !lines[i].trimLeft().startsWith('```')) {
          code.add(lines[i]);
          i++;
        }
        if (i < lines.length) i++;
        out.add('<pre><code>${_escapeHtml(code.join('\n'))}</code></pre>');
        continue;
      }
      final heading = RegExp(r'^(#{1,3})\s+(.*)$').firstMatch(line);
      if (heading != null) {
        final level = heading.group(1)!.length;
        out.add('<h$level>${_inline(heading.group(2)!)}</h$level>');
        i++;
        continue;
      }
      if (line.trim() == '---') {
        out.add('<hr>');
        i++;
        continue;
      }
      if (line.startsWith('>')) {
        final buf = <String>[];
        while (i < lines.length && lines[i].startsWith('>')) {
          buf.add(lines[i].replaceFirst(RegExp(r'^>\s?'), ''));
          i++;
        }
        out.add(
            '<blockquote><p>${buf.map(_inline).join('<br>')}</p></blockquote>');
        continue;
      }
      if (RegExp(r'^[-*]\s+').hasMatch(line)) {
        final items = <String>[];
        while (i < lines.length && RegExp(r'^[-*]\s+').hasMatch(lines[i])) {
          items.add(lines[i].replaceFirst(RegExp(r'^[-*]\s+'), ''));
          i++;
        }
        out.add(
            '<ul>${items.map((e) => '<li>${_inline(e)}</li>').join()}</ul>');
        continue;
      }
      if (RegExp(r'^\d+\.\s+').hasMatch(line)) {
        final items = <String>[];
        while (i < lines.length && RegExp(r'^\d+\.\s+').hasMatch(lines[i])) {
          items.add(lines[i].replaceFirst(RegExp(r'^\d+\.\s+'), ''));
          i++;
        }
        out.add(
            '<ol>${items.map((e) => '<li>${_inline(e)}</li>').join()}</ol>');
        continue;
      }
      final para = <String>[];
      while (i < lines.length) {
        final l = lines[i];
        if (l.trim().isEmpty ||
            RegExp(r'^(#{1,3})\s+').hasMatch(l) ||
            l.trim() == '---' ||
            l.startsWith('>') ||
            RegExp(r'^[-*]\s+').hasMatch(l) ||
            RegExp(r'^\d+\.\s+').hasMatch(l) ||
            l.trimLeft().startsWith('```')) {
          break;
        }
        para.add(l);
        i++;
      }
      out.add('<p>${para.map(_inline).join('<br>')}</p>');
    }
    return out.join();
  }

  /// The text that [toHtml] makes [source] from, to edit a published post.
  /// Tags of other programs that have no marker leave only their text.
  static String fromHtml(String source) {
    final blocks = <String>[];
    // Text outside of any block is a paragraph of its own.
    final loose = StringBuffer();
    void flush() {
      final text = _trimLines(loose.toString());
      if (text.isNotEmpty) blocks.add(text);
      loose.clear();
    }

    for (final node in html.parseFragment(source).nodes) {
      final block = node is dom.Element ? _block(node) : null;
      if (block == null) {
        loose.write(_markers(node));
        continue;
      }
      flush();
      if (block.isNotEmpty) blocks.add(block);
    }
    flush();
    return blocks.join('\n\n');
  }

  /// Null when [element] is not a block.
  static String? _block(dom.Element element) {
    String inside() => _trimLines(element.nodes.map(_markers).join());
    Iterable<String> items() => element.children
        .where((e) => e.localName == 'li')
        .map((e) => _trimLines(e.nodes.map(_markers).join())
            .replaceAll(RegExp(r'\n+'), ' '));
    switch (element.localName) {
      case 'p':
        return inside();
      case 'h1':
        return '# ${inside()}';
      case 'h2':
        return '## ${inside()}';
      case 'h3' || 'h4' || 'h5' || 'h6':
        return '### ${inside()}';
      case 'hr':
        return '---';
      case 'pre':
        return '```\n${element.text.trimRight()}\n```';
      case 'ul':
        return items().map((item) => '- $item').join('\n');
      case 'ol':
        return items().indexed.map((e) => '${e.$1 + 1}. ${e.$2}').join('\n');
      case 'blockquote':
        return fromHtml(element.innerHtml)
            .split('\n')
            .map((line) => line.isEmpty ? '>' : '> $line')
            .join('\n');
      case 'div' || 'section' || 'article':
        return fromHtml(element.innerHtml);
    }
    return null;
  }

  static String _markers(dom.Node node) {
    if (node is dom.Text) return node.text.replaceAll('\n', ' ');
    if (node is! dom.Element) return '';
    final text = node.nodes.map(_markers).join();
    if (node.localName == 'br') return '\n';
    if (node.localName == 'img') return node.attributes['alt'] ?? '';
    if (text.trim().isEmpty) return text;
    return switch (node.localName) {
      'strong' || 'b' => '**$text**',
      'em' || 'i' => '*$text*',
      'del' || 's' || 'strike' => '~~$text~~',
      'code' => '`$text`',
      // Links made from the text when the post was published.
      'a'
          when node.classes.contains('mention') ||
              node.attributes['href'] == text =>
        text,
      'a' => switch (node.attributes['href']) {
          final href? when href.isNotEmpty => '[$text]($href)',
          _ => text,
        },
      'span' => _styled(node.attributes['style'] ?? '', text),
      _ => text,
    };
  }

  static String _styled(String style, String text) {
    final token = RegExp(r'font-size:([0-9.]+)em|'
            r'font-family:(serif|monospace|sans-serif)|'
            r'text-align:(center|left|right)')
        .firstMatch(style);
    if (token == null) return text;
    final name = token[1] != null
        ? 'x${token[1]}'
        : token[2] != null
            ? 'font.${token[2]}'
            : token[3];
    return '\$[$name $text]';
  }

  static String _trimLines(String text) =>
      text.split('\n').map((line) => line.trim()).join('\n').trim();

  static bool hasMarkers(String input) {
    final s = input;
    return RegExp(
      r'(\*\*.+\*\*|~~.+~~|`[^`]+`|:[^\s:]+:|\[[^\]]+\]\([^)]+\)|^#{1,3}\s+|^>\s?|^[-*]\s+|^\d+\.\s+|^---+$|```|\$\[[^\]]+\])',
      multiLine: true,
    ).hasMatch(s);
  }

  static String _inline(String input) {
    var out = _escapeHtml(input);
    out = out.replaceAllMapped(RegExp(r'\[([^\]]+)\]\(([^)]+)\)'),
        (m) => '<a href="${m[2]}">${m[1]}</a>');
    out = out.replaceAllMapped(
        RegExp(r'`([^`]+)`'), (m) => '<code>${m[1]}</code>');
    out = out.replaceAllMapped(
        RegExp(r'\*\*([^*]+)\*\*'), (m) => '<strong>${m[1]}</strong>');
    out = out.replaceAllMapped(
        RegExp(r'~~([^~]+)~~'), (m) => '<del>${m[1]}</del>');
    out =
        out.replaceAllMapped(RegExp(r'\*([^*]+)\*'), (m) => '<em>${m[1]}</em>');
    out = out.replaceAllMapped(
        RegExp(r'\$\[(x[0-9.]+)\s+([^\]]*)\]'),
        (m) =>
            '<span style="font-size:${m[1]!.substring(1)}em">${m[2]}</span>');
    out = out.replaceAllMapped(RegExp(r'\$\[font\.serif\s+([^\]]*)\]'),
        (m) => '<span style="font-family:serif">${m[1]}</span>');
    out = out.replaceAllMapped(RegExp(r'\$\[font\.monospace\s+([^\]]*)\]'),
        (m) => '<span style="font-family:monospace">${m[1]}</span>');
    out = out.replaceAllMapped(RegExp(r'\$\[font\.sans-serif\s+([^\]]*)\]'),
        (m) => '<span style="font-family:sans-serif">${m[1]}</span>');
    for (final align in const ['center', 'left', 'right']) {
      out = out.replaceAllMapped(
          RegExp('\\\$\\[$align\\s+([^\\]]*)\\]'),
          (m) =>
              '<span style="display:block;text-align:$align">${m[1]}</span>');
    }
    return out;
  }

  static String _escapeHtml(String input) {
    return input
        .replaceAll('&', '&amp;')
        .replaceAll('<', '&lt;')
        .replaceAll('>', '&gt;')
        .replaceAll('"', '&quot;')
        .replaceAll("'", '&#39;');
  }
}
