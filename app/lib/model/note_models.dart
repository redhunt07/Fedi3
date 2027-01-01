/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../utils/mfm_codec.dart';
import 'interaction.dart';
import 'live_replay.dart';
import 'poll.dart';

class NoteEmoji {
  NoteEmoji({required this.name, required this.iconUrl});

  final String name;
  final String iconUrl;

  static List<NoteEmoji> parseList(dynamic raw) {
    final tags = raw is List ? raw : [raw];
    final out = <NoteEmoji>[];
    for (final t in tags) {
      if (t is! Map) continue;
      final m = t.cast<String, dynamic>();
      if ((m['type'] as String?) != 'Emoji') continue;
      final name = (m['name'] as String?)?.trim() ?? '';
      if (name.isEmpty) continue;
      final icon = m['icon'];
      String url = '';
      if (icon is Map) {
        final u = icon['url'];
        if (u is String) url = u.trim();
        if (u is Map) url = (u['href'] as String?)?.trim() ?? '';
      }
      if (url.isEmpty) continue;
      out.add(NoteEmoji(name: name, iconUrl: url));
    }
    return out;
  }
}

class NoteAttachment {
  NoteAttachment({
    required this.url,
    required this.mediaType,
    this.width,
    this.height,
    this.blurhash,
    this.description,
    this.previewUrl,
    this.pageUrl,
  });

  final String url;
  final String mediaType;

  /// Picture of a video or a track, when its server gives one.
  final String? previewUrl;

  /// Web page of the media, for a browser.
  final String? pageUrl;

  /// Pixel size announced by the sender (ActivityPub `width`/`height`).
  final int? width;
  final int? height;

  /// Compact placeholder (`blurhash`), used for its average colour while
  /// the image loads.
  final String? blurhash;

  /// Alt text (ActivityPub `name`).
  final String? description;

  static final _fileName = RegExp(
      r'^[^\n]{1,255}\.(jpe?g|png|gif|webp|avif|hei[cf]|bmp|svg|mp4|m4v|mov|'
      r'webm|mkv|ogv|mp3|m4a|ogg|oga|opus|wav|aac|flac|pdf)$',
      caseSensitive: false);

  /// Text to show with the media. Some servers fill `name` with the file name
  /// when the author wrote nothing: that is not a caption.
  String? get caption {
    final text = description?.trim() ?? '';
    return text.isEmpty || _fileName.hasMatch(text) ? null : text;
  }

  /// ActivityPub attachment, for notes rebuilt from the parsed model.
  Map<String, dynamic> toJson() => {
        'type': 'Document',
        'url': url,
        'mediaType': mediaType,
        if (description != null) 'name': description,
        if (width != null) 'width': width,
        if (height != null) 'height': height,
        if (blurhash != null) 'blurhash': blurhash,
        if (previewUrl != null) 'icon': {'type': 'Image', 'url': previewUrl},
      };

  /// Width / height when both are known and positive.
  double? get aspectRatio {
    final w = width, h = height;
    if (w == null || h == null || w <= 0 || h <= 0) return null;
    return w / h;
  }

  /// The media among the addresses of an ActivityPub `url`: a string, a `Link`
  /// or a list of them. Video servers put there the web page, the torrents and
  /// one file for each size: a phone does not need more than 720 lines. The
  /// pieces of a playlist do not count: a player takes minutes to open a long one.
  static ({String url, String type, Map<String, dynamic> link}) _mediaLink(
      dynamic url) {
    const none = (url: '', type: '', link: <String, dynamic>{});
    var other = none;
    var file = none;
    var stream = none;
    int height(Map<String, dynamic> link) => _int(link['height']) ?? 0;
    for (final raw in url is List ? url : [url]) {
      final link = raw is Map ? raw.cast<String, dynamic>() : {'href': raw};
      final href = _string(link['href']) ?? _string(link['url']) ?? '';
      if (href.isEmpty) continue;
      final type = _mediaType(_string(link['mediaType']) ?? '');
      final found = (url: href, type: type, link: link);
      if (type == _streamType) {
        if (stream.url.isEmpty) stream = found;
      } else if (type.startsWith('video/') && _int(link['height']) == 0) {
        // Only the sound of the video.
        if (other.url.isEmpty) other = found;
      } else if (RegExp(r'^(image|video|audio)/').hasMatch(type)) {
        final now = height(file.link), next = height(link);
        final better = file.url.isEmpty ||
            (now > 720 ? next < now : next > now && next <= 720);
        if (better) file = found;
      } else if (other.url.isEmpty) {
        other = found;
      }
    }
    if (file.url.isNotEmpty) return file;
    return stream.url.isNotEmpty ? stream : other;
  }

