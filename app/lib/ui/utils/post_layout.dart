/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../theme/ui_tokens.dart';

/// Phones show posts on the whole width, computers in cards.
bool postsEdgeToEdge(BuildContext context) =>
    MediaQuery.sizeOf(context).width < UiTokens.edgeToEdgeBreakpoint;

/// Behind a list of posts. Without cards, light pages read better on white.
Color postBackground(BuildContext context) {
  final theme = Theme.of(context);
  return postsEdgeToEdge(context) && theme.brightness == Brightness.light
      ? theme.colorScheme.surface
      : theme.scaffoldBackgroundColor;
}
