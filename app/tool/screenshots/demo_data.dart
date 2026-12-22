/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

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

List<Map<String, dynamic>> _feed() => [
      _post('yuki', 'lake', const Duration(minutes: 6),
          '<p>Moonrise over the lake tonight. No wind, no phone signal, perfect.</p>',
          image: 'lake'),
      _post('marco', 'latency', const Duration(minutes: 24),
          '<p>Moved my account to a new laptop with one QR code. Posts, chats and keys were all there before the coffee was ready.</p>'),
      _post('sam', 'radio', const Duration(hours: 1),
          '<p>Tonight on community radio: who owns the places where we talk? Join us at 21:00.</p>',
          image: 'city'),
      _post('elif', 'forest', const Duration(hours: 3),
          '<p>Third year of the regrowth survey. The young pines are winning.</p>',
          image: 'forest', width: 800, height: 1200),
      _post('theo', 'relay', const Duration(hours: 5),
          '<p>Our little relay has been up for 90 days. Say hi if you use it!</p>'),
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
}) =>
    {
      'thread_id': id,
      'kind': user == null ? 'group' : 'dm',
      'title': title ?? user,
      'created_at_ms': _ago(const Duration(days: 40)).millisecondsSinceEpoch,
      'updated_at_ms': _ago(age).millisecondsSinceEpoch,
      'last_message_ms': _ago(age).millisecondsSinceEpoch,
      'last_message_preview': preview,
      if (user != null) 'peer_usernames': [user],
      if (user != null) 'peer_actors': [_person(user).url],
    };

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
Object? demoResponse(Uri url) {
  final path = url.path;
  const empty = {'items': <dynamic>[], 'next': null};
  final now = DateTime.now().millisecondsSinceEpoch;
  for (final p in _people) {
    final base = '/users/${p.user}';
    if (path == base) return _actor(p);
    if (path == '$base/followers') return _collection(path, 248);
    if (path == '$base/following') return _collection(path, 131);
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
    case '/_fedi3/timeline/unified':
      return {'items': _feed(), 'next': null};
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
          _thread('t-crew', const Duration(minutes: 35),
              'Elif: I can bring the tent',
              title: 'Weekend crew'),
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
    case '/_fedi3/chat/status':
      return {
        'items': [
          for (final id in ['m2', 'm3', 'm5'])
            {'message_id': id, 'status': 'seen'},
        ],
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
      return {'status': 'accepted'};
  }
  return empty;
}

Map<String, dynamic> _collection(String id, int total) => {
      'id': id,
      'type': 'OrderedCollection',
      'totalItems': total,
      'orderedItems': <dynamic>[],
    };
