/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:fedi3/model/profile_style.dart';
import 'package:fedi3/services/actor_repository.dart';
import 'package:fedi3/ui/theme/accent.dart';
import 'package:fedi3/ui/theme/misskey_theme.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('what another server sends cannot break the style', () {
    for (final raw in [
      null,
      'x',
      {'accent': 'red', 'frame': 7, 'nameFont': '../x', 'nameEffect': null},
    ]) {
      final style = ProfileStyle.parse(raw);
      expect(style.accent, isNull);
      expect(style.frame, AvatarFrame.none);
      expect(style.font, NameFont.plain);
      expect(style.effect, NameEffect.plain);
    }
    final profile = ActorProfile.tryParse({
      'type': 'Person',
      'id': 'https://a.test/u',
      'fedi3Profile': {
        'style': {'accent': '#ff8800', 'frame': 'petals'},
        'pinned': ['https://a.test/1', 7, ''],
      },
    })!;
    expect(profile.style.accent, 0xFFFF8800);
    expect(profile.style.frame, AvatarFrame.petals);
    expect(profile.pinned, ['https://a.test/1']);
  });

  test('any color can be read on both themes, with the text over it', () {
    for (final theme in [MisskeyTheme.dark(), MisskeyTheme.light()]) {
      for (final color in [
        0xFFFFFF00,
        0xFF000000,
        0xFFFFFFFF,
        0xFF3B82F6,
        0xFF00C2A8
      ]) {
        final scheme = accentTheme(theme, color).colorScheme;
        expect(contrast(scheme.primary, scheme.surfaceContainerHighest),
            greaterThanOrEqualTo(4.5));
        expect(contrast(scheme.primary, scheme.onPrimary),
            greaterThanOrEqualTo(4.5));
      }
    }
  });
}
