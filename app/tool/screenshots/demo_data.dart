/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/model/core_config.dart';

const _home = 'https://relay.fedi3.example';
const _self = '$_home/users/nina';

class _Person {
  const _Person(this.user, this.name, this.host, this.bio,
      {this.fedi3 = false});

  final String user;
  final String name;
  final String host;
  final String bio;
  final bool fedi3;

  String get url => 'https://$host/users/$user';
}

const _people = [
  _Person('nina', 'Nina Serra', 'relay.fedi3.example',
      'Product designer. Mountains, maps and open protocols.',
      fedi3: true),
  _Person('marco', 'Marco Rinaldi', 'relay.fedi3.example',
      'Rust by day, espresso by night.',
      fedi3: true),
  _Person('yuki', 'Yuki Tanaka', 'misskey.example',
      'Night photography and long walks.'),
  _Person('sam', 'Sam Okafor', 'mastodon.example',
      'Community radio, bikes and civic tech.'),
  _Person('elif', 'Elif Kaya', 'mastodon.example', 'Forest ecologist.'),
  _Person('theo', 'Theo Lindqvist', 'north.fedi3.example',
      'I run a small relay for friends.',
      fedi3: true),
];

_Person _person(String user) => _people.firstWhere((p) => p.user == user);

/// Followed sites of the news reader: name and folder.
const _newsFeeds = [
  ('The Ridge Journal', 'Mountains'),
  ('Open Web Weekly', 'Technology'),
  ('City on Two Wheels', ''),
];

/// Articles: feed, title, first lines, picture and age in minutes.
const _news = [
  (
    0,
    'First snow on the ridge: what changes on the high paths',
    'The shelters stay open until the weekend. Bring crampons above 1800 metres and start early.',
    'dawn.jpg',
    18
  ),
  (
    1,
    'Why small servers keep the web healthy',
    'Three people who run a community server for their town explain what it costs and what it gives back.',
    'city.jpg',
    64
  ),
  (
    2,
    'Ten kilometres of new bike lanes along the river',
    'The first stretch opens in spring, with a bridge for bikes and pedestrians near the old mill.',
    'lake.jpg',
    150
  ),
  (
    0,
    'A forest that grew back by itself',
    'Forty years after the fire, researchers walked the same path again and counted the trees.',
    'forest.jpg',
    320
  ),
  (
    1,
    'A feed is still the best way to follow a site',
    'No account, no ranking: the site publishes, your reader collects.',
    'coffee.jpg',
    540
  ),
];

Map<String, dynamic> _newsItem(int index) {
  final (feed, title, summary, picture, minutes) = _news[index];
  return {
    'id': 'news-$index',
    'feed_url': 'https://news$feed.example/feed.xml',
    'feed_title': _newsFeeds[feed].$1,
    'title': title,
    'link': 'https://news$feed.example/$index',
    'author': '',
    'summary': summary,
    'image_url': '$_home/media/$picture',
    'published_ms': DateTime.now()
        .subtract(Duration(minutes: minutes))
        .millisecondsSinceEpoch,
    'read': index == 3,
    'saved': index == 1,
    'content_html': '<p>$summary</p>',
  };
}

CoreConfig demoConfig() => CoreConfig(
      username: 'nina',
      domain: 'relay.fedi3.example',
      publicBaseUrl: _home,
      relayWs: 'wss://relay.fedi3.example',
      relayToken: 'demo-relay-token-0000000000000000',
      bind: '127.0.0.1:8788',
      internalToken: 'demo-internal-token-00000000000',
      p2pEnable: true,
      apRelays: const [],
      displayName: 'Nina Serra',
      summary: _people.first.bio,
      iconUrl: 'https://relay.fedi3.example/media/avatar_nina.jpg',
      iconMediaType: 'image/jpeg',
      imageUrl: 'https://relay.fedi3.example/media/banner.jpg',
      imageMediaType: 'image/jpeg',
      profileFields: const [],
      manuallyApprovesFollowers: false,
      blockedDomains: const [],
      blockedActors: const [],
    );

