/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fedi3/ui/widgets/inline_media_tile.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/pump_app.dart';

/// A server that accepts the request and never answers.
class _SilentClient extends Fake implements HttpClient {
  @override
  set autoUncompress(bool value) {}

  @override
  Future<HttpClientRequest> getUrl(Uri url) =>
      Completer<HttpClientRequest>().future;
}

class _SilentOverrides extends HttpOverrides {
  @override
  HttpClient createHttpClient(SecurityContext? context) => _SilentClient();
}

/// Answers with one status after the other, then with a picture.
class _FlakyClient extends Fake implements HttpClient {
  _FlakyClient(this.statuses, this.asked);

  final List<int> statuses;
  final List<String> asked;

  @override
  set autoUncompress(bool value) {}

  @override
  Future<HttpClientRequest> getUrl(Uri url) async {
    asked.add('$url');
    return _FlakyRequest(statuses.isEmpty ? 200 : statuses.removeAt(0));
  }
}

class _FlakyRequest extends Fake implements HttpClientRequest {
  _FlakyRequest(this.status);

  final int status;

  @override
  HttpHeaders get headers => _NoHeaders();

  @override
  Future<HttpClientResponse> close() async => _FlakyResponse(status);
}

class _NoHeaders extends Fake implements HttpHeaders {}

class _FlakyResponse extends Fake implements HttpClientResponse {
  _FlakyResponse(this.statusCode);

  @override
  final int statusCode;

  static final _body = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAf'
      'FcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==');

  @override
  int get contentLength => _body.length;

  @override
  HttpClientResponseCompressionState get compressionState =>
      HttpClientResponseCompressionState.notCompressed;

  @override
  Future<E> drain<E>([E? futureValue]) async => futureValue as E;

  @override
  StreamSubscription<List<int>> listen(void Function(List<int>)? onData,
          {Function? onError, void Function()? onDone, bool? cancelOnError}) =>
      Stream<List<int>>.value(_body).listen(onData,
          onError: onError, onDone: onDone, cancelOnError: cancelOnError);
}

void main() {
  // Not through HttpOverrides: the image provider keeps its first client.
  Future<List<String>> show(
      WidgetTester tester, String url, List<int> statuses) async {
    await setUpPumpEnv(tester);
    final asked = <String>[];
    debugNetworkImageHttpClientProvider = () => _FlakyClient(statuses, asked);
    await pumpScreen(
      tester,
      Scaffold(
        body: ListView(children: [
          InlineMediaTile(
            url: url,
            mediaType: 'image/webp',
            onOpen: () {},
            cacheWidth: 600,
          ),
        ]),
      ),
    );
    return asked;
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump(const Duration(milliseconds: 10));
    }
  }

  testWidgets('a picture that failed is asked for again', (tester) async {
    const url = 'https://relay.test/users/bob/media/a.webp';
    final asked = await show(tester, url, [404, 502]);
    try {
      await settle(tester);
      expect(asked, ['$url?thumb=1', url]);
      expect(find.byIcon(Icons.broken_image_outlined), findsOneWidget);
      expect(tester.getSize(find.byType(InlineMediaTile)).height, 180);
      await tester.pump(const Duration(seconds: 3));
      await settle(tester);
      expect(asked, ['$url?thumb=1', url, '$url?thumb=1']);
      expect(find.byIcon(Icons.broken_image_outlined), findsNothing);
      expect(find.byType(CircularProgressIndicator), findsNothing);
    } finally {
      debugNetworkImageHttpClientProvider = null;
    }
  });

  testWidgets('a picture that is gone is not asked for again', (tester) async {
    const url = 'https://other.test/gone.webp?signature=1';
    final asked = await show(tester, url, [410]);
    try {
      await settle(tester);
      await tester.pump(const Duration(minutes: 10));
      await settle(tester);
      expect(asked, [url]);
      expect(find.byIcon(Icons.broken_image_outlined), findsOneWidget);
    } finally {
      debugNetworkImageHttpClientProvider = null;
    }
  });

  for (final ratio in [null, 0.75]) {
    testWidgets('a picture that has not answered yet is not blank ($ratio)',
        (tester) async {
      await setUpPumpEnv(tester);
      final before = HttpOverrides.current;
      HttpOverrides.global = _SilentOverrides();
      addTearDown(() => HttpOverrides.global = before);
      await pumpScreen(
        tester,
        Scaffold(
          body: ListView(children: [
            InlineMediaTile(
              url: 'https://slow.test/$ratio.webp',
              mediaType: 'image/webp',
              onOpen: () {},
              cacheWidth: 600,
              aspectRatio: ratio,
            ),
          ]),
        ),
      );
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      expect(tester.getSize(find.byType(InlineMediaTile)).height,
          greaterThanOrEqualTo(180));
    });
  }
}
