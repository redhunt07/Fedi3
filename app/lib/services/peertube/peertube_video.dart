/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:crypto/crypto.dart';

import '../../core/core_http.dart';
import '../public_web_address.dart';

/// What the server of a PeerTube video says about playing it, as in the player
/// of PeerTube (AGPL-3.0, Framasoft).
class PeerTubeVideo {
  PeerTubeVideo._({
    required this.uuid,
    required this.playlist,
    required this.hashes,
    required this.mirrors,
    required this.trackers,
    required this.stunServers,
    required this.naming,
  });

  final String uuid;
  final Uri playlist;

  /// Where the SHA-256 of every segment is published.
  final Uri hashes;

  /// Folders of other servers that keep a copy of the video.
  final List<Uri> mirrors;
  final List<Uri> trackers;
  final List<String> stunServers;
  final SwarmNaming naming;

  /// The video shown at [page], when its viewers can share it. Null for the
  /// others, which play as they are: live broadcasts, private videos, videos
  /// with no playlist, servers too old or without a tracker.
  static Future<PeerTubeVideo?> ask(Uri page, {Uri? playing}) async {
    final id = videoId(page);
    if (id == null || !isPublicWebAddress(page)) return null;
    final [video, config] = await Future.wait([
      _json(page.resolve('/api/v1/videos/$id')),
      _json(page.resolve('/api/v1/config')),
    ]);
    return read(video, config, playing: playing);
  }

  static PeerTubeVideo? read(Object? video, Object? config, {Uri? playing}) {
    if (video is! Map || config is! Map || video['isLive'] == true) return null;
    final naming = SwarmNaming.of(config['serverVersion']);
    final uuid = video['uuid'];
    if (naming == null || uuid is! String) return null;
    if (config case {'tracker': {'enabled': false}}) return null;
    for (final list in _maps(video['streamingPlaylists'])) {
      final playlist = _address(list['playlistUrl']);
      final hashes = _address(list['segmentsSha256Url']);
      if (playlist == null || hashes == null) continue;
      if (playing != null && playing != playlist) continue;
      return PeerTubeVideo._(
        uuid: uuid,
        playlist: playlist,
        hashes: hashes,
        mirrors: [
          for (final copy in _maps(list['redundancies']))
            if (_address('${copy['baseUrl']}/') case final folder?) folder,
        ],
        trackers: [
          for (final url in _texts(video['trackerUrls']))
            if (url.startsWith('wss://') &&
                _address(url.replaceFirst('wss', 'https')) != null)
              Uri.parse(url),
        ],
        stunServers: [
          if (config case {'webrtc': {'stunServers': final servers}})
            for (final url in _texts(servers))
              if (url.startsWith('stun:')) url,
        ],
        naming: naming,
      );
    }
    return null;
  }

  /// The name of the video in the address of its [page].
  static String? videoId(Uri page) =>
      RegExp(r'^/(?:w|videos/(?:watch|embed))/([a-zA-Z0-9-]{8,})/?$')
          .firstMatch(page.path)?[1];

  static Iterable<Map> _maps(Object? value) =>
      value is List ? value.whereType<Map>() : const [];
  static Iterable<String> _texts(Object? value) =>
      value is List ? value.whereType<String>() : const [];

  static Uri? _address(Object? value) {
    final uri = value is String ? Uri.tryParse(value) : null;
    return uri != null && isPublicWebAddress(uri) ? uri : null;
  }

  static Future<Object?> _json(Uri uri) async {
    try {
      final answer = await CoreHttp.client.get(uri, headers: const {
        'Accept': 'application/json'
      }).timeout(CoreHttp.totalTimeout);
      return answer.statusCode == 200
          ? jsonDecode(utf8.decode(answer.bodyBytes))
          : null;
    } catch (_) {
      return null;
    }
  }
}

/// How the viewers of one size of a video find each other.
///
/// Every generation of PeerTube names the swarms in its own way, and its
/// tracker shuts out who asks for a name it does not know.
enum SwarmNaming {
  /// From 7.1, p2p-media-loader 2: by the address and the place in the playlist.
  address,

  /// From 8.3, p2p-media-loader 4: by the video and its size.
  video,

  /// After 9.0, p2p-media-loader 5: the same, in another order.
  videoLast;

  static SwarmNaming? of(Object? serverVersion) {
    final found = RegExp(r'^(\d+)\.(\d+)').firstMatch('$serverVersion');
    if (found == null) return null;
    final version = int.parse(found[1]!) * 1000 + int.parse(found[2]!);
    return switch (version) {
      < 7001 => null,
      < 8003 => address,
      <= 9000 => video,
      _ => videoLast,
    };
  }

  /// The name given to the tracker for a stream: the one at [index] among those
  /// of its kind, [lines] tall, or without a picture when that is 0.
  String infoHash(
    PeerTubeVideo video, {
    required bool sound,
    required int index,
    required int lines,
  }) {
    final kind = sound ? 'secondary' : 'main';
    final stream = '$kind-default-${lines == 0 ? 'default' : lines}';
    return switch (this) {
      address => base64.encode(md5
          .convert(utf8.encode('v2-${video.playlist}-$kind-$index'))
          .bytes
          .sublist(1)),
      SwarmNaming.video => _sha1('pt-v2-${video.uuid}-$stream'),
      videoLast => _sha1('v3-pt-${video.uuid}-$stream'),
    };
  }

  static String _sha1(String name) =>
      base64.encode(sha1.convert(utf8.encode(name)).bytes.sublist(0, 15));
}