Map<String, dynamic> _actor(_Person p) => {
      'type': 'Person',
      'id': p.url,
      'preferredUsername': p.user,
      'name': p.name,
      'summary': '<p>${p.bio}</p>',
      'icon': {
        'type': 'Image',
        'url': 'https://${p.host}/media/avatar_${p.user}.jpg',
      },
      'image': {'type': 'Image', 'url': 'https://${p.host}/media/banner.jpg'},
      'inbox': '${p.url}/inbox',
      'outbox': '${p.url}/outbox',
      'followers': '${p.url}/followers',
      'following': '${p.url}/following',
      'url': p.url,
      if (p.fedi3) 'endpoints': {'fedi3PeerId': '12D3KooWDemo${p.user}'},
      'attachment': [
        if (p.user == 'nina') ...[
          {
            'type': 'PropertyValue',
            'name': 'Website',
            'value': 'https://nina.example',
          },
          {'type': 'PropertyValue', 'name': 'Based in', 'value': 'Bologna'},
        ],
      ],
    };

DateTime _ago(Duration age) => DateTime.now().toUtc().subtract(age);

Map<String, dynamic> _post(
  String user,
  String id,
  Duration age,
  String html, {
  String? image,
  int width = 1200,
  int height = 800,
  String? kind,
}) {
  final p = _person(user);
  final at = _ago(age);
  final note = '${p.url}/notes/$id';
  return {
    'id': '$note/create',
    'type': 'Create',
    'actor': p.url,
    'published': at.toIso8601String(),
    'to': ['https://www.w3.org/ns/activitystreams#Public'],
    'object': {
      'id': note,
      'type': 'Note',
      'attributedTo': p.url,
      'content': html,
      'published': at.toIso8601String(),
      'to': ['https://www.w3.org/ns/activitystreams#Public'],
      if (kind != null) 'fedi3MediaKind': kind,
      if (kind == 'story')
        'expiresAt': at.add(const Duration(days: 1)).toIso8601String(),
      if (image != null)
        'attachment': [
          {
            'type': 'Image',
            'mediaType': 'image/jpeg',
            'url': 'https://${p.host}/media/$image.jpg',
            'width': width,
            'height': height,
          },
        ],
    },
  };
}

/// [post] with the numbers that its server gives.
Map<String, dynamic> _counted(Map<String, dynamic> post,
    {int likes = 0,
    int boosts = 0,
    int replies = 0,
    Map<String, int> emoji = const {}}) {
  final object = post['object'] as Map<String, dynamic>;
  if (replies > 0) object['fedi3ReplyCount'] = replies;
  object['fedi3ReactionCounts'] = [
    if (likes > 0) {'type': 'Like', 'count': likes},
    if (boosts > 0) {'type': 'Announce', 'count': boosts},
    for (final MapEntry(:key, :value) in emoji.entries)
      {'type': 'EmojiReact', 'content': key, 'count': value},
  ];
  return post;
}

/// [reply] as an answer to [parent], the way the core hands it to the app:
/// with the post it answers and with how many replies it has itself.
Map<String, dynamic> _answer(
    Map<String, dynamic> reply, Map<String, dynamic> parent,
    {int replies = 0}) {
  final object = reply['object'] as Map<String, dynamic>;
  final answered = parent['object'] as Map<String, dynamic>;
  object['inReplyTo'] = answered['id'];
  object['fedi3InReplyToObject'] = answered;
  if (replies > 0) object['fedi3ReplyCount'] = replies;
  return reply;
}

Map<String, dynamic> _relayPost() => _counted(
    _post('theo', 'relay', const Duration(hours: 5),
        '<p>Our little relay has been up for 90 days. Say hi if you use it!</p>'),
    likes: 41,
    boosts: 12,
    replies: 7,
    emoji: const {'🎉': 9, '❤️': 6, '🚀': 2});

Map<String, dynamic> _relayFirstReply() => _answer(
    _counted(
        _post('marco', 'hi', const Duration(hours: 4),
            '<p>Hi from the hills! Moved here last month and never looked back.</p>'),
        likes: 8,
        emoji: const {'👋': 4}),
    _relayPost(),
    replies: 2);

Map<String, dynamic> _relayWelcome() => _answer(
    _counted(
        _post('theo', 'welcome', const Duration(hours: 3, minutes: 40),
            '<p>Welcome! How was the move, anything we should make easier?</p>'),
        likes: 2),
    _relayFirstReply(),
    replies: 1);

