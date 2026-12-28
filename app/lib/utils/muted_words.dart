/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Muted words and hashtags, compared as the core compares them
/// (`crates/fedi3_core/src/muted_words.rs`). The core is what leaves the posts
/// out of the timelines; this copy hides at once what is already on the screen
/// when a word is muted.
class MutedWords {
  MutedWords(Iterable<String> entries)
      : _pattern = _compile(entries.toList(growable: false));

  static final none = MutedWords(const []);

  /// Every entry at once; null when there is none.
  final RegExp? _pattern;

  bool get isEmpty => _pattern == null;

  static const _wordChar = r'[\p{L}\p{N}_]';
  static final _edge = RegExp('^$_wordChar\$', unicode: true);

  /// What the user typed, as the core stores it: lower case, single spaces,
  /// and a leading `#` for a hashtag. Null when there is nothing to match.
  static String? normalize(String input) {
    var text = input.trim().split(RegExp(r'\s+')).join(' ').toLowerCase();
    if (text.startsWith('#')) {
      final tag = text.replaceFirst(RegExp(r'^#+'), '');
      if (!RegExp('^$_wordChar+\$', unicode: true).hasMatch(tag)) return null;
      text = '#$tag';
    }
    final valid = RegExp(r'[\p{L}\p{N}]', unicode: true).hasMatch(text) &&
        text.runes.length <= 80;
    return valid ? text : null;
  }

  static RegExp? _compile(List<String> entries) {
    if (entries.isEmpty) return null;
    // A match must not continue into a word: "cat" is not in "category".
    final alternatives = entries.map((entry) {
      final before = _edge.hasMatch(String.fromCharCode(entry.runes.first))
          ? '(?<!$_wordChar)'
          : '';
      final after = _edge.hasMatch(String.fromCharCode(entry.runes.last))
          ? '(?!$_wordChar)'
          : '';
      return '$before${RegExp.escape(entry)}$after';
    });
    return RegExp(alternatives.join('|'), unicode: true, caseSensitive: false);
  }

  /// Whether [post], the object of an activity, holds a muted word or hashtag.
  bool hides(Map<dynamic, dynamic> post) {
    final pattern = _pattern;
    if (pattern == null) return false;
    final text = StringBuffer();
    void add(Object? html) {
      if (html is! String) return;
      text
        ..write(_plain(html))
        ..write(' ');
    }

    add(post['summary']);
    add(post['name']);
    add(post['content']);
    for (final key in const ['attachment', 'oneOf', 'anyOf']) {
      final items = post[key];
      if (items is! List) continue;
      for (final item in items) {
        if (item is Map) add(item['name']);
      }
    }
    final tags = post['tag'];
    if (tags is List) {
      for (final tag in tags) {
        if (tag is! Map || tag['type'] != 'Hashtag') continue;
        final name = tag['name'];
        if (name is String) text.write(' #${name.replaceFirst('#', '')} ');
      }
    }
    return pattern.hasMatch(text.toString().toLowerCase());
  }

  static final _breakingTag = RegExp(
      r'</?(?:p|br|div|li|ul|ol|blockquote|pre|h[1-6]|tr|td|hr)\b[^>]*>',
      caseSensitive: false);
  static final _tag = RegExp(r'<[^>]*>');
  static final _entity =
      RegExp(r'&(#x[0-9a-fA-F]+|#\d+|amp|lt|gt|quot|apos|nbsp);');

  /// The text of [html] without its tags: Mastodon writes a hashtag as
  /// `#<span>cat</span>`, so a tag inside a line leaves no gap.
  static String _plain(String html) => html
          .replaceAll(_breakingTag, ' ')
          .replaceAll(_tag, '')
          .replaceAllMapped(_entity, (match) {
        final name = match[1]!;
        return switch (name) {
          'amp' => '&',
          'lt' => '<',
          'gt' => '>',
          'quot' => '"',
          'apos' => "'",
          'nbsp' => ' ',
          _ => String.fromCharCode(name.startsWith('#x')
              ? int.parse(name.substring(2), radix: 16)
              : int.parse(name.substring(1))),
        };
      });
}
