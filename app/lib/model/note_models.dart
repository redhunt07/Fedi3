/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../utils/mfm_codec.dart';
import 'live_replay.dart';

class NoteEmoji {
  NoteEmoji({required this.name, required this.iconUrl});

  final String name;
  final String iconUrl;

  static List<NoteEmoji> parseList(dynamic tags) {
    if (tags is! List) return const [];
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
  });

  final String url;
  final String mediaType;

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
      };

  /// Width / height when both are known and positive.
  double? get aspectRatio {
    final w = width, h = height;
    if (w == null || h == null || w <= 0 || h <= 0) return null;
    return w / h;
  }

  /// Address and type of an ActivityPub `url`: a string, a `Link` or a list of
  /// them. Video servers put the web page next to the files, so a link that
  /// says it is a media wins over one that does not.
  static (String, String) _mediaLink(dynamic url) {
    var best = ('', '');
    for (final link in url is List ? url : [url]) {
      final (href, type) = switch (link) {
        String() => (link.trim(), ''),
        {'href': String href} => (
            href.trim(),
            (link['mediaType'] as Object?)?.toString().trim() ?? ''
          ),
        _ => ('', ''),
      };
      if (href.isEmpty) continue;
      if (RegExp(r'^(image|video|audio)/').hasMatch(type)) return (href, type);
      if (best.$1.isEmpty) best = (href, type);
    }
    return best;
  }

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
      final (url, linkType) = _mediaLink(m['url']);
      final ownType = (m['mediaType'] as String?)?.trim() ?? '';
      final mt = ownType.isEmpty ? linkType : ownType;
      int? dim(Object? v) => v is num
          ? v.toInt()
          : v is String
              ? int.tryParse(v)
              : null;
      String? text(Object? v) {
        final t = v is String ? v.trim() : '';
        return t.isEmpty ? null : t;
      }

      if (url.isNotEmpty) {
        out.add(NoteAttachment(
          url: url,
          mediaType: mt,
          width: dim(m['width']),
          height: dim(m['height']),
          blurhash: text(m['blurhash']),
          description: text(m['name']),
        ));
      }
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
    final type = (json['type'] as String?)?.trim() ?? '';
    if (type != 'Note' && type != 'Article' && type != 'Question') return null;
    final id = (json['id'] as String?)?.trim() ?? '';
    if (id.isEmpty) return null;
    final attributedTo = (json['attributedTo'] as String?)?.trim() ?? '';
    var content = (json['content'] as String?)?.trim() ??
        (json['name'] as String?)?.trim() ??
        '';
    if (content.isEmpty) {
      content = _contentFromMap(json['contentMap']);
    }
    if (content.isEmpty) {
      final src = json['source'];
      if (src is Map) {
        final srcMap = src.cast<String, dynamic>();
        final srcContent = (srcMap['content'] as String?)?.trim() ?? '';
        if (srcContent.isNotEmpty) {
          final mediaType =
              (srcMap['mediaType'] as String?)?.toLowerCase().trim() ?? '';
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
    final contentHtml = _normalizeHtmlEntities(content);
    var summary = (json['summary'] as String?)?.trim() ?? '';
    if (summary.isEmpty) {
      summary = _contentFromMap(json['summaryMap']);
    }
    final summaryHtml = _normalizeHtmlEntities(summary);
    final sensitive = (json['sensitive'] as bool?) ?? summary.isNotEmpty;
    final published = (json['published'] as String?)?.trim() ?? '';
    final inReplyTo = (json['inReplyTo'] as String?)?.trim() ?? '';
    final attachments = NoteAttachment.parseList(json['attachment']);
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
    );
  }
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
  return '<p>${b.toString()}</p>';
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
    required this.inReplyToPreview,
    required this.quotePreview,
  });

  final String activityId;
  final String activityType;
  final String actor;
  final Note note;
  final String boostedBy;
  final Map<String, dynamic>? inReplyToPreview;
  final Map<String, dynamic>? quotePreview;

  static TimelineItem? tryFromActivity(Map<String, dynamic> activity) {
    final activityId = (activity['id'] as String?)?.trim() ?? '';
    final activityType = (activity['type'] as String?)?.trim() ?? '';
    final actor = (activity['actor'] as String?)?.trim() ?? '';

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
      } else if (_isNoteLikeType(obj?['type'])) {
        noteJson = obj;
      }
    } else if (activityType == 'Update') {
      if (_isNoteLikeType(obj?['type'])) {
        noteJson = obj;
      } else if (obj?['object'] is Map) {
        noteJson = (obj!['object'] as Map).cast<String, dynamic>();
      }
    } else if (activityType == 'Announce') {
      if (_isNoteLikeType(obj?['type'])) {
        noteJson = obj;
      } else if (obj?['object'] is Map) {
        noteJson = (obj!['object'] as Map).cast<String, dynamic>();
      } else {
        return null;
      }
    } else if (activityType == 'Note' ||
        activityType == 'Article' ||
        activityType == 'Question') {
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
    final effectiveActor = actor.isNotEmpty
        ? actor
        : (noteJson?['attributedTo'] as String?)?.trim() ?? '';
    final inReplyToPreview = activity['fedi3InReplyToObject'] is Map
        ? (activity['fedi3InReplyToObject'] as Map).cast<String, dynamic>()
        : null;
    final quotePreview = activity['fedi3QuoteObject'] is Map
        ? (activity['fedi3QuoteObject'] as Map).cast<String, dynamic>()
        : null;

    return TimelineItem(
      activityId: activityId.isNotEmpty
          ? activityId
          : (noteJson?['id'] as String?)?.trim() ?? '',
      activityType: effectiveType.isNotEmpty ? effectiveType : activityType,
      actor: effectiveActor,
      note: note,
      boostedBy: boostedBy,
      inReplyToPreview: inReplyToPreview,
      quotePreview: quotePreview,
    );
  }
}

bool _isNoteLikeType(dynamic value) {
  final ty = value is String ? value.trim() : '';
  return ty == 'Note' || ty == 'Article' || ty == 'Question';
}