/// The replies that the device holds, by the post they answer.
List<Map<String, dynamic>> _repliesTo(String note) {
  final relay = _relayPost();
  final first = _relayFirstReply();
  final second = _relayWelcome();
  if (note == relay['object']['id']) {
    return [
      first,
      _answer(
          _counted(
              _post('sam', 'radio-hi', const Duration(hours: 2),
                  '<p>We talked about your relay on the radio last night. People loved it.</p>'),
              likes: 5,
              boosts: 1),
          relay),
      _answer(
          _post('yuki', 'thanks', const Duration(minutes: 50),
              '<p>90 days without a single lost message. Thank you!</p>'),
          relay),
    ];
  }
  if (note == first['object']['id']) {
    return [
      second,
      _answer(
          _post('elif', 'same', const Duration(hours: 3),
              '<p>Same here, the QR code did everything.</p>'),
          first),
    ];
  }
  if (note == second['object']['id']) {
    return [
      _answer(
          _counted(
              _post('marco', 'easy', const Duration(hours: 3, minutes: 20),
                  '<p>Honestly nothing. Ten minutes, coffee included.</p>'),
              likes: 3,
              emoji: const {'☕': 2}),
          second),
    ];
  }
  return const [];
}

/// A poll that is still open, as Mastodon and Fedi3 send it.
Map<String, dynamic> _pollPost() {
  final post = _post('elif', 'poll', const Duration(minutes: 35),
      '<p>Where should the spring walk go this year?</p>');
  final object = post['object'] as Map<String, dynamic>;
  Map<String, dynamic> option(String name, int votes) => {
        'type': 'Note',
        'name': name,
        'replies': {'type': 'Collection', 'totalItems': votes},
      };
  object['type'] = 'Question';
  object['oneOf'] = [
    option('The ridge above the lake', 18),
    option('The old mill valley', 11),
    option('The coast path', 6),
  ];
  object['votersCount'] = 35;
  object['endTime'] =
      DateTime.now().toUtc().add(const Duration(days: 2)).toIso8601String();
  object['fedi3PollVotes'] = ['The ridge above the lake'];
  return post;
}

/// A post that quotes another one, with the quoted post attached by the core.
Map<String, dynamic> _quotePost() {
  final quoted = _post('theo', 'uptime', const Duration(hours: 6),
      '<p>Ninety days of uptime on a relay that fits in a shoebox.</p>');
  final post = _post('sam', 'quote', const Duration(minutes: 48),
      '<p>This is what owning your corner of the network looks like.</p>');
  final object = post['object'] as Map<String, dynamic>;
  object['quoteUrl'] = quoted['object']['id'];
  object['fedi3QuoteObject'] = quoted['object'];
  return post;
}

/// Two photos in one post.
Map<String, dynamic> _photosPost() {
  final post = _post('yuki', 'photos', const Duration(hours: 4),
      '<p>Two of my favourite places: the city at night and the forest.</p>',
      image: 'city');
  final object = post['object'] as Map<String, dynamic>;
  final city = (object['attachment'] as List).first as Map<String, Object>;
  object['attachment'] = [
    city,
    {...city, 'url': 'https://misskey.example/media/forest.jpg'},
  ];
  return post;
}

List<Map<String, dynamic>> _feed() => [
      _post('yuki', 'lake', const Duration(minutes: 6),
          '<p>Moonrise over the lake tonight. No wind, no phone signal, perfect.</p>',
          image: 'lake'),
      _post('marco', 'latency', const Duration(minutes: 24),
          '<p>Moved my account to a new laptop with one QR code. Posts, chats and keys were all there before the coffee was ready.</p>'),
      _pollPost(),
      _quotePost(),
      _post('sam', 'radio', const Duration(hours: 1),
          '<p>Tonight on community radio: who owns the places where we talk? Join us at 21:00.</p>',
          image: 'city'),
      _post('elif', 'forest', const Duration(hours: 3),
          '<p>Third year of the regrowth survey. The young pines are winning.</p>',
          image: 'forest', width: 800, height: 1200),
      _photosPost(),
      _relayFirstReply(),
      _relayPost(),
    ];

List<Map<String, dynamic>> _ownPosts() => [
      _post('nina', 'dawn', const Duration(hours: 2),
          '<p>Woke up at five for this. Worth every minute.</p>',
          image: 'dawn'),
      _post('nina', 'maps', const Duration(days: 1),
          '<p>Paper maps never run out of battery.</p>'),
    ];

