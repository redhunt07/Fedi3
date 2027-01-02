/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:http/http.dart' as http;

import '../model/core_config.dart';
import '../core/core_http.dart';
import 'app_activity.dart';

class CoreEvent {
  CoreEvent({
    required this.kind,
    required this.tsMs,
    this.activityType,
    this.activityId,
  });

  final String kind;
  final int tsMs;
  final String? activityType;
  final String? activityId;

  static CoreEvent? tryParse(Map<String, dynamic> json) {
    final kind = json['kind']?.toString().trim() ?? '';
    if (kind.isEmpty) return null;
    final ts = (json['ts_ms'] is num)
        ? (json['ts_ms'] as num).toInt()
        : int.tryParse(json['ts_ms']?.toString() ?? '') ?? 0;
    return CoreEvent(
      kind: kind,
      tsMs: ts,
      activityType: json['activity_type']?.toString(),
      activityId: json['activity_id']?.toString(),
    );
  }
}

class CoreEventStream {
  CoreEventStream({required this.config, http.Client? client})
      : _client = client;

  final CoreConfig config;
  final http.Client? _client;

  /// Opens the SSE stream.
  ///
  /// H-50/AN-08..10: the connection has a bounded timeout, malformed frames are
  /// dropped without killing the stream, and network errors propagate so the
  /// caller can reconnect with backoff. Notification workers opt into
  /// [background] and [reconnect] so lifecycle changes and transient failures
  /// cannot permanently silence them. A missing 15 s heartbeat times out.
  ///
  /// Screens that are open together (shell, timeline, chat list, sidebar,
  /// notifications, profile) share one connection per configuration and mode
  /// instead of each holding its own SSE socket and heartbeat, which kept up
  /// to seven connections waking the radio and CPU. Events are filtered by
  /// [kind] on the client, exactly as the core filters them.
  ///
  /// The core does not repeat what happened while nobody was connected, for
  /// example while it restarted. [onOpen] runs each time the connection is
  /// there: whoever shows a state reads it again then.
  Stream<CoreEvent> stream({
    String? kind,
    bool background = false,
    bool reconnect = false,
    void Function()? onOpen,
  }) {
    if (_client != null) {
      return _rawStream(
              kind: kind, background: background, reconnect: reconnect)
          .where((event) {
        if (event.kind != _opened) return true;
        onOpen?.call();
        return false;
      });
    }
    final key = '${config.localBaseUri}|${config.internalToken}|'
        '$background|$reconnect';
    final wanted = kind?.trim() ?? '';
    return Stream<CoreEvent>.multi((listener) {
      var hub = _hubs[key];
      if (hub == null || hub.closed) {
        hub = _EventHub(
          () => _rawStream(background: background, reconnect: reconnect),
          onClosed: (closing) {
            if (identical(_hubs[key], closing)) _hubs.remove(key);
          },
        );
        _hubs[key] = hub;
      }
      final sub = hub.out.stream.listen(
        (event) {
          if (event.kind == _opened) {
            onOpen?.call();
          } else if (wanted.isEmpty || event.kind == wanted) {
            listener.add(event);
          }
        },
        onError: listener.addError,
        onDone: listener.close,
      );
      listener.onCancel = sub.cancel;
      // Another screen opened the connection before.
      if (hub.open) onOpen?.call();
    });
  }

  /// Stands for the connection itself and never leaves this class.
  static const _opened = ' opened';

  static final Map<String, _EventHub> _hubs = <String, _EventHub>{};

