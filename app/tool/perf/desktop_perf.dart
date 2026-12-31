/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Measures how long the desktop shell takes to build its frames, with a long
// demo timeline, no account and no network.
//
//   cd app && flutter build linux --profile -t tool/perf/desktop_perf.dart
//   build/linux/x64/profile/bundle/fedi3
//
// It prints one line per phase and quits by itself. The build times are those of
// the interface; the raster times depend on the graphics card.

import 'dart:async';
import 'dart:convert';
import 'dart:developer' show Timeline;
import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/services/screen_reader.dart';
import 'package:fedi3/ui/app_root.dart';
import 'package:fedi3/ui/widgets/timeline_activity_card.dart';
import 'package:flutter/scheduler.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../../test/support/fake_core.dart';
import '../../test/support/fake_http.dart';
import '../../test/support/test_config.dart';
import '../screenshots/demo_data.dart';

const _media = String.fromEnvironment('FEDI3_PERF_MEDIA',
    defaultValue: 'tool/screenshots/media');

/// Sends every picture to the local server.
class _Artwork extends HttpOverrides {
  _Artwork(this.port);
  final int port;
  @override
  HttpClient createHttpClient(SecurityContext? context) =>
      _ArtworkClient(super.createHttpClient(context), port);
}

class _ArtworkClient implements HttpClient {
  _ArtworkClient(this._inner, this._port);
  final HttpClient _inner;
  final int _port;
  @override
  Future<HttpClientRequest> getUrl(Uri url) => _inner
      .getUrl(Uri.parse('http://127.0.0.1:$_port/${url.pathSegments.last}'));
  @override
  dynamic noSuchMethod(Invocation invocation) => null;
}

/// The demo feed over and over, each time with addresses of its own.
Map<String, dynamic> _timeline(Uri url) {
  final page = int.tryParse(url.queryParameters['cursor'] ?? '') ?? 0;
  final items = <Object?>[];
  for (var round = page * 5; round < page * 5 + 5; round++) {
    final feed = demoResponse(Uri.parse('/_fedi3/timeline/unified')) as Map;
    final text = jsonEncode(feed['items'])
        .replaceAll('/notes/', '/notes/r$round-')
        .replaceAllMapped(RegExp(r'/media/(lake|city|forest)\.jpg'),
            (m) => '/media/r$round/${m[1]}.jpg')
        .replaceAll('2026-', '${2026 - round}-');
    items.addAll(jsonDecode(text) as List);
  }
  return {'items': items, 'next': page < 11 ? '${page + 1}' : null};
}

/// What the core announces, on a connection that stays open.
final _events = StreamController<List<int>>.broadcast();

void _announce(String kind) => _events.add(utf8.encode('data: ${jsonEncode({
          'kind': kind,
          'ts_ms': DateTime.now().millisecondsSinceEpoch
        })}\n\n'));

class _Client extends FakeHttpClient {
  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async =>
      request.url.path == '/_fedi3/stream'
          ? http.StreamedResponse(_events.stream, 200, request: request)
          : await super.send(request);
}

FakeHttpClient _client() => _Client()
  ..handler = (http.BaseRequest request) {
    final path = request.url.path;
    final body = path == '/_fedi3/timeline/unified'
        ? _timeline(request.url)
        : demoResponse(request.url);
    return body == null
        ? FakeHttpResponse(statusCode: 404, body: '{}')
        : FakeHttpResponse(
            headers: const {'content-type': 'application/json; charset=utf-8'},
            body: jsonEncode(body));
  };

final _frames = <FrameTiming>[];

