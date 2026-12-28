/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/ui/widgets/fedi_media_player.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  setUpAll(() {
    MediaKit.ensureInitialized();
  });

  testWidgets('the fullscreen control opens the full-screen player',
      (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 640,
              height: 360,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: false,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.byIcon(Icons.fullscreen), findsOneWidget);

    await tester.tap(find.byIcon(Icons.fullscreen));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.pump(const Duration(milliseconds: 600));

    debugPrint('scaffolds=${find.byType(Scaffold).evaluate().length} '
        'players=${find.byType(FediMediaPlayer).evaluate().length} '
        'allPlayers=${find.byType(FediMediaPlayer, skipOffstage: false).evaluate().length} '
        'exit=${find.byIcon(Icons.fullscreen_exit, skipOffstage: false).evaluate().length}');
    expect(find.byType(FediMediaPlayer, skipOffstage: false), findsNWidgets(2));
    expect(find.byIcon(Icons.fullscreen_exit, skipOffstage: false),
        findsOneWidget);
  });

  testWidgets('the player is not built again with every frame', (tester) async {
    var told = 0;
    await tester.pumpWidget(
      MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 640,
              height: 360,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: true,
                onProgress: (_, __) => told++,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    final player = tester.widget<Video>(find.byType(Video)).controller.player;
    // ignore: invalid_use_of_protected_member
    final positions = player.platform!.positionController;
    var builds = 0;
    debugOnRebuildDirtyWidget = (element, _) {
      if (element.widget is FediMediaPlayer) builds++;
    };
    for (var frame = 1; frame <= 120; frame++) {
      positions.add(Duration(milliseconds: frame * 1000 ~/ 60));
      await tester.pump(const Duration(milliseconds: 16));
    }
    debugOnRebuildDirtyWidget = null;
    expect(told, 120);
    expect(builds, 0);
    // The clock goes on.
    expect(find.text('00:02 / 00:00'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('mute control toggles the volume icon', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 640,
              height: 360,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: false,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.tap(find.byIcon(Icons.volume_up));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byIcon(Icons.volume_off), findsOneWidget);
  });

  testWidgets('compact tiles expose the volume slider on demand',
      (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 320,
              height: 180,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: false,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.byType(Slider), findsOneWidget);

    await tester.tap(find.byIcon(Icons.volume_up));
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.byType(Slider), findsNWidgets(2));
  });

  testWidgets('volume and quality controls are present', (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 640,
              height: 360,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: false,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.byIcon(Icons.volume_up), findsOneWidget);
    expect(find.byIcon(Icons.high_quality_outlined), findsOneWidget);
    expect(find.byIcon(Icons.aspect_ratio), findsOneWidget);
  });

  testWidgets('media that never start say so and open elsewhere',
      (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 320,
              height: 180,
              child: FediMediaPlayer(
                url: 'https://example.org/clip.mp4',
                pageUrl: 'https://example.org/article',
                autoplay: true,
              ),
            ),
          ),
        ),
      ),
    );
    final message = find.text('This file cannot be played here.');
    await tester.pump();
    expect(message, findsNothing);
    await tester.pump(const Duration(seconds: 31));
    expect(message, findsOneWidget);
    expect(find.text('Open in browser'), findsOneWidget);
    await tester.tap(find.text('Retry'));
    await tester.pump();
    expect(message, findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the full screen button stays inside a phone card',
      (tester) async {
    await tester.pumpWidget(
      const MaterialApp(
        home: Material(
          child: Center(
            child: SizedBox(
              width: 369,
              height: 208,
              child: FediMediaPlayer(
                url: 'file:///tmp/fedi3-player-test.mp4',
                autoplay: false,
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    expect(tester.takeException(), isNull);
    final player = tester.getRect(find.byType(FediMediaPlayer));
    final button = tester.getRect(find.byIcon(Icons.fullscreen));
    expect(button.right, lessThanOrEqualTo(player.right));
  });
}
