/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert' hide Codec;
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' show Codec, ImmutableBuffer;

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';

/// The pictures of other servers, kept on this device so that the app does not
/// download them again each time it starts.
///
/// Only public addresses come here: what the core of this device serves is
/// already on the disk, and the decrypted pictures of chats must not be copied.
class PictureCache {
  PictureCache(
    this._folder, {
    this.maxBytes = 200 * 1024 * 1024,
    HttpClient Function() client = HttpClient.new,
    DateTime Function() now = DateTime.now,
  })  : _newClient = client,
        _now = now;

  /// The cache of the app, null until [open] and in the tests.
  static PictureCache? instance;

  static const _maxPictureBytes = 20 * 1024 * 1024;
  static const _usual = Duration(days: 7);
  static const _shortest = Duration(days: 1);
  static const _longest = Duration(days: 30);

  final Directory _folder;
  final int maxBytes;
  final HttpClient Function() _newClient;
  final DateTime Function() _now;
  late final HttpClient _client = _newClient()
    ..autoUncompress = false
    ..connectionTimeout = const Duration(seconds: 15);

  /// Bytes written since the last [trim].
  int _written = 0;

  /// Grows at each [clear]: a download that began before is not kept.
  int _generation = 0;

  static Future<void> open(Directory folder) async {
    try {
      await folder.create(recursive: true);
      unawaited((instance = PictureCache(folder)).trim());
    } on FileSystemException {
      instance = null;
    }
  }

  static bool accepts(String url) {
    final uri = Uri.tryParse(url);
    if (uri == null || !(uri.isScheme('http') || uri.isScheme('https'))) {
      return false;
    }
    final host = uri.host;
    return host.isNotEmpty &&
        host != 'localhost' &&
        !(InternetAddress.tryParse(host)?.isLoopback ?? false);
  }

  /// The bytes of the picture at [url], from the disk while they are fresh.
  /// An old copy is checked with its server, and is good without a network.
  Future<Uint8List> load(
    String url, {
    void Function(int received, int? total)? onProgress,
  }) async {
    final file = _file(url);
    final generation = _generation;
    final stored = await _read(file);
    if (stored != null && _now().isBefore(stored.until)) {
      unawaited(_touch(file));
      return stored.bytes;
    }
    final HttpClientResponse response;
    final Uint8List bytes;
    try {
      final request = await _client.getUrl(Uri.parse(url));
      if (stored?.etag case final etag?) {
        request.headers.set(HttpHeaders.ifNoneMatchHeader, etag);
      }
      if (stored?.modified case final modified?) {
        request.headers.set(HttpHeaders.ifModifiedSinceHeader, modified);
      }
      response = await request.close();
      bytes = await consolidateHttpClientResponseBytes(response,
          autoUncompress: true,
          onBytesReceived:
              onProgress == null ? null : (n, all) => onProgress(n, all));
    } catch (_) {
      if (stored != null) return stored.bytes;
      rethrow;
    }
    if (stored != null &&
        (response.statusCode == HttpStatus.notModified ||
            response.statusCode >= 500)) {
      if (response.statusCode == HttpStatus.notModified) {
        await _write(file, generation, response.headers, stored.bytes,
            previous: stored);
      }
      return stored.bytes;
    }
    if (response.statusCode != HttpStatus.ok) {
      throw NetworkImageLoadException(
          statusCode: response.statusCode, uri: Uri.parse(url));
    }
    if (bytes.isEmpty) throw StateError('empty picture');
    await _write(file, generation, response.headers, bytes);
    return bytes;
  }

  /// Forgets the picture at [url], so that the next time it is downloaded.
  Future<void> forget(String url) => _delete(_file(url));

  File _file(String url) =>
      File('${_folder.path}/${sha256.convert(utf8.encode(url))}');

  /// Forgets every picture, for an account that leaves the device.
  Future<void> clear() async {
    _generation++;
    await for (final file in _files()) {
      await _delete(file);
    }
  }

  /// Drops the pictures not seen for the longest time once they are too many.
  Future<void> trim() async {
    _written = 0;
    final files = <(File, FileStat)>[];
    var total = 0;
    await for (final file in _files()) {
      final stat = await file.stat();
      files.add((file, stat));
      total += stat.size;
    }
    if (total <= maxBytes) return;
    files.sort((a, b) => a.$2.modified.compareTo(b.$2.modified));
    for (final (file, stat) in files) {
      if (total <= maxBytes * 0.8) break;
      await _delete(file);
      total -= stat.size;
    }
  }

  Stream<File> _files() async* {
    try {
      await for (final entry in _folder.list()) {
        if (entry is File) yield entry;
      }
    } on FileSystemException {
      // The system may have emptied its cache folder.
    }
  }