  /// Type given to the playlists of a video (HLS), which servers call in many
  /// ways, some of them `audio/`.
  static const _streamType = 'video/mpegurl';

  static String _mediaType(String type) =>
      type.toLowerCase().contains('mpegurl') ? _streamType : type;

  static int? _int(Object? v) => v is num
      ? v.toInt()
      : v is String
          ? int.tryParse(v)
          : null;

  static String? _string(Object? v) {
    final t = v is String ? v.trim() : '';
    return t.isEmpty ? null : t;
  }

  /// The largest picture of an `icon`.
  static String? _picture(Object? icon) {
    String? best;
    var width = -1;
    for (final it in icon is List ? icon : [icon]) {
      if (it is! Map) continue;
      final url = _mediaLink(it['url']).url;
      final w = _int(it['width']) ?? 0;
      if (url.isNotEmpty && w > width) (best, width) = (url, w);
    }
    return best;
  }

  /// Media of a post. A video of PeerTube or a track of Funkwhale is itself the
  /// media, in the `url` of the post.
  static List<NoteAttachment> ofPost(Map<String, dynamic> post) {
    final attached = parseList(post['attachment']);
    if (post['type'] != 'Video' && post['type'] != 'Audio') return attached;
    final own = parseList({...post}..remove('mediaType'))
        .where((a) => a.isPlayable)
        .toList();
    return [...own, ...attached.where((a) => own.every((o) => o.url != a.url))];
  }

  bool get isPlayable =>
      mediaType.startsWith('video/') || mediaType.startsWith('audio/');

  /// Web pages attached to a post, such as the link of a post of Lemmy.
  static List<String> linkedPages(dynamic raw) => [
        for (final it in raw is List ? raw : [raw])
          if (it is Map && it['type'] == 'Link')
            if (_string(it['href']) case final href?) href,
      ];

  static List<NoteAttachment> parseList(dynamic raw) {
    final items = raw is List
        ? raw
        : (raw is Map || raw is String)
            ? [raw]
            : const [];
    final out = <NoteAttachment>[];
    for (final it in items) {
      if (it is String) {
        final s = it.trim();
        if (s.isNotEmpty) out.add(NoteAttachment(url: s, mediaType: ''));
        continue;
      }
      if (it is! Map) continue;
      final m = it.cast<String, dynamic>();
      final (:url, :type, :link) = _mediaLink(m['url']);
      final ownType = _mediaType(_string(m['mediaType']) ?? '');
      if (url.isEmpty || ownType == 'text/html') continue;
      final page = [
        for (final it in m['url'] is List ? m['url'] as List : const [])
          if (it is Map && it['mediaType'] == 'text/html')
            if (_string(it['href']) case final href?) href,
      ].firstOrNull;
      out.add(NoteAttachment(
        url: url,
        mediaType: ownType.isEmpty ? type : ownType,
        width: _int(m['width']) ?? _int(link['width']),
        height: _int(m['height']) ?? _int(link['height']),
        blurhash: _string(m['blurhash']),
        description: _string(m['name']),
        previewUrl: _picture(m['icon']),
        pageUrl: page,
      ));
    }
    return out;
  }
}

