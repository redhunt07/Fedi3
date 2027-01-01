/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// ignore_for_file: invalid_use_of_visible_for_testing_member
// ignore_for_file: invalid_use_of_protected_member

// Renders the documentation screenshots from the real UI with demo accounts.
//
//   cd app && flutter test tool/screenshots/capture_test.dart
//
// The PNG files go to docs/assets/screenshots. Nothing here uses the network or
// a real account; every host is under the reserved .example domain.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/model/ui_prefs.dart';
import 'package:fedi3/state/app_state.dart';
import 'package:fedi3/state/peer_presence_store.dart';
import 'package:fedi3/ui/app_root.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';

import '../../test/support/fake_core.dart';
import '../../test/support/fake_http.dart';
import '../../test/support/pump_app.dart';
import '../../test/support/test_config.dart';
import 'demo_data.dart';

final Directory _out = Directory(
  Platform.environment['FEDI3_SCREENSHOT_DIR'] ?? '../docs/assets/screenshots',
);

/// Serves the demo artwork for every image URL the UI asks for.
class _ArtworkHttpClient implements HttpClient {
  _ArtworkHttpClient(this._inner, this._port);

  final HttpClient _inner;
  final int _port;

  @override
  Future<HttpClientRequest> getUrl(Uri url) => _inner.getUrl(
        Uri.parse('http://127.0.0.1:$_port/${url.pathSegments.last}'),
      );

  @override
  dynamic noSuchMethod(Invocation invocation) => null;
}

Future<void> _loadFonts() async {
  Future<void> load(String family, List<String> files) async {
    final loader = FontLoader(family);
    for (final file in files) {
      loader.addFont(
        File(file).readAsBytes().then((b) => ByteData.sublistView(b)),
      );
    }
    await loader.load();
  }

  // Text without a family would use the block glyphs of the test font.
  for (final family in ['Inter', 'FlutterTest', 'Ahem']) {
    await load(family, [
      for (final weight in ['Regular', 'Medium', 'SemiBold', 'Bold'])
        'assets/fonts/Inter-$weight.otf',
    ]);
  }
  // The test engine does not expose the icon font of the SDK by itself.
  final root = Platform.environment['FLUTTER_ROOT'] ?? '';
  final icons = File(
    '$root/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
  );
  if (icons.existsSync()) await load('MaterialIcons', [icons.path]);
}

FakeHttpClient _demoClient() {
  final client = FakeHttpClient();
  client.handler = (http.BaseRequest request) {
    if (request.url.path == '/_fedi3/stream') {
      return FakeHttpResponse(
        headers: const {'content-type': 'text/event-stream'},
        body: '',
      );
    }
    final body = demoResponse(request.url);
    return body == null
        ? FakeHttpResponse(statusCode: 404, body: '{}')
        : FakeHttpResponse(
            headers: const {'content-type': 'application/json; charset=utf-8'},
            body: jsonEncode(body),
          );
  };
  return client;
}

/// Lets real I/O (images, fake HTTP) and animations settle.
Future<void> _settle(WidgetTester tester, {int rounds = 24}) async {
  for (var i = 0; i < rounds; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 25)),
    );
    await tester.pump(const Duration(milliseconds: 120));
  }
}

final _boundary = GlobalKey();

Future<void> _save(WidgetTester tester, String name, double ratio) async {
  await _settle(tester);
  final render =
      _boundary.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  await tester.runAsync(() async {
    final image = await render.toImage(pixelRatio: ratio);
    final data = await image.toByteData(format: ui.ImageByteFormat.png);
    File('${_out.path}/$name.png').writeAsBytesSync(
      data!.buffer.asUint8List(),
    );
    image.dispose();
  });
}

