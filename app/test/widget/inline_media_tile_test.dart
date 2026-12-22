/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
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

void main() {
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
