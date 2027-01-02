/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

/// Downloads parts of a video.
abstract class SegmentFetcher {
  /// The bytes of [url], from the first to the last of [range] when given, as
  /// they come. Who stops listening stops the download.
  Stream<Uint8List> get(Uri url, {(int, int)? range});

  void close();
}

/// Downloads apart from the thread that draws the app.
///
/// A server sends thousands of small pieces a second. That thread takes one at
/// a time, between a frame and the next: a video would come four times slower
/// than the connection allows. Here they are joined before they reach it.
class IsolateFetcher implements SegmentFetcher {
  IsolateFetcher._(this._isolate, this._commands, this._answers) {
    _answers.listen(_receive);
  }

  final Isolate _isolate;
  final SendPort _commands;
  final ReceivePort _answers;
  final _jobs = <int, StreamController<Uint8List>>{};
  int _last = 0;
  bool _closed = false;

  static Future<IsolateFetcher> start() async {
    final hello = ReceivePort();
    final answers = ReceivePort();
    try {
      final isolate = await Isolate.spawn(
          _work, (hello.sendPort, answers.sendPort),
          debugName: 'video segments');
      return IsolateFetcher._(isolate, await hello.first as SendPort, answers);
    } catch (_) {
      hello.close();
      answers.close();
      rethrow;
    }
  }

  @override
  Stream<Uint8List> get(Uri url, {(int, int)? range}) {
    final job = ++_last;
    late final StreamController<Uint8List> out;
    out = StreamController(
      onListen: () {
        if (_closed) {
          out.addError(StateError('The video was closed'));
          unawaited(out.close());
          return;
        }
        _jobs[job] = out;
        _commands.send((job, '$url', range));
      },
      onCancel: () {
        if (_jobs.remove(job) != null) _commands.send(job);
      },
    );
    return out.stream;
  }

  void _receive(Object? message) {
    final (int job, Object? what) = message as (int, Object?);
    if (what is TransferableTypedData) {
      _jobs[job]?.add(what.materialize().asUint8List());
      return;
    }
    final out = _jobs.remove(job);
    if (out == null) return;
    if (what is String) out.addError(HttpException(what));
    unawaited(out.close());
  }

  @override
  void close() {
    if (_closed) return;
    _closed = true;
    _answers.close();
    _isolate.kill(priority: Isolate.immediate);
    for (final out in _jobs.values.toList()) {
      out.addError(StateError('The video was closed'));
      unawaited(out.close());
    }
    _jobs.clear();
  }

  static const _connecting = Duration(seconds: 10);
  static const _silence = Duration(seconds: 10);
  static const _joined = 64 * 1024;
  static const _longestJoin = Duration(milliseconds: 40);

  static void _work((SendPort, SendPort) ports) {
    final (hello, answers) = ports;
    final commands = ReceivePort();
    final client = HttpClient()..connectionTimeout = _connecting;
    final wanted = <int, StreamSubscription<List<int>>?>{};
    hello.send(commands.sendPort);

    Future<void> download(int job, Uri url, (int, int)? range) async {
      wanted[job] = null;
      final request = await client.getUrl(url).timeout(_connecting);
      if (range != null) {
        request.headers.set('range', 'bytes=${range.$1}-${range.$2}');
      }
      final answer = await request.close().timeout(_silence);
      if (answer.statusCode != (range == null ? 200 : 206) ||
          !wanted.containsKey(job)) {
        await answer.listen(null).cancel();
        throw HttpException('HTTP ${answer.statusCode}');
      }
      final bytes = BytesBuilder(copy: false);
      Timer? wait;
      void send() {
        wait?.cancel();
        wait = null;
        if (bytes.isEmpty || !wanted.containsKey(job)) return;
        answers
            .send((job, TransferableTypedData.fromList([bytes.takeBytes()])));
      }

      final done = Completer<void>();
      wanted[job] = answer.timeout(_silence).listen(
        (part) {
          bytes.add(part);
          if (bytes.length >= _joined) {
            send();
          } else {
            wait ??= Timer(_longestJoin, send);
          }
        },
        onError: (Object error) {
          wait?.cancel();
          if (!done.isCompleted) done.completeError(error);
        },
        onDone: () {
          send();
          if (!done.isCompleted) done.complete();
        },
        cancelOnError: true,
      );
      await done.future;
    }

    commands.listen((message) {
      if (message is int) {
        unawaited(wanted.remove(message)?.cancel());
        return;
      }
      final (int job, String url, (int, int)? range) =
          message as (int, String, (int, int)?);
      unawaited(download(job, Uri.parse(url), range)
          .then<Object?>((_) => null, onError: (Object error) => '$error')
          .then((error) {
        wanted.remove(job);
        answers.send((job, error));
      }));
    });
  }
}