Future<AppState> _pumpDemo(
  WidgetTester tester, {
  required Size size,
  required double ratio,
  EdgeInsets padding = EdgeInsets.zero,
}) async {
  await setUpPumpEnv(tester);
  tester.view.physicalSize = size * ratio;
  tester.view.devicePixelRatio = ratio;
  tester.view.padding = FakeViewPadding(
    top: padding.top * ratio,
    bottom: padding.bottom * ratio,
  );
  addTearDown(tester.view.reset);

  late HttpServer server;
  await tester.runAsync(() async {
    await _loadFonts();
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((request) async {
      final file =
          File('tool/screenshots/media/${request.uri.pathSegments.last}');
      if (file.existsSync()) {
        request.response.headers.contentType = ContentType('image', 'jpeg');
        request.response.add(file.readAsBytesSync());
      } else {
        request.response.statusCode = 404;
      }
      await request.response.close();
    });
  });
  final inner = HttpOverrides.runWithHttpOverrides(
    HttpClient.new,
    _RealHttpOverrides(),
  );
  debugNetworkImageHttpClientProvider =
      () => _ArtworkHttpClient(inner, server.port);
  CoreHttp.useTestClient(_demoClient());

  final app = buildTestAppState(
    config: demoConfig(),
    core: FakeCoreRuntime(),
    prefs: UiPrefs.defaults().copyWith(
      themeMode: UiThemeMode.dark,
      localeTag: 'en',
    ),
  );
  await app.startCore();
  await tester.pumpWidget(
    RepaintBoundary(key: _boundary, child: AppRoot(appState: app)),
  );
  await _settle(tester, rounds: 60);

  addTearDown(() async {
    CoreHttp.reset();
    inner.close(force: true);
    await server.close(force: true);
  });
  return app;
}

class _RealHttpOverrides extends HttpOverrides {}

Future<void> _finish(WidgetTester tester) async {
  PeerPresenceStore.instance.stop();
  await tester.pumpWidget(const SizedBox());
  await tester.pump(const Duration(seconds: 30));
  debugNetworkImageHttpClientProvider = null;
  debugDefaultTargetPlatformOverride = null;
}

Future<void> _open(WidgetTester tester, Finder finder) async {
  // The tap runs in the real zone: opening a chat waits for file writes.
  await tester.runAsync(() async {
    await tester.tap(finder.hitTestable().first);
    for (var i = 0; i < 70; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 20));
      await tester.pump(const Duration(milliseconds: 60));
    }
  });
}