Future<void> _phase(String name, Future<void> Function() run) async {
  await Future<void>.delayed(const Duration(milliseconds: 1200));
  _frames.clear();
  final from = Timeline.now;
  await run();
  final to = Timeline.now;
  // The engine reports the frames in batches, once a second at most.
  await Future<void>.delayed(const Duration(milliseconds: 1200));
  String of(Duration Function(FrameTiming) read) {
    final all = [for (final f in _frames) read(f).inMicroseconds / 1000]
      ..sort();
    if (all.isEmpty) return '-';
    String at(double q) =>
        all[((all.length - 1) * q).round()].toStringAsFixed(1);
    final late = all.where((ms) => ms > 16.6).length;
    return 'p50=${at(.5)} p90=${at(.9)} p99=${at(.99)} max=${at(1)} '
        'over16ms=$late';
  }

  stdout.writeln('PERF ${name.padRight(16)} frames=${_frames.length} | '
      'build ${of((f) => f.buildDuration)} | '
      'raster ${of((f) => f.rasterDuration)} | $from $to');
}

T? _find<T>(bool Function(Element) test, T Function(Element) read) {
  T? found;
  void visit(Element element) {
    if (found != null) return;
    if (test(element)) {
      found = read(element);
      return;
    }
    element.visitChildren(visit);
  }

  WidgetsBinding.instance.rootElement!.visitChildren(visit);
  return found;
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  SchedulerBinding.instance.addTimingsCallback(_frames.addAll);
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  server.listen((request) async {
    final file = File('$_media/${request.uri.pathSegments.last}');
    if (file.existsSync()) {
      request.response.headers.contentType = ContentType('image', 'jpeg');
      await request.response.addStream(file.openRead());
    } else {
      request.response.statusCode = 404;
    }
    await request.response.close();
  });
  HttpOverrides.global = _Artwork(server.port);
  // ignore: invalid_use_of_visible_for_testing_member
  CoreHttp.useTestClient(_client());
  useTempStores(Directory.systemTemp.createTempSync('fedi3_perf_'));

  final app = buildTestAppState(
    config: demoConfig(),
    core: FakeCoreRuntime(),
    prefs: UiPrefs.defaults()
        .copyWith(themeMode: UiThemeMode.dark, localeTag: 'en'),
  );
  await app.startCore();
  unawaited(ScreenReader.watch());
  runApp(ScreenReaderScope(child: AppRoot(appState: app)));
  await Future<void>.delayed(const Duration(seconds: 6));

  ScrollPosition feed() => _find((e) => e.widget is TimelineActivityCard,
      (e) => Scrollable.of(e).position)!;

  await _phase('scroll', () async {
    for (var i = 0; i < 100; i++) {
      final position = feed();
      await position.animateTo(position.pixels + 180,
          duration: const Duration(milliseconds: 80), curve: Curves.linear);
    }
  });
  await _phase('scroll in sync', () async {
    final sync = Timer.periodic(
        const Duration(milliseconds: 250), (_) => _announce('account'));
    for (var i = 0; i < 60; i++) {
      final position = feed();
      await position.animateTo(position.pixels - 180,
          duration: const Duration(milliseconds: 80), curve: Curves.linear);
    }
    sync.cancel();
  });
  await _phase('state change', () async {
    for (var i = 0; i < 20; i++) {
      app.incrementUnreadChats();
      await Future<void>.delayed(const Duration(milliseconds: 100));
    }
  });
  await _phase('save setting', () async {
    for (var i = 0; i < 10; i++) {
      await app.updatePrefs((p) => p.copyWith(lastChatSeenMs: i + 1));
      await Future<void>.delayed(const Duration(milliseconds: 100));
    }
  });
  final select = _find((e) => '${e.widget.runtimeType}' == '_FediRail',
      (e) => (e.widget as dynamic).onSelect as ValueChanged<int>)!;
  for (final round in const ['sections', 'sections again']) {
    await _phase(round, () async {
      for (final section in const [1, 2, 3, 4, 5, 6, 8, 0]) {
        select(section);
        await Future<void>.delayed(const Duration(milliseconds: 500));
      }
    });
  }
  if (Platform.environment['FEDI3_PERF_HOLD'] != null) {
    await Future<void>.delayed(const Duration(minutes: 1));
  }
  exit(0);
}
