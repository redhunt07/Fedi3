/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/widgets.dart';

/// Tells a section of the shell that its button was pressed while it is already
/// open. Sections answer by going back to the top.
class SectionReselect extends InheritedWidget {
  const SectionReselect({
    super.key,
    required this.signal,
    required super.child,
  });

  final Listenable signal;

  @override
  bool updateShouldNotify(SectionReselect oldWidget) =>
      signal != oldWidget.signal;
}

/// Emits when the button of the section is pressed again.
class ReselectSignal extends ChangeNotifier {
  void emit() => notifyListeners();
}

/// Calls [onReselect] for the section this state belongs to.
mixin ReselectAware<T extends StatefulWidget> on State<T> {
  Listenable? _signal;

  void onReselect();

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final signal =
        context.dependOnInheritedWidgetOfExactType<SectionReselect>()?.signal;
    if (signal == _signal) return;
    _signal?.removeListener(onReselect);
    _signal = signal?..addListener(onReselect);
  }

  @override
  void dispose() {
    _signal?.removeListener(onReselect);
    super.dispose();
  }

  /// Back to the top, at a pace that does not depend on how far down it is.
  Future<void> scrollToStart(ScrollController controller) async {
    if (!controller.hasClients) return;
    final view = controller.position.viewportDimension;
    // Crossing hundreds of posts would build them all: jump close, then glide.
    if (controller.offset > view * 3) controller.jumpTo(view * 3);
    await controller.animateTo(
      0,
      duration: const Duration(milliseconds: 420),
      curve: Curves.easeOutCubic,
    );
  }
}