List<Map<String, dynamic>> _stories() => [
      _post('elif', 's1', const Duration(minutes: 40), '',
          image: 'forest', width: 800, height: 1200, kind: 'story'),
      _post('yuki', 's2', const Duration(hours: 1), '',
          image: 'lake', kind: 'story'),
      _post('sam', 's3', const Duration(hours: 2), '',
          image: 'city', kind: 'story'),
      _post('marco', 's4', const Duration(hours: 4), '',
          image: 'coffee', kind: 'story'),
      _post('theo', 's5', const Duration(hours: 6), '',
          image: 'dawn', kind: 'story'),
    ];

List<Map<String, dynamic>> _notifications() {
  Map<String, dynamic> item(Duration age, Map<String, dynamic> activity) =>
      {'ts': _ago(age).millisecondsSinceEpoch, 'activity': activity};
  final own = _ownPosts().first['object'] as Map<String, dynamic>;
  return [
    item(const Duration(minutes: 4), {
      'id': 'https://misskey.example/likes/1',
      'type': 'Like',
      'actor': _person('yuki').url,
      'object': own,
    }),
    item(const Duration(minutes: 18), {
      'id': 'https://relay.fedi3.example/replies/1',
      'type': 'Create',
      'actor': _person('marco').url,
      'object': {
        'id': '${_person('marco').url}/notes/reply',
        'type': 'Note',
        'attributedTo': _person('marco').url,
        'inReplyTo': own['id'],
        'content': '<p>That light! Which trail is this?</p>',
        'published': _ago(const Duration(minutes: 18)).toIso8601String(),
      },
    }),
    item(const Duration(hours: 1), {
      'id': 'https://mastodon.example/follows/1',
      'type': 'Follow',
      'actor': _person('sam').url,
      'object': _self,
    }),
    item(const Duration(hours: 2), {
      'id': 'https://mastodon.example/boosts/1',
      'type': 'Announce',
      'actor': _person('elif').url,
      'object': own,
    }),
    item(const Duration(hours: 3), {
      'id': 'https://north.fedi3.example/likes/2',
      'type': 'Like',
      'actor': _person('theo').url,
      'object': own,
    }),
  ];
}

Map<String, dynamic> _thread(
  String id,
  Duration age,
  String preview, {
  String? user,
  String? title,
  String? sender,
  int unread = 0,
}) =>
    {
      'thread_id': id,
      'kind': user == null ? 'group' : 'dm',
      'title': title ?? user,
      'created_at_ms': _ago(const Duration(days: 40)).millisecondsSinceEpoch,
      'updated_at_ms': _ago(age).millisecondsSinceEpoch,
      'last_message_ms': _ago(age).millisecondsSinceEpoch,
      'last_message_preview': preview,
      'last_message_sender': _person(sender ?? user!).url,
      'unread': unread,
      if (user != null) 'peer_usernames': [user],
      if (user != null) 'peer_actors': [_person(user).url],
    };

List<Map<String, dynamic>> _crewMessages() {
  Map<String, dynamic> message(
          String id, String user, int minutes, Map<String, dynamic> body) =>
      {
        'message_id': id,
        'thread_id': 't-crew',
        'sender_actor': _person(user).url,
        'sender_device': 'demo',
        'created_at_ms':
            _ago(Duration(minutes: minutes)).millisecondsSinceEpoch,
        'deleted': false,
        'body_json': jsonEncode(body),
      };
  Map<String, dynamic> say(String text, {String? replyTo}) =>
      {'op': 'message', 'text': text, if (replyTo != null) 'reply_to': replyTo};
  return [
    message('c1', 'nina', 58, {'op': 'system', 'action': 'create_group'}),
    message('c2', 'nina', 57, {
      'op': 'system',
      'action': 'promote',
      'targets': [_person('marco').url],
    }),
    message('c3', 'marco', 52, say('Who comes up to the hut on Saturday?')),
    message('c4', 'theo', 49, say('Me! I have room for two in the car.')),
    message('c5', 'nina', 44, {
      'op': 'system',
      'action': 'add_member',
      'targets': [_person('elif').url],
    }),
    message('c6', 'nina', 40, say('Great, we only miss a tent.')),
    message('c7', 'elif', 35, say('I can bring the tent', replyTo: 'c6')),
  ];
}

