/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/services/app_activity.dart';
import 'package:fedi3/ui/utils/visible_polling.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

class _Poller extends StatefulWidget {
  const _Poller({required this.onPoll, required this.onAgain});

  final VoidCallback onPoll;
  final VoidCallback onAgain;

  @override
  State<_Poller> createState() => _PollerState();
}

class _PollerState extends State<_Poller> with VisiblePolling {
  late final timer = visiblePeriodic(const Duration(seconds: 1), widget.onPoll);

  @override
  void initState() {
    super.initState();
    timer;
  }

  @override
  void onVisibleAgain() => widget.onAgain();

  @override
  void dispose() {
    timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => const SizedBox();
}

void main() {
  tearDown(() => AppActivity.update(AppLifecycleState.resumed));

  testWidgets('foreground timer pauses in background and resumes',
      (tester) async {
    var ticks = 0;
    final timer =
        AppActivity.periodic(const Duration(seconds: 1), (_) => ticks++);
    await tester.pump(const Duration(seconds: 3));
    expect(ticks, 3);
    AppActivity.update(AppLifecycleState.paused);
    await tester.pump(const Duration(seconds: 5));
    expect(ticks, 3);
    expect(timer.isActive, isTrue);
    AppActivity.update(AppLifecycleState.resumed);
    await tester.pump(const Duration(seconds: 2));
    expect(ticks, 5);
    timer.cancel();
    expect(timer.isActive, isFalse);
    await tester.pump(const Duration(seconds: 2));
    expect(ticks, 5);
  });

  testWidgets('hidden screens skip polls and catch up once when shown',
      (tester) async {
    var polls = 0;
    var again = 0;
    Widget host(bool visible) => TickerMode(
          enabled: visible,
          child: _Poller(onPoll: () => polls++, onAgain: () => again++),
        );
    await tester.pumpWidget(host(true));
    await tester.pump(const Duration(seconds: 2));
    expect(polls, 2);
    await tester.pumpWidget(host(false));
    await tester.pump(const Duration(seconds: 3));
    expect(polls, 2);
    expect(again, 0);
    await tester.pumpWidget(host(true));
    await tester.pump();
    expect(again, 1);
    await tester.pump(const Duration(seconds: 1));
    expect(polls, 3);
    await tester.pumpWidget(const SizedBox());
  });
}
