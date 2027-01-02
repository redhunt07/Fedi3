/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:flutter/foundation.dart';

import 'segment_peer.dart';

/// A connection proposed to whoever the tracker chooses.
abstract class PeerOffer {
  String get sdp;
  Future<PeerLink> accept(String answer);
  void cancel();
}

/// Opens connections with other viewers.
abstract class PeerDialer {
  Future<PeerOffer> offer();

  /// The answer to the [offer] of a peer, and the channel once it is open.
  Future<({String sdp, Future<PeerLink> link})> answer(String offer);

  void close();
}

/// Meets the other viewers of one [infoHash] through a tracker that speaks the
/// WebTorrent protocol, as the server of every PeerTube does.
class SwarmTracker {
  SwarmTracker(
    this.url, {
    required this.infoHash,
    required this.peerId,
    required this.dialer,
    required this.onPeer,
    required this.wanted,
    this.connect = open,
  });

  final Uri url;
  final String infoHash;
  final String peerId;
  final PeerDialer dialer;
  final void Function(String id, PeerLink link) onPeer;

  /// Whether one more connection, with the peer of this name if it is known,
  /// has a place.
  final bool Function(String? id) wanted;

  final Future<WebSocket> Function(Uri url) connect;

  static const _maxOffers = 3;
  static const _offerLife = Duration(seconds: 50);
  static const _countWait = Duration(seconds: 2);
  static const _usualPause = Duration(minutes: 2);
  static const _shortestPause = Duration(seconds: 20);
  static const _longestRetry = Duration(minutes: 1);

  final _offers = <String, ({PeerOffer offer, Timer life})>{};
  WebSocket? _socket;
  Timer? _next;
  Duration _pause = _usualPause;
  Duration _retry = const Duration(seconds: 2);
  bool _offering = false;
  bool _closed = false;

  /// Others in the swarm, null until the tracker counts them.
  int? _others;

  static Future<WebSocket> open(Uri url) =>
      WebSocket.connect('$url').timeout(const Duration(seconds: 10));

  Future<void> start() async {
    if (_closed) return;
    final WebSocket socket;
    try {
      socket = await connect(url);
    } catch (_) {
      _startAgain();
      return;
    }
    if (_closed) {
      unawaited(socket.close());
      return;
    }
    _socket = socket;
    _others = null;
    final opened = Stopwatch()..start();
    socket.listen(
      (message) => unawaited(_receive(message)),
      onError: (Object _) {},
      onDone: () {
        if (_socket != socket) return;
        _socket = null;
        if (opened.elapsed > _longestRetry) _retry = const Duration(seconds: 2);
        _startAgain();
      },
    );
    // The first time it only asks how many are there.
    _say({'event': 'started', 'numwant': 0, 'offers': const <Object>[]});
    _next = Timer(_countWait, _announce);
  }

  void _startAgain() {
    if (_closed) return;
    _next?.cancel();
    _next = Timer(_retry, start);
    _retry = _retry * 2 > _longestRetry ? _longestRetry : _retry * 2;
  }

  void close() {
    if (_closed) return;
    _say({'event': 'stopped', 'numwant': 0, 'offers': const <Object>[]});
    _closed = true;
    _next?.cancel();
    for (final id in _offers.keys.toList()) {
      _drop(id);
    }
    unawaited(_socket?.close());
    _socket = null;
  }

  void _say(Map<String, Object?> message) {
    _socket?.add(jsonEncode({
      'action': 'announce',
      'info_hash': infoHash,
      'peer_id': peerId,
      'uploaded': 0,
      'downloaded': 0,
      ...message,
    }));
  }

  void _drop(String id) {
    final offer = _offers.remove(id);
    offer?.life.cancel();
    offer?.offer.cancel();
  }

  Future<void> _announce() async {
    _next?.cancel();
    if (_closed || _offering) return;
    _next = Timer(_pause, _announce);
    _offering = true;
    try {
      final others = _others;
      final count = !wanted(null)
          ? 0
          : others == null
              ? _maxOffers
              : others.clamp(1, _maxOffers);
      final made = await Future.wait([
        for (var i = 0; i < count; i++)
          dialer.offer().then<PeerOffer?>((o) => o, onError: (_) => null),
      ]);
      final offers = <Map<String, Object?>>[];
      for (final offer in made.nonNulls) {
        if (_closed || _socket == null) {
          offer.cancel();
          continue;
        }
        final id = randomName(20);
        _offers[id] = (offer: offer, life: Timer(_offerLife, () => _drop(id)));
        offers.add({
          'offer_id': id,
          'offer': {'type': 'offer', 'sdp': offer.sdp},
        });
      }
      if (!_closed) _say({'numwant': offers.length, 'offers': offers});
    } finally {
      _offering = false;
    }
  }

  Future<void> _receive(Object? raw) async {
    if (_closed || raw is! String) return;
    final Object? message;
    try {
      message = jsonDecode(raw);
    } on FormatException {
      return;
    }
    if (message is! Map || message['info_hash'] != infoHash) return;
    if (message['failure reason'] case final String reason) {
      debugPrint('Video tracker ${url.host}: $reason');
      // It would refuse the next requests too, and PeerTube shuts out for a
      // while whoever insists.
      close();
      return;
    }
    if (message['interval'] case final num seconds when seconds > 0) {
      final pause = Duration(seconds: seconds.toInt());
      _pause = pause < _shortestPause ? _shortestPause : pause;
    }
    final (complete, incomplete) = (message['complete'], message['incomplete']);
    if (complete is int && incomplete is int) {
      final before = _others;
      final others = _others = max(0, complete + incomplete - 1);
      if (before == null) {
        _next?.cancel();
        // Alone: who comes next makes the offer.
        if (others > 0) {
          unawaited(_announce());
        } else {
          _next = Timer(_pause, _announce);
        }
      }
    }
    final (peer, offerId) = (message['peer_id'], message['offer_id']);
    if (peer is! String || offerId is! String || peer == peerId) return;
    String? sdp(Object? description) =>
        description is Map && description['sdp'] is String
            ? description['sdp'] as String
            : null;
    try {
      if (sdp(message['offer']) case final offer?) {
        if (!wanted(peer)) return;
        final answer = await dialer.answer(offer);
        answer.link.ignore();
        _say({
          'to_peer_id': peer,
          'offer_id': offerId,
          'answer': {'type': 'answer', 'sdp': answer.sdp},
        });
        _meet(peer, await answer.link);
      } else if (sdp(message['answer']) case final answer?) {
        final offer = _offers.remove(offerId);
        if (offer == null) return;
        offer.life.cancel();
        if (!wanted(peer)) {
          offer.offer.cancel();
          return;
        }
        _meet(peer, await offer.offer.accept(answer));
      }
    } catch (error) {
      // Many viewers cannot be reached: closed page, other kind of network.
      debugPrint('Video peer not reached: $error');
    }
  }

  void _meet(String peer, PeerLink link) {
    if (_closed || !wanted(peer)) {
      link.close();
    } else {
      onPeer(peer, link);
    }
  }
}

final _random = Random.secure();

/// [length] random letters and digits.
String randomName(int length) {
  const symbols =
      'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
  return [
    for (var i = 0; i < length; i++) symbols[_random.nextInt(symbols.length)],
  ].join();
}