  static Future<void> _delete(File file) async {
    try {
      await file.delete();
    } on FileSystemException {
      // Already gone.
    }
  }

  /// A file is one line of JSON about the answer, then the picture.
  Future<_Stored?> _read(File file) async {
    try {
      final all = await file.readAsBytes();
      final end = all.indexOf(0x0a);
      final head = jsonDecode(utf8.decode(all.sublist(0, end))) as Map;
      return _Stored(
        until: DateTime.fromMillisecondsSinceEpoch(head['until'] as int),
        etag: head['etag'] as String?,
        modified: head['modified'] as String?,
        bytes: Uint8List.sublistView(all, end + 1),
      );
    } catch (_) {
      return null; // Missing or damaged: it is downloaded again.
    }
  }

  Future<void> _write(
      File file, int generation, HttpHeaders headers, Uint8List bytes,
      {_Stored? previous}) async {
    final control =
        headers[HttpHeaders.cacheControlHeader]?.join(',').toLowerCase() ?? '';
    if (bytes.length > _maxPictureBytes || control.contains('no-store')) {
      return;
    }
    final seconds = int.tryParse(
        RegExp(r'max-age=(\d{1,9})').firstMatch(control)?[1] ?? '');
    var keep = seconds == null ? _usual : Duration(seconds: seconds);
    if (keep < _shortest) keep = _shortest;
    if (keep > _longest) keep = _longest;
    final head = jsonEncode({
      'until': _now().add(keep).millisecondsSinceEpoch,
      'etag': headers.value(HttpHeaders.etagHeader) ?? previous?.etag,
      'modified':
          headers.value(HttpHeaders.lastModifiedHeader) ?? previous?.modified,
    });
    // Two places can show the same picture: each writes a file of its own, and
    // the last one wins as a whole.
    final part = File('${file.path}.${_parts++}.part');
    try {
      await part.writeAsBytes((BytesBuilder(copy: false)
            ..add(utf8.encode('$head\n'))
            ..add(bytes))
          .takeBytes());
      if (generation != _generation) {
        await _delete(part);
        return;
      }
      await part.rename(file.path);
      if (generation != _generation) await _delete(file);
    } on FileSystemException {
      await _delete(part); // A full disk must not hide the picture.
      return;
    }
    _written += bytes.length;
    if (_written > maxBytes ~/ 10) await trim();
  }

  static int _parts = 0;

  Future<void> _touch(File file) async {
    try {
      final now = _now();
      if (now.difference(await file.lastModified()) > _shortest) {
        await file.setLastModified(now);
      }
    } on FileSystemException {
      // Only the order of the next trim depends on it.
    }
  }
}

class _Stored {
  const _Stored(
      {required this.until,
      required this.etag,
      required this.modified,
      required this.bytes});

  final DateTime until;
  final String? etag;
  final String? modified;
  final Uint8List bytes;
}

/// The picture at [url] for the widgets that take an [ImageProvider].
ImageProvider networkImage(String url) {
  final cache = PictureCache.instance;
  if (cache == null || !PictureCache.accepts(url)) return NetworkImage(url);
  return _CachedImage(url, cache);
}

class _CachedImage extends ImageProvider<_CachedImage> {
  const _CachedImage(this.url, this.cache);

  final String url;
  final PictureCache cache;

  @override
  Future<_CachedImage> obtainKey(ImageConfiguration configuration) =>
      SynchronousFuture(this);

  @override
  ImageStreamCompleter loadImage(
      _CachedImage key, ImageDecoderCallback decode) {
    final progress = StreamController<ImageChunkEvent>();
    Future<Codec> load() async {
      try {
        final bytes = await cache.load(url,
            onProgress: (received, total) => progress.add(ImageChunkEvent(
                cumulativeBytesLoaded: received, expectedTotalBytes: total)));
        try {
          return await decode(await ImmutableBuffer.fromUint8List(bytes));
        } catch (_) {
          // An error page sent as a picture, or a damaged one: do not keep it.
          await cache.forget(url);
          rethrow;
        }
      } catch (_) {
        // As NetworkImage does: the next time it is asked again.
        scheduleMicrotask(() => PaintingBinding.instance.imageCache.evict(key));
        rethrow;
      } finally {
        unawaited(progress.close());
      }
    }

    return MultiFrameImageStreamCompleter(
      codec: load(),
      chunkEvents: progress.stream,
      scale: 1,
      debugLabel: url,
    );
  }

  @override
  bool operator ==(Object other) => other is _CachedImage && other.url == url;

  @override
  int get hashCode => url.hashCode;

  @override
  String toString() => 'CachedImage("$url")';
}
