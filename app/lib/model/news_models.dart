/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/foundation.dart';

/// A feed the account follows in the news reader.
@immutable
class NewsFeed {
  const NewsFeed({
    required this.url,
    required this.title,
    this.siteUrl = '',
    this.folder = '',
    this.unread = 0,
    this.iconUrl = '',
    this.error = '',
    this.neverRead = false,
  });

  final String url;
  final String title;
  final String siteUrl;

  /// Empty for a feed outside every folder.
  final String folder;
  final int unread;
  final String iconUrl;

  /// Why the last download failed, empty when it did not.
  final String error;

  /// This device has not downloaded it yet: it was added on another one.
  final bool neverRead;

  static NewsFeed? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final url = raw['url'];
    final title = raw['title'];
    if (url is! String || url.isEmpty || title is! String) return null;
    String text(String key) => raw[key] is String ? raw[key] as String : '';
    return NewsFeed(
      url: url,
      title: title,
      siteUrl: text('site_url'),
      folder: text('folder'),
      unread: raw['unread'] is num ? (raw['unread'] as num).toInt() : 0,
      iconUrl: text('icon_url'),
      error: text('error'),
      neverRead: raw['checked_at_ms'] == 0,
    );
  }
}

/// An article of a followed feed.
@immutable
class NewsArticle {
  const NewsArticle({
    required this.id,
    required this.feedUrl,
    required this.feedTitle,
    required this.title,
    this.link = '',
    this.author = '',
    this.summary = '',
    this.imageUrl = '',
    this.publishedMs = 0,
    this.read = false,
    this.saved = false,
    this.contentHtml,
  });

  final String id;
  final String feedUrl;
  final String feedTitle;
  final String title;
  final String link;
  final String author;

  /// A few lines of plain text.
  final String summary;
  final String imageUrl;
  final int publishedMs;
  final bool read;
  final bool saved;

  /// The text as the site published it; `null` in lists, and for an article
  /// saved on another device that this one has not downloaded.
  final String? contentHtml;

  DateTime get published => DateTime.fromMillisecondsSinceEpoch(publishedMs);

  /// Minutes it takes to read the text, at a calm pace; 0 when it is not known.
  int get readingMinutes {
    final html = contentHtml;
    final text = html == null || html.isEmpty ? summary : html;
    final words = text
        .replaceAll(RegExp(r'<[^>]*>'), ' ')
        .split(RegExp(r'\s+'))
        .where((w) => w.isNotEmpty)
        .length;
    if (html == null && words < 60) return 0;
    return (words / 220).ceil().clamp(1, 99);
  }

  NewsArticle copyWith({bool? read, bool? saved}) => NewsArticle(
        id: id,
        feedUrl: feedUrl,
        feedTitle: feedTitle,
        title: title,
        link: link,
        author: author,
        summary: summary,
        imageUrl: imageUrl,
        publishedMs: publishedMs,
        read: read ?? this.read,
        saved: saved ?? this.saved,
        contentHtml: contentHtml,
      );

  static NewsArticle? tryParse(Object? raw) {
    if (raw is! Map) return null;
    final id = raw['id'];
    if (id is! String || id.isEmpty) return null;
    String text(String key) => raw[key] is String ? raw[key] as String : '';
    return NewsArticle(
      id: id,
      feedUrl: text('feed_url'),
      feedTitle: text('feed_title'),
      title: text('title'),
      link: text('link'),
      author: text('author'),
      summary: text('summary'),
      imageUrl: text('image_url'),
      publishedMs:
          raw['published_ms'] is num ? (raw['published_ms'] as num).toInt() : 0,
      read: raw['read'] == true,
      saved: raw['saved'] == true,
      contentHtml:
          raw['content_html'] is String ? raw['content_html'] as String : null,
    );
  }
}

/// Which articles a list shows.
enum NewsFilter { all, unread, saved }

/// What the news reader is showing: a filter, and one feed or one folder.
@immutable
class NewsView {
  const NewsView({this.filter = NewsFilter.all, this.feed, this.folder});

  final NewsFilter filter;
  final String? feed;
  final String? folder;

  /// Tells two views apart, for the list that shows them.
  String get key => '${filter.name}|${feed ?? ''}|${folder ?? ''}';

  @override
  bool operator ==(Object other) => other is NewsView && other.key == key;

  @override
  int get hashCode => key.hashCode;
}
