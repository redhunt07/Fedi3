/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// [showModalBottomSheet] that keeps its content above the system navigation
/// bar. Android 15 draws apps edge to edge, so a sheet's last button otherwise
/// sits under the three-button navigation bar. With the keyboard open the
/// bottom padding is already consumed and nothing is added twice.
///
/// The keyboard closes first: the sheet would open behind it.
Future<T?> showAppSheet<T>({
  required BuildContext context,
  required WidgetBuilder builder,
  bool isScrollControlled = false,
  bool? showDragHandle,
  Color? backgroundColor,
  ShapeBorder? shape,
}) {
  if (View.of(context).viewInsets.bottom > 0) {
    FocusManager.instance.primaryFocus?.unfocus();
  }
  return showModalBottomSheet<T>(
    context: context,
    isScrollControlled: isScrollControlled,
    showDragHandle: showDragHandle,
    backgroundColor: backgroundColor,
    shape: shape,
    builder: (context) => SafeArea(top: false, child: builder(context)),
  );
}
