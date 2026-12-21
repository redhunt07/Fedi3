/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// [showModalBottomSheet] that keeps its content above the system navigation
/// bar. Android 15 draws apps edge to edge, so a sheet's last button otherwise
/// sits under the three-button navigation bar. With the keyboard open the
/// bottom padding is already consumed and nothing is added twice.
Future<T?> showAppSheet<T>({
  required BuildContext context,
  required WidgetBuilder builder,
  bool isScrollControlled = false,
  bool? showDragHandle,
  Color? backgroundColor,
  ShapeBorder? shape,
}) {
  return showModalBottomSheet<T>(
    context: context,
    isScrollControlled: isScrollControlled,
    showDragHandle: showDragHandle,
    backgroundColor: backgroundColor,
    shape: shape,
    builder: (context) => SafeArea(top: false, child: builder(context)),
  );
}
