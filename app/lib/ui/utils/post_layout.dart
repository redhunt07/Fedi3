/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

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

/// The most height that the media of a post take on a computer, whose windows
/// are wide and low: the words and the buttons stay in sight with them.
double postMediaMaxHeight(BuildContext context) => postsEdgeToEdge(context)
    ? double.infinity
    : math.max(220, MediaQuery.sizeOf(context).height * 0.55);