class Note {
  Note({
    required this.id,
    required this.attributedTo,
    required this.contentHtml,
    required this.summary,
    required this.sensitive,
    required this.published,
    required this.inReplyTo,
    required this.attachments,
    required this.emojis,
    required this.hashtags,
    this.visualKind = '',
    this.expiresAt,
    this.liveReplay,
    this.quoteUrl = '',
    this.interaction = PostInteraction.open,
    this.poll,
    this.replyCount = 0,
    this.quoteCount = 0,
    this.viewCount,
  });

  final String id;
  final String attributedTo;
  final String contentHtml;
  final String summary;
  final bool sensitive;
  final String published;
  final String inReplyTo;
  final List<NoteAttachment> attachments;
  final List<NoteEmoji> emojis;
  final List<String> hashtags;
  final String visualKind;
  final DateTime? expiresAt;

  /// Set on a story segment that holds the recording of a live.
  final LiveReplayInfo? liveReplay;

  /// The post that this one quotes, or empty.
  final String quoteUrl;

  /// What the author lets others do with the post, and this account with it.
  final PostInteraction interaction;

  /// Set on a `Question`.
  final Poll? poll;

  /// Replies that this device can show under the post.
  final int replyCount;

  /// Posts quoting this one that reached this device.
  final int quoteCount;

  /// People who watched a reel, null while unknown.
  final int? viewCount;

  bool get isStory => visualKind == 'story';
  bool get isReel => visualKind == 'reel';

  /// Announcement of a live broadcast: shown in the stories tray, not as a post.
  bool get isLive => visualKind == 'live';
  bool get isExpired =>
      isStory && (expiresAt == null || !expiresAt!.isAfter(DateTime.now()));

  /// Stories, reels and lives have their own places and never enter a timeline.
  bool get isVisual => isStory || isReel || isLive;

  /// The Reels section shows a reel for a day; afterwards it only stays in the
  /// media gallery of its author's profile.
  bool get isRecentReel =>
      isReel &&
      (DateTime.tryParse(published)
              ?.add(const Duration(hours: 24))
              .isAfter(DateTime.now()) ??
          false);

  static List<String> parseHashtags(dynamic tags) {
    if (tags == null) return const [];
    final out = <String>[];
    void addTag(String value) {
      var tag = value.trim();
      if (tag.isEmpty) return;
      tag = tag.startsWith('#') ? tag.substring(1) : tag;
      if (tag.isEmpty) return;
      // A number alone is no hashtag (e.g. `#39` read from the `&#39;` of an
      // apostrophe, or `#1`): it needs at least one letter.
      if (!tag.contains(RegExp(r'\p{L}', unicode: true))) return;
      if (!out.contains(tag)) out.add(tag);
    }

    void parseTag(dynamic v) {
      if (v is String) {
        if (v.trim().startsWith('#')) addTag(v);
        return;
      }
      if (v is! Map) return;
      final m = v.cast<String, dynamic>();
      final type = (m['type'] as String?)?.trim() ?? '';
      final name = (m['name'] as String?)?.trim() ?? '';
      if (type == 'Hashtag' || name.startsWith('#')) {
        addTag(name);
      }
    }

    if (tags is List) {
      for (final t in tags) {
        parseTag(t);
      }
    } else {
      parseTag(tags);
    }
    return out;
  }