List<Map<String, dynamic>> _messages() {
  Map<String, dynamic> message(
    String id,
    String user,
    Duration age,
    String text, {
    String? image,
  }) =>
      {
        'message_id': id,
        'thread_id': 't-marco',
        'sender_actor': _person(user).url,
        'sender_device': 'demo',
        'created_at_ms': _ago(age).millisecondsSinceEpoch,
        'deleted': false,
        'body_json': '{"op":"message","text":"$text"'
            '${image == null ? '' : ',"attachments":[{"id":"a","url":"https://relay.fedi3.example/media/$image.jpg","mediaType":"image/jpeg","name":"$image.jpg","width":1200,"height":800}]'}'
            '}',
      };
  return [
    message('m1', 'marco', const Duration(minutes: 31),
        'Morning! Still up for the ridge on Saturday?'),
    message('m2', 'nina', const Duration(minutes: 29),
        'Yes! I found a quieter path, look at this view'),
    message('m3', 'nina', const Duration(minutes: 28), '', image: 'dawn'),
    message('m4', 'marco', const Duration(minutes: 22),
        'Wow. Ok, I am bringing the good coffee.'),
    message('m5', 'nina', const Duration(minutes: 20),
        'Deal. I will share the map here, it stays between us.'),
    message('m6', 'marco', const Duration(minutes: 2),
        'Perfect. Meet at 7 by the station?'),
  ];
}

/// Answer of the demo network, or null for an unknown resource.
const _garden = 'urn:fedi3:community:garden';

Map<String, dynamic> _privatePost(
  String id,
  String user,
  String html,
  Duration age, {
  bool community = false,
  String? replyTo,
  int replies = 0,
  int likes = 0,
}) =>
    {
      'id': 'urn:fedi3:post:$id',
      'thread_id': community ? _garden : 'urn:fedi3:friends:demo',
      'audience': community ? 'community' : 'friends',
      'thread_title': community ? 'Ridge garden' : null,
      'author': _person(user).url,
      'mine': user == 'nina',
      'created_at_ms': _ago(age).millisecondsSinceEpoch,
      'text': html,
      'reply_to': replyTo,
      'replies': replies,
      'reactions': [
        if (likes > 0) {'reaction': '❤️', 'count': likes, 'me': false},
      ],
    };

List<Map<String, dynamic>> _friendsPosts() => [
      _privatePost(
        'f1',
        'nina',
        '<p>Back home on Friday. Dinner at mine on Saturday, who is in?</p>',
        const Duration(minutes: 12),
        replies: 2,
        likes: 2,
      ),
      _privatePost(
        'f2',
        'marco',
        '<p>New flat, finally. The address is in the chat, do not share it '
            'around.</p>',
        const Duration(hours: 3),
        likes: 1,
      ),
      _privatePost(
        'f3',
        'theo',
        '<p>Small surgery went well. I will be offline for a few days.</p>',
        const Duration(hours: 20),
        replies: 1,
        likes: 3,
      ),
    ];

List<Map<String, dynamic>> _gardenPosts() => [
      _privatePost(
        'g1',
        'theo',
        '<p>Sowing on Saturday at nine. I bring the seedlings, somebody '
            'brings the hose?</p>',
        const Duration(minutes: 40),
        community: true,
        replies: 1,
        likes: 2,
      ),
      _privatePost(
        'g2',
        'nina',
        '<p>The water bill for March is paid. Shares are in the usual '
            'sheet.</p>',
        const Duration(days: 1),
        community: true,
        likes: 1,
      ),
    ];

/// What the private endpoints answer; null for any other path.
Object? _privateResponse(Uri url) {
  switch (url.path) {
    case '/_fedi3/private/unread':
      return {'count': 2};
    case '/_fedi3/private/friends':
      return {
        'friends': [_person('marco').url, _person('theo').url],
        'friend_of': [_person('marco').url],
      };
    case '/_fedi3/private/communities':
      return {
        'items': [
          {
            'thread_id': _garden,
            'title': 'Ridge garden',
            'members': 3,
            'role': 'owner',
          },
          {
            'thread_id': 'urn:fedi3:community:relay',
            'title': 'Relay operators',
            'members': 12,
            'role': 'member',
          },
        ],
      };
    case '/_fedi3/private/feed':
      final thread = url.queryParameters['thread_id'];
      final communities = url.queryParameters['scope'] == 'communities';
      return {
        'items': thread == _garden || communities
            ? _gardenPosts()
            : thread == null
                ? _friendsPosts()
                : const <dynamic>[],
        'next': null,
      };
    case '/_fedi3/private/replies':
      final first = _friendsPosts().first;
      return {
        'post': first,
        'items': [
          _privatePost(
            'r1',
            'marco',
            '<p>I am in. I bring the wine.</p>',
            const Duration(minutes: 9),
            replyTo: first['id'] as String,
            likes: 1,
          ),
          _privatePost(
            'r2',
            'theo',
            '<p>Count me too, if I can stay over.</p>',
            const Duration(minutes: 4),
            replyTo: first['id'] as String,
          ),
        ],
      };
  }
  return null;
}

