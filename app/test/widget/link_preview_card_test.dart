/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/l10n/gen/app_localizations.dart';
import 'package:fedi3/ui/widgets/link_preview_card.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  testWidgets('a new link does not keep the video of the old one',
      (tester) async {
    Future<State> show(String url) async {
      await tester.pumpWidget(MaterialApp(
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(body: LinkPreviewCard(url: url)),
      ));
      await tester.pumpAndSettle();
      return tester.state(find.byWidgetPredicate(
          (w) => w.runtimeType.toString() == '_VideoPreviewCard'));
    }

    final first = await show('https://example.org/one.mp4');
    expect(await show('https://example.org/one.mp4'), same(first));
    expect(await show('https://example.org/two.mp4'), isNot(same(first)));
  });
}