  static Note? tryParse(Map<String, dynamic> json) {
    if (!isPostType(json['type'])) return null;
    final type = (json['type'] as String).trim();
    final id = _text(json['id']);
    if (id.isEmpty) return null;
    final attributedTo = postAuthor(json['attributedTo']);
    // Everything but a note has a title, and a summary that is no warning.
    final titled = type != 'Note' && type != 'Question';
    final title = _text(json['name']);
    final attachments = NoteAttachment.ofPost(json);
    var content = _text(json['content']);
    if (content.isEmpty && !titled) content = title;
    if (content.isNotEmpty && json['mediaType'] == 'text/markdown') {
      content = MfmCodec.toHtml(_shortened(content));
    }
    if (content.isEmpty) {
      content = _contentFromMap(json['contentMap']);
    }
    if (content.isEmpty) {
      final src = json['source'];
      if (src is Map) {
        final srcMap = src.cast<String, dynamic>();
        final srcContent = _text(srcMap['content']);
        if (srcContent.isNotEmpty) {
          final mediaType = _text(srcMap['mediaType']).toLowerCase();
          if (mediaType.contains('text/plain') && !_looksLikeHtml(srcContent)) {
            content = _htmlFromPlain(srcContent);
          } else {
            content = srcContent;
          }
        }
      }
    }
    if (content.isNotEmpty && !_looksLikeHtml(content)) {
      if (MfmCodec.hasMarkers(content)) {
        content = MfmCodec.toHtml(content);
      } else {
        content = _htmlFromPlain(content);
      }
    }
    if (titled && title.isNotEmpty) {
      content = '<p><strong>${_escapeHtml(title)}</strong></p>$content';
    }
    for (final page in NoteAttachment.linkedPages(json['attachment'])) {
      final url = _escapeHtml(page);
      if (!content.contains(url)) {
        content = '$content<p><a href="$url">$url</a></p>';
      }
    }
    final quoteUrl = _quoteUrl(json);
    // The quoted post is shown under the text: the line that names it for the
    // servers that show no quotes would say it twice.
    if (quoteUrl.isNotEmpty) content = content.replaceAll(_quoteFallback, '');
    final contentHtml = _normalizeHtmlEntities(content);
    var summary = _text(json['summary']);
    if (summary.isEmpty) {
      summary = _contentFromMap(json['summaryMap']);
    }
    final sensitive = json['sensitive'] is bool
        ? json['sensitive'] as bool
        : !titled && summary.isNotEmpty;
    if (titled && !sensitive) summary = '';
    final summaryHtml = _normalizeHtmlEntities(summary);
    final published = _text(json['published']);
    final inReplyTo = postAuthor(json['inReplyTo']);
    final emojis = NoteEmoji.parseList(json['tag']);
    final hashtags = parseHashtags(json['tag']);
    return Note(
      id: id,
      attributedTo: attributedTo,
      contentHtml: contentHtml,
      summary: summaryHtml,
      sensitive: sensitive,
      published: published,
      inReplyTo: inReplyTo,
      attachments: attachments,
      emojis: emojis,
      hashtags: hashtags,
      visualKind: json['fedi3MediaKind'] is String
          ? json['fedi3MediaKind'] as String
          : '',
      expiresAt: DateTime.tryParse(json['expiresAt']?.toString() ?? ''),
      liveReplay: LiveReplayInfo.tryParse(json['fedi3LiveReplay']),
      quoteUrl: quoteUrl,
      interaction: PostInteraction.parse(json['fedi3Interaction']),
      poll: Poll.tryParse(json),
      replyCount: switch (json['fedi3ReplyCount']) {
        final int count => count,
        _ => 0,
      },
      quoteCount: switch (json['fedi3QuoteCount']) {
        final int count => count,
        _ => 0,
      },
      viewCount: switch (json['fedi3ViewCount']) {
        final int count => count,
        _ => null,
      },
    );
  }
}

/// Mastodon, Misskey and Fedi3 end a quote with `RE: <address>` in an element
/// of class `quote-inline`, for who cannot show the quoted post.
final _quoteFallback = RegExp(
    r'<(p|span)\b[^>]*\bclass="[^"]*\bquote-inline\b[^"]*"[^>]*>.*?</\1>',
    dotAll: true);

/// [html] without the `RE: <address>` line of a quote, which is there for who
/// cannot show the quoted post.
String withoutQuoteLine(String html) => html.replaceAll(_quoteFallback, '');

/// The post a post quotes: each family of servers has its own name for it.
String _quoteUrl(Map<String, dynamic> json) {
  for (final key in const ['quote', 'quoteUrl', 'quoteUri', '_misskey_quote']) {
    final url = _text(json[key]);
    if (url.startsWith('https://') || url.startsWith('http://')) return url;
  }
  return '';
}

