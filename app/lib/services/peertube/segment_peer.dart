/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math';
import 'dart:typed_data';

import 'peer_commands.dart';

/// An open data channel with another viewer.
abstract class PeerLink {
  Stream<Uint8List> get messages;

  /// Completes when the channel is no longer there, whoever closed it.
  Future<void> get closed;

  Future<void> send(Uint8List message);

  /// Bytes given to [send] that have not left yet.
  Future<int> waiting();

  void close();
}

/// Another viewer of the same video, in the same size.
///
/// The peers are strangers: what they send is only used after its hash has been
/// compared with the one published by the server of the video.
class SegmentPeer {
  SegmentPeer(
    this.id,
    this._link, {
    required this.onNews,
    required Future<Uint8List?> Function(int segment) read,
  }) : _read = read {
    _messages = _link.messages.listen(_receive);
    unawaited(_link.closed.then((_) => close()));
  }

  final String id;
  final PeerLink _link;

  /// The peer has other segments, or is free again, or has gone.
  final void Function() onNews;

  /// Bytes of a segment for the peer, null when it must not have them.
  final Future<Uint8List?> Function(int segment) _read;

  late final StreamSubscription<Uint8List> _messages;
  Set<int> _loaded = {};
  _Download? _download;
  int _requests = 0;
  int _failures = 0;
  bool _closed = false;

  /// Last request of the peer: a new one takes the place of the one before.
  int? _upload;
  final _command = BytesBuilder();
  int uploadedBytes = 0;

  static const _maxCommandBytes = 1024 * 1024;
  static const _maxMessage = 64 * 1024 - 1;
  static const _maxWaiting = 256 * 1024;
  static const _silence = Duration(seconds: 2);
  static const _uploadStall = Duration(seconds: 10);
  static const _maxFailures = 3;

  bool get isClosed => _closed;
  bool get isFree => !_closed && _download == null;
  bool has(int segment) => !_closed && _loaded.contains(segment);

  /// Asks for a segment of [size] bytes. Throws when the peer does not give it.
  Future<Uint8List> download(int segment, int size) {
    if (!isFree) throw StateError('This peer is busy');
    final download = _download =
        _Download(segment, _requests = _requests % 1000000000 + 1, size);
    _watch(download);
    _send(PeerCommand(PeerCommandType.request,
        segment: segment, request: download.request));
    return download.done.future;
  }

  /// Gives up the download: the segment will come from elsewhere.
  void stop() {
    final download = _download;
    if (download == null) return;
    _send(PeerCommand(PeerCommandType.cancel,
        segment: download.segment, request: download.request));
    _end(download, 'cancelled');
  }

  /// The bytes of [segment] were not those of the video.
  void reject() => close();

  void announce(List<int> loaded, List<int> loading) =>
      _send(PeerCommand(PeerCommandType.announcement,
          loaded: loaded, loading: loading));

  void close() {
    if (_closed) return;
    _closed = true;
    _upload = null;
    final download = _download;
    if (download != null) _end(download, 'closed');
    unawaited(_messages.cancel());
    _link.close();
    onNews();
  }

  void _watch(_Download download) {
    download.silence?.cancel();
    download.silence = Timer(_silence, () {
      stop();
      if (++_failures >= _maxFailures) close();
    });
  }

  void _end(_Download download, String reason) {
    if (_download != download) return;
    _download = null;
    download.silence?.cancel();
    download.done.completeError(StateError('Peer download $reason'));
    if (!_closed) onNews();
  }

  void _send(PeerCommand command) {
    if (_closed) return;
    for (final message in command.encode()) {
      unawaited(_link.send(message).catchError((Object _) => close()));
    }
  }

  void _receive(Uint8List message) {
    if (_closed) return;
    try {
      if (!PeerCommand.isCommand(message)) {
        _receivePiece(message);
        return;
      }
      if (PeerCommand.isFirstPart(message) != (_command.length == 0)) {
        throw const FormatException('Parts of a command out of order');
      }
      _command.add(Uint8List.sublistView(message, 4, message.length - 4));
      if (_command.length > _maxCommandBytes) {
        throw const FormatException('Peer command too long');
      }
      if (PeerCommand.isLastPart(message)) {
        _obey(PeerCommand.decode(_command.takeBytes()));
      }
    } on FormatException {
      close();
    }
  }

  void _receivePiece(Uint8List piece) {
    final download = _download;
    // The rest of a download that was given up.
    if (download == null || !download.started) return;
    if (download.length + piece.length > download.size) {
      close();
      return;
    }
    download.bytes.setAll(download.length, piece);
    download.length += piece.length;
    _watch(download);
  }

  void _obey(PeerCommand command) {
    final download = _download;
    final mine = download != null &&
        command.segment == download.segment &&
        command.request == download.request;
    switch (command.type) {
      case PeerCommandType.announcement:
        _loaded = command.loaded.toSet();
        onNews();
      case PeerCommandType.request:
        _upload = command.request;
        unawaited(_give(command));
      case PeerCommandType.cancel:
        if (_upload == command.request) _upload = null;
      case PeerCommandType.absent:
        _loaded.remove(command.segment);
        if (mine) _end(download, 'absent');
      case PeerCommandType.data:
        if (!mine || download.started) return;
        // The server published the size too.
        if (command.size != download.size) {
          close();
          return;
        }
        download.started = true;
        _watch(download);
      case PeerCommandType.dataCompleted:
        if (!mine || !download.started) return;
        if (download.length != download.size) {
          close();
          return;
        }
        _failures = 0;
        _download = null;
        download.silence?.cancel();
        download.done.complete(download.bytes);
        onNews();
    }
  }

  Future<void> _give(PeerCommand asked) async {
    final request = asked.request;
    bool wanted() => !_closed && _upload == request;
    final bytes = await _read(asked.segment);
    if (!wanted()) return;
    if (bytes == null || asked.from < 0 || asked.from >= bytes.length) {
      _upload = null;
      _send(PeerCommand(PeerCommandType.absent,
          segment: asked.segment, request: request));
      return;
    }
    _send(PeerCommand(PeerCommandType.data,
        segment: asked.segment,
        request: request,
        size: bytes.length - asked.from));
    try {
      for (var at = asked.from; at < bytes.length; at += _maxMessage) {
        final stalled = Stopwatch()..start();
        while (wanted() && await _link.waiting() > _maxWaiting) {
          if (stalled.elapsed > _uploadStall) {
            close();
            return;
          }
          await Future<void>.delayed(const Duration(milliseconds: 20));
        }
        if (!wanted()) return;
        final end = min(at + _maxMessage, bytes.length);
        await _link.send(Uint8List.sublistView(bytes, at, end));
        uploadedBytes += end - at;
      }
    } catch (_) {
      close();
      return;
    }
    if (!wanted()) return;
    _upload = null;
    _send(PeerCommand(PeerCommandType.dataCompleted,
        segment: asked.segment, request: request));
  }
}

class _Download {
  _Download(this.segment, this.request, this.size) : bytes = Uint8List(size) {
    // Whoever asked may have stopped waiting.
    done.future.ignore();
  }

  final int segment;
  final int request;
  final int size;
  final Uint8List bytes;
  final done = Completer<Uint8List>();
  int length = 0;
  bool started = false;
  Timer? silence;
}
