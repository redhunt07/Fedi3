/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/ui/widgets/live/live_overlay.dart';
import 'package:fedi3/ui/widgets/live/media_stats.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import '../support/pump_app.dart';

void main() {
  testWidgets('reactions rise and disappear after their lifetime',
      (tester) async {
    final controller = FloatingReactionsController();
    await setUpPumpEnv(tester);
    await pumpScreen(
      tester,
      Scaffold(body: FloatingReactions(controller: controller)),
    );
    controller.add('🔥');
    controller.add('❤️');
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('🔥'), findsOneWidget);
    expect(find.text('❤️'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
    await tester.pump(const Duration(milliseconds: 16));
    expect(find.text('🔥'), findsNothing);
  });

  testWidgets('live chat lines float and fade, history is kept',
      (tester) async {
    final chat = LiveChatController();
    addTearDown(chat.dispose);
    await setUpPumpEnv(tester);
    await pumpScreen(tester, Scaffold(body: LiveChatOverlay(controller: chat)));
    chat.add(LiveChatLine(author: 'alice', text: 'ciao a tutti'));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.textContaining('ciao a tutti'), findsOneWidget);
    await tester.pump(const Duration(seconds: 6));
    expect(find.textContaining('ciao a tutti'), findsNothing);
    expect(chat.history, hasLength(1));
  });

  testWidgets('stats panel shows what the reader returns', (tester) async {
    await setUpPumpEnv(tester);
    await pumpScreen(
      tester,
      Scaffold(
        body: MediaStatsPanel(
          read: () async => const MediaStatsSnapshot(
            codec: 'vp8',
            width: 1280,
            height: 720,
            bitrateBps: 2400000,
            rttMs: 42,
            route: 'relay',
          ),
        ),
      ),
    );
    await tester.pump();
    expect(find.text('VP8'), findsOneWidget);
    expect(find.text('1280×720'), findsOneWidget);
    expect(find.text('2.4 Mbps'), findsOneWidget);
    expect(find.text('42 ms'), findsOneWidget);
    expect(find.text('TURN relay'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });
}