Object? demoResponse(Uri url) {
  final path = url.path;
  const empty = {'items': <dynamic>[], 'next': null};
  final now = DateTime.now().millisecondsSinceEpoch;
  if (path.startsWith('/_fedi3/private/')) return _privateResponse(url);
  for (final p in _people) {
    final base = '/users/${p.user}';
    if (path == base) return _actor(p);
    if (path == '$base/followers') {
      return _collection(path, 248, p.user == 'nina' ? _people.skip(1) : []);
    }
    if (path == '$base/following') {
      return _collection(path, 131, p.user == 'nina' ? _people.skip(2) : []);
    }
    if (path == '$base/outbox') return _collection(path, 0);
  }
  switch (path) {
    case '/.well-known/nodeinfo':
      return {
        'links': [
          {
            'rel': 'http://nodeinfo.diaspora.software/ns/schema/2.0',
            'href': 'https://${url.host}/nodeinfo/2.0',
          },
        ],
      };
    case '/nodeinfo/2.0':
      final (software, name) = switch (url.host) {
        'mastodon.example' => ('mastodon', 'Green Valley Social'),
        'misskey.example' => ('misskey', 'Hoshi Island'),
        _ => ('fedi3', 'Fedi3 relay'),
      };
      return {
        'version': '2.0',
        'software': {'name': software, 'version': '1.0.0'},
        'metadata': {'nodeName': name},
      };
    case '/_fedi3/news':
      return {
        'saved': 2,
        'refreshing': false,
        'feeds': [
          for (final (i, (title, folder)) in _newsFeeds.indexed)
            {
              'url': 'https://news$i.example/feed.xml',
              'title': title,
              'site_url': 'https://news$i.example',
              'folder': folder,
              'icon_url': '',
              'error': '',
              'unread': _news.where((n) => n.$1 == i).length,
            },
        ],
      };
    case '/_fedi3/news/items':
      return {
        'items': [for (final (i, _) in _news.indexed) _newsItem(i)],
        'next': null,
      };
    case '/_fedi3/news/item':
      return _newsItem(int.parse(url.queryParameters['id']!.split('-').last));
    case '/_fedi3/feeds':
      return {
        'tags': ['hiking', 'openprotocols'],
        'lists': [
          {'id': 'list-friends', 'title': 'Close friends', 'members': 4},
        ],
      };
    case '/_fedi3/timeline/tag':
    case '/_fedi3/timeline/list':
      return {'items': _feed().skip(1).take(4).toList(), 'next': null};
    case '/_fedi3/timeline/unified':
      return {'items': _feed(), 'next': null};
    case '/_fedi3/note/replies':
      return {
        'items':
            _repliesTo(url.queryParameters['note'] ?? '').reversed.toList(),
        'next': null,
        'fetched': 0,
        // A server that shows its posts only to those it knows.
        'missing': [
          {
            'id': 'https://quiet.example/notes/1',
            'page': 'https://quiet.example/@iris/1',
            'parent': _relayPost()['object']['id'],
            'author': '@iris@quiet.example',
          },
        ],
      };
    case '/_fedi3/object':
      final wanted = url.queryParameters['url'];
      return [_relayPost(), _relayFirstReply(), _relayWelcome()]
          .map((activity) => activity['object'] as Map<String, dynamic>)
          .firstWhere((object) => object['id'] == wanted,
              orElse: () => const {});
    case '/_fedi3/search/notes':
      return {'items': _feed().take(3).toList(), 'next': null, 'network': 'ok'};
    case '/_fedi3/timeline/stories':
      return {'items': _stories(), 'next': null};
    case '/_fedi3/profile/activities':
      return {'items': _ownPosts(), 'next': null};
    case '/_fedi3/notifications':
      return {'items': _notifications(), 'next': null};
    case '/_fedi3/trending/hashtags':
      return {
        'items': [
          for (final (name, count) in const [
            ('photography', 42),
            ('fediverse', 37),
            ('openprotocols', 21),
            ('hiking', 18),
            ('rust', 15),
          ])
            {'name': name, 'count': count},
        ],
      };
    case '/_fedi3/chat/threads':
      return {
        'items': [
          _thread('t-marco', const Duration(minutes: 2),
              'Perfect. Meet at 7 by the station?',
              user: 'marco'),
          _thread('t-crew', const Duration(minutes: 35), 'I can bring the tent',
              title: 'Weekend crew', sender: 'elif', unread: 3),
          _thread('t-yuki', const Duration(hours: 3), 'Sent a photo',
              user: 'yuki'),
          _thread('t-theo', const Duration(hours: 8),
              'The relay is updated, all good',
              user: 'theo'),
          _thread(
              't-sam', const Duration(days: 1), 'Thanks for joining the show!',
              user: 'sam'),
        ],
        'next': null,
      };
    case '/_fedi3/chat/threads/t-marco':
      return {'items': _messages().reversed.toList(), 'next': null};
    case '/_fedi3/chat/threads/t-crew':
      return {'items': _crewMessages().reversed.toList(), 'next': null};
    case '/_fedi3/chat/status':
      return {
        'items': [
          for (final id in ['m2', 'm3', 'm5'])
            {'message_id': id, 'status': 'seen'},
        ],
      };
    case '/_fedi3/chat/thread/members'
        when url.queryParameters['thread_id'] == 't-crew':
      return {
        'items': [
          for (final (user, role) in const [
            ('nina', 'owner'),
            ('marco', 'admin'),
            ('theo', 'member'),
            ('elif', 'member'),
          ])
            {'actor_id': _person(user).url, 'role': role},
        ],
        'group': {
          'title': 'Weekend crew',
          'about': 'Huts, trails and who brings the coffee.',
          'role': 'owner',
          'owner': _self,
          'rules': {'send': true, 'add': true, 'info': false, 'pin': false},
          for (final what in const ['send', 'add', 'edit', 'pin', 'manage'])
            'can_$what': true,
        },
      };
    case '/_fedi3/chat/thread/members':
      return {
        'items': [
          {'actor_id': _self, 'role': 'member'},
          {'actor_id': _person('marco').url, 'role': 'member'},
        ],
      };
    case '/_fedi3/presence':
      return {
        'items': [
          for (final u in ['marco', 'theo', 'nina'])
            {'actor': _person(u).url, 'status': 'online'},
        ],
      };
    case '/_fedi3/relay/stats':
      return {
        'relay_url': _home,
        'timestamp_ms': now,
        'online_users': 18,
        'online_peers': 26,
        'total_users': 64,
        'total_peers_seen': 91,
        'relays': [_home, 'https://north.fedi3.example'],
        'search_indexed_users': 64,
        'search_total_users': 64,
        'search_last_index_ms': now - 540000,
      };
    case '/_fedi3/relay/search/coverage':
      return {
        'total_users': 64,
        'indexed_users': 64,
        'last_index_ms': now - 540000,
      };
    case '/_fedi3/relay/relays':
      return {
        'relays': [
          for (final (host, ago) in const [
            ('relay.fedi3.example', 120000),
            ('north.fedi3.example', 180000),
            ('garden.fedi3.example', 240000),
          ])
            {'relay_url': 'https://$host', 'last_seen_ms': now - ago},
        ],
      };
    case '/_fedi3/relay/peers':
      return {
        'items': [
          for (final p in _people.where((p) => p.fedi3))
            {
              'username': p.user,
              'actor_url': p.url,
              'online': true,
              'peer_id': '12D3KooWDemo${p.user}',
            },
        ],
      };
    case '/healthz':
      return 'ok';
    case '/_fedi3/social/status':
      // One follower is not followed back, as in a real list.
      final actor = url.queryParameters['actor'] ?? '';
      return {'status': actor.endsWith('/elif') ? 'none' : 'accepted'};
    case '/_fedi3/follow_requests':
      return [
        {
          'actor': _person('sam').url,
          'created_at_ms':
              _ago(const Duration(hours: 3)).millisecondsSinceEpoch,
        },
        {
          'actor': _person('elif').url,
          'created_at_ms': _ago(const Duration(days: 2)).millisecondsSinceEpoch,
        },
      ];
  }
  return empty;
}

Map<String, dynamic> _collection(String id, int total,
        [Iterable<_Person> people = const []]) =>
    {
      'id': id,
      'type': 'OrderedCollection',
      'totalItems': total,
      'orderedItems': [for (final p in people) p.url],
    };