/// Whether [activity] publishes a post that quotes one of [username] on this
/// device's address, and is not a reply to it.
bool quotesPostOf(Map<String, dynamic> activity, String username) {
  final object = activity['object'];
  if (object is! Map || activity['type'] != 'Create' || username.isEmpty) {
    return false;
  }
  final note = Note.tryParse(object.cast<String, dynamic>());
  return note != null &&
      note.inReplyTo.isEmpty &&
      note.quoteUrl.contains('/users/$username/objects/');
}

String _normalizeHtmlEntities(String input) {
  var out = input;
  if (!out.contains('&')) return out;
  // Escaped twice by the server of the author. `&amp;lt;` and the like stay:
  // they are how a post shows a piece of HTML.
  out = out.replaceAllMapped(
      RegExp(r'&amp;(#\d+|#[xX][0-9a-fA-F]+|(?!(?:amp|lt|gt);)[a-zA-Z]\w*);'),
      (m) => '&${m[1]};');
  out = out.replaceAll('&#39;', '\'');
  out = out.replaceAll('&#039;', '\'');
  out = out.replaceAll('&apos;', '\'');
  out = out.replaceAll('&#34;', '"');
  out = out.replaceAll('&quot;', '"');
  return out;
}

bool _looksLikeHtml(String input) {
  final v = input.trim();
  if (v.isEmpty) return false;
  return v.contains('<') && v.contains('>');
}

String _htmlFromPlain(String input) {
  final b = StringBuffer();
  for (final ch in input.split('')) {
    switch (ch) {
      case '&':
        b.write('&amp;');
        break;
      case '<':
        b.write('&lt;');
        break;
      case '>':
        b.write('&gt;');
        break;
      case '"':
        b.write('&quot;');
        break;
      case '\'':
        b.write('&#39;');
        break;
      case '\n':
        b.write('<br>');
        break;
      default:
        b.write(ch);
    }
  }
  // Make the bare addresses and hashtags of a plain post clickable too.
  return '<p>${MfmCodec.autolink(b.toString())}</p>';
}

String _contentFromMap(dynamic map) {
  if (map is! Map) return '';
  final m = map.cast<String, dynamic>();
  const prefs = ['en', 'it', 'und'];
  for (final k in prefs) {
    final v = m[k];
    if (v is String && v.trim().isNotEmpty) return v.trim();
  }
  for (final entry in m.entries) {
    if (entry.value is String && (entry.value as String).trim().isNotEmpty) {
      return (entry.value as String).trim();
    }
  }
  return '';
}

class TimelineItem {
  TimelineItem({
    required this.activityId,
    required this.activityType,
    required this.actor,
    required this.note,
    required this.boostedBy,
    this.alsoBoostedBy = 0,
    required this.inReplyToPreview,
    required this.quotePreview,
    this.reactionCounts = const [],
    this.activity,
  });

  /// An activity that carries no post the app can read, to show it as it is.
  factory TimelineItem.empty(Map<String, dynamic> activity) => TimelineItem(
        activityId: _text(activity['id']),
        activityType: _text(activity['type']),
        actor: _text(activity['actor']),
        note: Note(
          id: '',
          attributedTo: '',
          contentHtml: '',
          summary: '',
          sensitive: false,
          published: '',
          inReplyTo: '',
          attachments: const [],
          emojis: const [],
          hashtags: const [],
        ),
        boostedBy: '',
        inReplyToPreview: null,
        quotePreview: null,
      );

  final String activityId;
  final String activityType;
  final String actor;
  final Note note;
  final String boostedBy;

  /// How many other accounts boosted the post: their boosts are not repeated.
  final int alsoBoostedBy;
  final Map<String, dynamic>? inReplyToPreview;
  final Map<String, dynamic>? quotePreview;

  /// People per reaction, as the core counts them: `{type, content, count,
  /// icon}`.
  final List<dynamic> reactionCounts;

  /// What the post was read from.
  final Map<String, dynamic>? activity;

