/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

/// Holds the pages of a call, and nothing else, above the whole app.
///
/// It lies above the lock screen of Fedi3 too: a call is answered without the
/// PIN, and the lock screen is still there below. Whatever closes a call page
/// leads back to it, because this navigator has no other page to go to.
class CallLayer extends StatefulWidget {
  const CallLayer({super.key});

  static _CallLayerState? _current;
  static final ValueNotifier<bool> _shown = ValueNotifier(false);

  /// True while a page of a call is open.
  static ValueNotifier<bool> get shown => _shown;

  /// Opens a page of a call. Never put another page of the app here.
  static Future<T?> push<T>(BuildContext context, Route<T> route) =>
      switch (_current) {
        final layer? => layer._navigator.currentState!.push(route),
        // A part of the app on its own, as in a test.
        null => Navigator.of(context, rootNavigator: true).push(route),
      };

  /// The back button belongs to the call while one is shown.
  static bool back() {
    final navigator = _current?._navigator.currentState;
    if (navigator == null || !_shown.value) return false;
    navigator.maybePop();
    return true;
  }

  @override
  State<CallLayer> createState() => _CallLayerState();
}

class _CallLayerState extends State<CallLayer> {
  final _navigator = GlobalKey<NavigatorState>();
  late final _pages = _Pages(_onPages);
  bool _shown = false;
  FocusNode? _focusBelow;

  @override
  void initState() {
    super.initState();
    CallLayer._current = this;
  }

  @override
  void dispose() {
    if (identical(CallLayer._current, this)) {
      CallLayer._current = null;
      CallLayer._shown.value = false;
    }
    super.dispose();
  }

  void _onPages(int count) {
    if (!mounted || (count > 0) == _shown) return;
    if (!_shown) _focusBelow = FocusManager.instance.primaryFocus;
    setState(() => _shown = count > 0);
    CallLayer._shown.value = _shown;
    if (_shown) return;
    final below = _focusBelow;
    _focusBelow = null;
    if (below?.context?.mounted ?? false) below!.requestFocus();
  }

  @override
  Widget build(BuildContext context) => IgnorePointer(
        ignoring: !_shown,
        child: ExcludeFocus(
          excluding: !_shown,
          // The messages of the app stay below the lock screen.
          child: ScaffoldMessenger(
            child: HeroControllerScope.none(
              child: Navigator(
                key: _navigator,
                observers: [_pages],
                onGenerateInitialRoutes: (_, __) => [_Bottom()],
              ),
            ),
          ),
        ),
      );
}

/// Where the navigator rests: nothing to see, nothing to touch.
class _Bottom extends OverlayRoute<void> {
  @override
  Iterable<OverlayEntry> createOverlayEntries() =>
      [OverlayEntry(builder: (_) => const SizedBox.shrink())];
}

class _Pages extends NavigatorObserver {
  _Pages(this.onChanged);

  final void Function(int count) onChanged;
  final _open = <Route<dynamic>>{};

  void _change(Route<dynamic>? gone, Route<dynamic>? come) {
    _open.remove(gone);
    if (come != null && come is! _Bottom) _open.add(come);
    onChanged(_open.length);
  }

  @override
  void didPush(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _change(null, route);

  @override
  void didPop(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _change(route, null);

  @override
  void didRemove(Route<dynamic> route, Route<dynamic>? previousRoute) =>
      _change(route, null);

  @override
  void didReplace({Route<dynamic>? newRoute, Route<dynamic>? oldRoute}) =>
      _change(oldRoute, newRoute);
}
