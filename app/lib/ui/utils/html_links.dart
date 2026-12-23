/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';
import 'package:material_ui/material_ui.dart';

/// Styles of an [HtmlWidget] that give links the color of the app. By itself
/// it reads the theme of `flutter/material.dart`, which the app does not set.
CustomStylesBuilder htmlLinkStyles(BuildContext context) {
  final color = Theme.of(context).colorScheme.primary;
  final rgb = (color.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0');
  return (element) => element.localName == 'a' ? {'color': '#$rgb'} : null;
}