  static TimelineItem? tryFromActivity(Map<String, dynamic> activity) {
    final activityId = _text(activity['id']);
    final activityType = _text(activity['type']);
    final actor = postAuthor(activity['actor']);

    final rawObj = activity['object'];
    Map<String, dynamic>? obj;
    if (rawObj is Map) obj = rawObj.cast<String, dynamic>();
    if (rawObj is String) return null;

    Map<String, dynamic>? noteJson;
    var effectiveType = activityType;
    if (activityType == 'Create') {
      final inner = obj?['object'];
      if (inner is Map) {
        noteJson = inner.cast<String, dynamic>();
      } else if (isPostType(obj?['type'])) {
        noteJson = obj;
      }
    } else if (activityType == 'Update') {
      if (isPostType(obj?['type'])) {
        noteJson = obj;
      } else if (obj?['object'] is Map) {
        noteJson = (obj!['object'] as Map).cast<String, dynamic>();
      }
    } else if (activityType == 'Announce') {
      if (isPostType(obj?['type'])) {
        noteJson = obj;
      } else if (obj?['object'] is Map) {
        noteJson = (obj!['object'] as Map).cast<String, dynamic>();
      } else {
        return null;
      }
    } else if (isPostType(activityType)) {
      noteJson = activity;
      effectiveType = 'Create';
    } else if (activityType.isEmpty && activity['content'] != null) {
      noteJson = activity;
      effectiveType = 'Create';
    } else {
      return null;
    }

    final note = noteJson == null ? null : Note.tryParse(noteJson);
    if (note == null) return null;

    final boostedBy = effectiveType == 'Announce' ? actor : '';
    final effectiveActor =
        actor.isNotEmpty ? actor : postAuthor(noteJson?['attributedTo']);
    // The core writes the post answered and the post quoted on the post itself.
    Map<String, dynamic>? attached(String field) =>
        switch (noteJson?[field] ?? activity[field]) {
          final Map post => post.cast<String, dynamic>(),
          _ => null,
        };
    final inReplyToPreview = attached('fedi3InReplyToObject');
    final quotePreview = attached('fedi3QuoteObject');

    return TimelineItem(
      activityId: activityId.isNotEmpty ? activityId : _text(noteJson?['id']),
      activityType: effectiveType.isNotEmpty ? effectiveType : activityType,
      actor: effectiveActor,
      note: note,
      boostedBy: boostedBy,
      alsoBoostedBy: switch (activity['fedi3BoostedBy']) {
        final List others when boostedBy.isNotEmpty => others.length,
        _ => 0,
      },
      inReplyToPreview: inReplyToPreview,
      quotePreview: quotePreview,
      reactionCounts: switch (
          activity['fedi3ReactionCounts'] ?? noteJson?['fedi3ReactionCounts']) {
        final List counts => counts,
        _ => const [],
      },
      activity: activity,
    );
  }
}

/// Objects shown as posts: videos of PeerTube, tracks of Funkwhale, threads of
/// Lemmy and events of Mobilizon arrive as they are, not as notes.
const postTypes = {
  'Note',
  'Article',
  'Question',
  'Page',
  'Video',
  'Audio',
  'Image',
  'Event',
};

bool isPostType(Object? type) =>
    type is String && postTypes.contains(type.trim());

String _text(Object? value) => value is String ? value.trim() : '';

/// Who wrote a post. Videos of PeerTube name the account and its channel.
String postAuthor(Object? value) {
  String id(Object? v) => switch (v) {
        String() => v.trim(),
        {'id': String id} => id.trim(),
        _ => '',
      };
  if (value is! List) return id(value);
  final person =
      value.where((v) => v is Map && v['type'] == 'Person').firstOrNull;
  return id(person ?? value.firstOrNull);
}

/// The start of a long description: the whole of it is on the page of the video.
String _shortened(String text) {
  const limit = 600;
  if (text.length <= limit) return text;
  final cut = text.lastIndexOf(RegExp(r'\s'), limit);
  return '${text.substring(0, cut > limit ~/ 2 ? cut : limit).trimRight()}…';
}

String _escapeHtml(String text) => text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
