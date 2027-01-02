/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:typed_data';

/// What the viewers of a PeerTube video say to each other: the peer protocol of
/// p2p-media-loader (Apache-2.0, Novage), which the player of PeerTube uses.
/// Its bytes are the same in the versions 2 to 5 of that library.
enum PeerCommandType {
  announcement,
  request,
  data,
  dataCompleted,
  absent,
  cancel,
}

/// A command of the protocol. Its one-letter names are the ones on the wire.
class PeerCommand {
  const PeerCommand(
    this.type, {
    this.segment = 0,
    this.request = 0,
    this.size = 0,
    this.from = 0,
    this.loaded = const [],
    this.loading = const [],
  });

  final PeerCommandType type;
  final int segment;

  /// Chosen by who asks for the segment, and repeated in every answer.
  final int request;

  /// Bytes that follow a [PeerCommandType.data].
  final int size;

  /// First byte wanted, when the ones before have already arrived.
  final int from;

  /// Segments that the peer has, and those it is downloading by HTTP.
  final List<int> loaded;
  final List<int> loading;

  static const _frame = 4;
  static final _start = ascii.encode('cstr');
  static final _end = ascii.encode('cend');
  static final _partStart = ascii.encode('dstr');
  static final _partEnd = ascii.encode('dend');

  /// Whether [message] is a command, or else a piece of a segment.
  static bool isCommand(Uint8List message) =>
      message.length >= 2 * _frame &&
      (_starts(message, _start) || _starts(message, _partStart)) &&
      (_ends(message, _end) || _ends(message, _partEnd));

  static bool isFirstPart(Uint8List message) => _starts(message, _start);
  static bool isLastPart(Uint8List message) => _ends(message, _end);

  static bool _starts(Uint8List message, List<int> mark) =>
      _same(message, 0, mark);
  static bool _ends(Uint8List message, List<int> mark) =>
      _same(message, message.length - _frame, mark);
  static bool _same(Uint8List message, int at, List<int> mark) {
    for (var i = 0; i < _frame; i++) {
      if (message[at + i] != mark[i]) return false;
    }
    return true;
  }

  /// The messages to send, each of [maxMessage] bytes at most.
  List<Uint8List> encode({int maxMessage = 64 * 1024 - 1}) {
    final out = BytesBuilder()..addByte(type.index);
    void number(String name, int value) {
      out.addByte(name.codeUnitAt(0));
      _addInt(out, value);
    }

    void list(String name, List<int> values) {
      if (values.isEmpty) return;
      out.addByte(name.codeUnitAt(0));
      _addList(out, values);
    }

    if (type == PeerCommandType.announcement) {
      list('l', loaded);
      list('p', loading);
    } else {
      number('i', segment);
      if (type == PeerCommandType.data) number('s', size);
      number('r', request);
      if (type == PeerCommandType.request && from > 0) number('b', from);
    }
    final body = out.takeBytes();
    final room = maxMessage - 2 * _frame;
    return [
      for (var at = 0; at < body.length; at += room)
        Uint8List.fromList([
          ...at == 0 ? _start : _partStart,
          ...body.sublist(at, (at + room).clamp(0, body.length)),
          ...at + room >= body.length ? _end : _partEnd,
        ]),
    ];
  }

  /// Reads the joined [body] of a command, without its frames. Throws a
  /// [FormatException] when it does not follow the protocol.
  static PeerCommand decode(Uint8List body) {
    if (body.isEmpty || body[0] >= PeerCommandType.values.length) {
      throw const FormatException('Unknown peer command');
    }
    final type = PeerCommandType.values[body[0]];
    final reader = _Reader(body, 1);
    final numbers = <String, int>{};
    final lists = <String, List<int>>{};
    while (reader.more) {
      final name = String.fromCharCode(reader.byte());
      switch (reader.peek() >> 4) {
        case 0:
          numbers[name] = reader.int_();
        case 1:
          lists[name] = reader.list();
        case 2:
          reader.skipString();
        default:
          throw const FormatException('Unknown peer value');
      }
    }
    int number(String name) =>
        numbers[name] ?? (throw FormatException('No "$name" in peer command'));
    if (type == PeerCommandType.announcement) {
      return PeerCommand(type,
          loaded: lists['l'] ?? const [], loading: lists['p'] ?? const []);
    }
    return PeerCommand(
      type,
      segment: number('i'),
      request: number('r'),
      size: type == PeerCommandType.data ? number('s') : 0,
      from: numbers['b'] ?? 0,
    );
  }

  /// The highest bit of the first byte is the sign: here always positive.
  static void _addInt(BytesBuilder out, int value) {
    final length = value == 0 ? 1 : (value.bitLength + 8) ~/ 8;
    out.addByte(length);
    for (var i = length - 1; i >= 0; i--) {
      out.addByte((value >> (8 * i)) & 0xff);
    }
  }

  /// Numbers are grouped by all but their last byte. A group says how many it
  /// has in the last byte of its own number, where 0 stands for 256.
  static void _addList(BytesBuilder out, List<int> values) {
    final groups = <int, List<int>>{};
    for (final value in values) {
      (groups[value >> 8] ??= []).add(value & 0xff);
    }
    // The count of the groups is one byte: 65,280 segments, days of video.
    final kept = groups.entries.take(255).toList();
    out
      ..addByte(1 << 4)
      ..addByte(kept.length);
    for (final group in kept) {
      _addInt(out, (group.key << 8) + (group.value.length & 0xff));
      out.add(group.value);
    }
  }
}

class _Reader {
  _Reader(this._bytes, this._at);

  final Uint8List _bytes;
  int _at;

  bool get more => _at < _bytes.length;

  int peek() => more
      ? _bytes[_at]
      : throw const FormatException('Peer command cut short');

  int byte() {
    final value = peek();
    _at++;
    return value;
  }

  int int_() {
    final length = byte() & 0x0f;
    if (length == 0 || length > 7) {
      throw const FormatException('Wrong length of a peer number');
    }
    final first = byte();
    var value = first & 0x7f;
    for (var i = 1; i < length; i++) {
      value = (value << 8) | byte();
    }
    return first & 0x80 == 0 ? value : -value;
  }

  List<int> list() {
    byte();
    final groups = byte();
    final values = <int>[];
    for (var i = 0; i < groups; i++) {
      if (peek() >> 4 != 0) throw const FormatException('Wrong peer list');
      final head = int_();
      final length = head & 0xff;
      final common = head - length;
      for (var j = length == 0 ? 256 : length; j > 0; j--) {
        values.add(common + byte());
      }
    }
    return values;
  }

  void skipString() {
    final length = ((byte() & 0x0f) << 8) | byte();
    _at += length;
    if (_at > _bytes.length) throw const FormatException('Peer text cut short');
  }
}