  Stream<CoreEvent> _rawStream({
    String? kind,
    bool background = false,
    bool reconnect = false,
  }) {
    late final StreamController<CoreEvent> controller;
    StreamSubscription<CoreEvent>? subscription;
    StreamSubscription<bool>? lifecycle;
    http.Client? activeClient;
    Timer? retryTimer;
    var cancelled = false;

    void closeOwnedClient(http.Client client) {
      if (_client == null && CoreHttp.ownsStreamClient(client)) {
        client.close();
      }
    }

    Future<void> connect() async {
      if (cancelled) return;
      if (!background) await AppActivity.waitForForeground();
      if (cancelled) return;
      final client = _client ?? CoreHttp.streamClient();
      activeClient = client;
      lifecycle = AppActivity.changes.listen((foreground) {
        if (!background &&
            !foreground &&
            _client == null &&
            CoreHttp.ownsStreamClient(client)) {
          client.close();
        }
      });
      subscription = _connection(client, kind: kind).listen(
        (event) {
          if (!controller.isClosed) controller.add(event);
        },
        onError: (Object error, StackTrace stackTrace) {
          lifecycle?.cancel();
          lifecycle = null;
          closeOwnedClient(client);
          if (cancelled) return;
          if (!reconnect && (background || AppActivity.foreground)) {
            controller.addError(error, stackTrace);
            controller.close();
            return;
          }
          if (!reconnect) {
            // A foreground stream paused in the background resumes once the
            // app returns to the foreground.
            connect();
            return;
          }
          retryTimer = Timer(const Duration(seconds: 2), connect);
        },
        onDone: () {
          lifecycle?.cancel();
          lifecycle = null;
          closeOwnedClient(client);
          if (cancelled) return;
          if (!reconnect && (background || AppActivity.foreground)) {
            controller.close();
            return;
          }
          if (!reconnect) {
            connect();
            return;
          }
          retryTimer = Timer(const Duration(seconds: 2), connect);
        },
        cancelOnError: true,
      );
    }

    controller = StreamController<CoreEvent>(
      onListen: connect,
      onCancel: () async {
        cancelled = true;
        retryTimer?.cancel();
        unawaited(lifecycle?.cancel());
        // Closed first: a silent connection ends its subscription only at the
        // next line. What it says about being closed concerns nobody.
        final client = activeClient;
        if (client != null) closeOwnedClient(client);
        try {
          await subscription?.cancel();
        } catch (_) {}
      },
    );
    return controller.stream;
  }

  Stream<CoreEvent> _connection(http.Client client, {String? kind}) async* {
    final base = config.localBaseUri;
    final uri = base.replace(
      path: '/_fedi3/stream',
      queryParameters: {
        if (kind != null && kind.trim().isNotEmpty) 'kind': kind.trim(),
      },
    );

    final req = http.Request('GET', uri);
    if (config.internalToken.trim().isNotEmpty) {
      req.headers['X-Fedi3-Internal'] = config.internalToken.trim();
    }
    req.headers['Accept'] = 'text/event-stream';

    final resp = await client.send(req).timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError('stream failed: ${resp.statusCode}');
    }
    yield CoreEvent(kind: _opened, tsMs: 0);

    var dataBuf = '';
    await for (final line in resp.stream
        .timeout(const Duration(seconds: 45))
        .transform(utf8.decoder)
        .transform(const LineSplitter())) {
      if (line.startsWith('data:')) {
        dataBuf += line.substring('data:'.length).trimLeft();
        continue;
      }
      if (line.isEmpty) {
        if (dataBuf.isNotEmpty) {
          final ev = _tryParseFrame(dataBuf);
          if (ev != null) yield ev;
          dataBuf = '';
        }
        continue;
      }
    }
  }

  CoreEvent? _tryParseFrame(String data) {
    try {
      final json = jsonDecode(data);
      if (json is! Map) return null;
      return CoreEvent.tryParse(json.cast<String, dynamic>());
    } on FormatException {
      return null;
    } catch (_) {
      return null;
    }
  }
}

/// One shared SSE connection fanned out to every listener.
class _EventHub {
  _EventHub(this._open, {required this.onClosed}) {
    out = StreamController<CoreEvent>.broadcast(
      onListen: _start,
      onCancel: () => _close(cancelSource: true),
    );
  }

  final Stream<CoreEvent> Function() _open;
  final void Function(_EventHub hub) onClosed;
  late final StreamController<CoreEvent> out;
  StreamSubscription<CoreEvent>? _source;
  bool closed = false;

  /// The connection was made at least once.
  bool open = false;

  void _start() {
    if (closed || _source != null) return;
    _source = _open().listen(
      (event) {
        open = true;
        out.add(event);
      },
      onError: out.addError,
      onDone: () => _close(cancelSource: false),
    );
  }

  void _close({required bool cancelSource}) {
    if (closed) return;
    closed = true;
    onClosed(this);
    final source = _source;
    _source = null;
    if (cancelSource) unawaited(source?.cancel());
    if (!out.isClosed) unawaited(out.close());
  }
}