void main() {
  setUpAll(() {
    _out.createSync(recursive: true);
    WidgetsApp.debugAllowBannerOverride = false;
  });

  testWidgets('desktop screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    const ratio = 1.5;
    await _pumpDemo(tester, size: const Size(1440, 810), ratio: ratio);
    await _save(tester, 'desktop-timeline', ratio);

    await _open(tester, find.text('Write a post'));
    await tester.enterText(
      find.byType(TextField).hitTestable().first,
      'First snow on the ridge. Bring gloves!',
    );
    await _save(tester, 'desktop-composer', ratio);
    await tester.binding.handlePopRoute();
    await _settle(tester);

    for (final (label, file) in const [
      ('News', 'desktop-news'),
      ('Notifications', 'desktop-notifications'),
      ('Relays', 'desktop-relays'),
      ('Settings', 'desktop-settings'),
      ('Account', 'desktop-profile'),
    ]) {
      await _open(tester, find.text(label));
      await _save(tester, file, ratio);
    }
    await _open(tester, find.text('Chat'));
    await _open(tester, find.text('Marco Rinaldi'));
    await _save(tester, 'desktop-chat', ratio);
    await _finish(tester);
  });

  testWidgets('android screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    await _save(tester, 'android-timeline', ratio);
    await _open(tester, find.text('News'));
    await _save(tester, 'android-news', ratio);
    await _open(tester, find.text('Home'));
    await _open(tester, find.text('Account'));
    await _save(tester, 'android-profile', ratio);
    await _open(tester, find.byTooltip('Settings'));
    await _save(tester, 'android-settings', ratio);
    await _finish(tester);
  });

  testWidgets('conversation screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    await tester.scrollUntilVisible(
        find.textContaining('Hi from the hills', findRichText: true), 300,
        scrollable: find.byType(Scrollable).first);
    await _settle(tester);
    await _save(tester, 'android-reply', ratio);
    await tester.scrollUntilVisible(find.text('Show 7 replies'), 300,
        scrollable: find.byType(Scrollable).first);
    await _open(tester, find.text('Show 7 replies'));
    await _save(tester, 'android-replies', ratio);
    await _open(tester,
        find.textContaining('Say hi if you use it', findRichText: true).last);
    await _save(tester, 'android-conversation', ratio);
    await _open(
        tester, find.textContaining('How was the move', findRichText: true));
    await _save(tester, 'android-conversation-reply', ratio);
    await _finish(tester);
  });

  testWidgets('conversation desktop screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    const ratio = 1.5;
    await _pumpDemo(tester, size: const Size(1440, 900), ratio: ratio);
    await tester.dragUntilVisible(find.text('Show 7 replies'),
        find.byType(RefreshIndicator).first, const Offset(0, -200));
    await _settle(tester);
    await _open(tester,
        find.textContaining('Say hi if you use it', findRichText: true).last);
    await _save(tester, 'desktop-conversation', ratio);
    tester.view.physicalSize = const Size(1280, 720) * ratio;
    await _settle(tester);
    await tester.binding.handlePopRoute();
    await _settle(tester);
    await tester.dragUntilVisible(
        find.textContaining('the city at night', findRichText: true),
        find.byType(RefreshIndicator).first,
        const Offset(0, 200));
    await _settle(tester);
    await _save(tester, 'desktop-photos', ratio);
    await _open(
        tester, find.textContaining('the city at night', findRichText: true));
    await _save(tester, 'desktop-conversation-photos', ratio);
    await _finish(tester);
  });

  testWidgets('android poll and quote screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    final poll = find.textContaining('spring walk', findRichText: true);
    await tester.dragUntilVisible(
      poll,
      find.byType(Scrollable).first,
      const Offset(0, -80),
    );
    await _settle(tester);
    // The poll's author line at the top, the quote below it.
    await Scrollable.ensureVisible(tester.element(poll.first), alignment: 0.12);
    await _settle(tester);
    await _save(tester, 'android-poll-quote', ratio);
    await _finish(tester);
  });

  testWidgets('android search screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    await _open(tester, find.text('Search'));
    await tester.enterText(find.byType(TextField).first, 'fedi3');
    await _open(tester, find.byIcon(Icons.tune_rounded));
    await _open(tester, find.text('With media'));
    await _open(tester, find.text('Last month'));
    await _save(tester, 'android-search-filters', ratio);
    await tester.tapAt(const Offset(200, 60));
    await _save(tester, 'android-search', ratio);
    await _finish(tester);
  });

  testWidgets('private posts screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    await _open(tester, find.byTooltip('Private: friends and communities'));
    await _save(tester, 'android-private', ratio);
    await _open(
        tester, find.textContaining('Dinner at mine', findRichText: true));
    await _save(tester, 'android-private-post', ratio);
    await tester.binding.handlePopRoute();
    await _settle(tester);
    await _open(tester, find.text('Communities'));
    await _save(tester, 'android-communities', ratio);
    await _open(tester, find.text('Ridge garden'));
    await _save(tester, 'android-community', ratio);
    await _finish(tester);
  });

  testWidgets('private posts desktop screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    const ratio = 1.5;
    await _pumpDemo(tester, size: const Size(1440, 810), ratio: ratio);
    await _open(tester, find.byTooltip('Private: friends and communities'));
    await _save(tester, 'desktop-private', ratio);
    await _finish(tester);
  });

  testWidgets('android chat screenshots', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    const ratio = 2.625;
    final app = await _pumpDemo(
      tester,
      size: const Size(412, 892),
      ratio: ratio,
      padding: const EdgeInsets.only(top: 28, bottom: 16),
    );
    await _open(tester, find.text('Chat'));
    await _save(tester, 'android-chat', ratio);
    await tester.runAsync(() async {
      unawaited(
        tester.state<NavigatorState>(find.byType(Navigator).first).push(
              MaterialPageRoute<void>(
                builder: (_) => ChatThreadScreen(
                  appState: app,
                  threadId: 't-marco',
                  title: 'Marco Rinaldi',
                ),
              ),
            ),
      );
      for (var i = 0; i < 70; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
        await tester.pump(const Duration(milliseconds: 60));
      }
    });
    await _save(tester, 'android-chat-conversation', ratio);
    await _finish(tester);
  });
}
