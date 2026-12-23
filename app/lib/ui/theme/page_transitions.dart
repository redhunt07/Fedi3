/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:cupertino_ui/cupertino_ui.dart'
    show CupertinoPageTransitionsBuilder;
import 'package:material_ui/material_ui.dart';

/// Page transitions of the app.
///
/// Android keeps the system one, which follows the predictive back gesture, and
/// Apple platforms the swipe from the edge. Computers get a short shift: only
/// the page that opens moves, so nothing else is painted again.
const appPageTransitions = PageTransitionsTheme(
  builders: {
    TargetPlatform.android: PredictiveBackPageTransitionsBuilder(),
    TargetPlatform.iOS: CupertinoPageTransitionsBuilder(),
    TargetPlatform.macOS: CupertinoPageTransitionsBuilder(),
    TargetPlatform.windows: ShiftPageTransitionsBuilder(),
    TargetPlatform.linux: ShiftPageTransitionsBuilder(),
  },
);

/// The page fades in while it settles a few pixels to the left.
class ShiftPageTransitionsBuilder extends PageTransitionsBuilder {
  const ShiftPageTransitionsBuilder();

  @override
  Duration get transitionDuration => const Duration(milliseconds: 220);

  @override
  Widget buildTransitions<T>(
    PageRoute<T> route,
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) {
    final eased = animation.drive(CurveTween(curve: Curves.easeOutCubic));
    return FadeTransition(
      opacity: eased,
      child: SlideTransition(
        position:
            eased.drive(Tween(begin: const Offset(0.03, 0), end: Offset.zero)),
        child: child,
      ),
    );
  }
}
