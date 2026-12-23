import 'dart:convert';
import 'dart:io';

import 'package:fedi3/model/note_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('attachments accept a single object and URL link alternatives', () {
    final parsed = NoteAttachment.parseList({
      'type': 'Document',
      'mediaType': 'image/jpeg',
      'url': [
        {'type': 'Link', 'href': 'https://remote.test/photo.jpg'}
      ],
    });
    expect(parsed, hasLength(1));
    expect(parsed.single.url, 'https://remote.test/photo.jpg');
    expect(parsed.single.mediaType, 'image/jpeg');
    expect(NoteAttachment.parseList(null), isEmpty);
  });

  test('the media wins over the web page among the links of a video', () {
    final parsed = NoteAttachment.parseList({
      'type': 'Video',
      'url': [
        {
          'type': 'Link',
          'mediaType': 'text/html',
          'href': 'https://v.test/w/1'
        },
        {'type': 'Link', 'mediaType': 'video/mp4', 'href': 'https://v.test/1'},
      ],
    });
    expect(parsed.single.url, 'https://v.test/1');
    expect(parsed.single.mediaType, 'video/mp4');
  });

  group('posts that are not notes', () {
    final peertube = jsonDecode(
            File('test/fixtures/peertube_videos.json').readAsStringSync())
        as Map<String, dynamic>;
    Note? announced(Object? object) => TimelineItem.tryFromActivity({
          'id': 'https://v.test/announces/1',
          'type': 'Announce',
          'actor': 'https://v.test/video-channels/news',
          'object': object,
        })?.note;

    test('a video of PeerTube has its title, author, picture and file', () {
      final note = announced(peertube['files'])!;
      expect(note.attributedTo, contains('/accounts/'));
      expect(note.contentHtml, startsWith('<p><strong>'));
      expect(note.sensitive, isFalse);
      final video = note.attachments.single;
      expect(video.url, endsWith('-480.mp4'));
      expect(video.mediaType, 'video/mp4');
      expect(video.aspectRatio, closeTo(4 / 3, 0.01));
      expect(video.previewUrl, contains('/thumbnails/'));
      expect(video.pageUrl, contains('/w/'));
    });

    test('a video without whole files uses the playlist, not its pieces', () {
      final video = announced(peertube['hls'])!.attachments.single;
      expect(video.url, endsWith('-master.m3u8'));
      expect(video.mediaType, startsWith('video/'));
    });

    test('a file with only the sound is not the video', () {
      final video = NoteAttachment.ofPost({
        'type': 'Video',
        'url': [
          {'mediaType': 'video/mp4', 'href': 'https://v.test/0', 'height': 0},
          {'mediaType': 'application/x-mpegURL', 'href': 'https://v.test/m'},
        ],
      }).single;
      expect(video.url, 'https://v.test/m');
    });

    test('the file chosen is the largest within 720 lines', () {
      String chosen(List<int> heights) => NoteAttachment.ofPost({
            'type': 'Video',
            'url': [
              for (final h in heights)
                {
                  'type': 'Link',
                  'mediaType': 'video/mp4',
                  'href': 'https://v.test/$h.mp4',
                  'height': h,
                },
            ],
          }).single.url;
      expect(chosen([2160, 1080, 720, 480]), 'https://v.test/720.mp4');
      expect(chosen([240, 480, 1080]), 'https://v.test/480.mp4');
      expect(chosen([2160, 1080]), 'https://v.test/1080.mp4');
    });

    test('a track, a thread and an event', () {
      final track = Note.tryParse({
        'type': 'Audio',
        'id': 'https://m.test/1',
        'attributedTo': 'https://m.test/a',
        'name': 'Song <1>',
        'url': [
          {
            'mediaType': 'text/html',
            'href': 'https://m.test/p',
            'type': 'Link'
          },
          {
            'mediaType': 'audio/mpeg',
            'href': 'https://m.test/f',
            'type': 'Link'
          },
        ],
      })!;
      expect(track.attachments.single.url, 'https://m.test/f');
      expect(track.contentHtml, contains('Song &lt;1&gt;'));

      final thread = Note.tryParse({
        'type': 'Page',
        'id': 'https://l.test/post/1',
        'attributedTo': 'https://l.test/u/a',
        'name': 'A video',
        'attachment': [
          {'type': 'Link', 'href': 'https://youtu.be/x', 'mediaType': null}
        ],
      })!;
      expect(thread.attachments, isEmpty);
      expect(thread.contentHtml, contains('href="https://youtu.be/x"'));

      final event = Note.tryParse({
        'type': 'Event',
        'id': 'https://e.test/1',
        'attributedTo': 'https://e.test/@a',
        'name': 'Party',
        'summary': 'Come',
        'content': '<p>Come</p>',
      })!;
      expect(event.sensitive, isFalse);
      expect(event.summary, isEmpty);
    });
  });
}
