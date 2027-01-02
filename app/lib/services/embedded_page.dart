/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:webview_all_windows/webview_all_windows.dart' as win;
import 'package:webview_flutter/webview_flutter.dart' as web;
import 'package:webview_flutter_android/webview_flutter_android.dart'
    as android;
import 'package:webview_platform_interface/webview_platform_interface.dart'
    as win;

/// What an [EmbeddedPage] tells to the widget that shows it.
class EmbeddedPageEvents {
  const EmbeddedPageEvents({
    required this.allows,
    required this.onLeave,
    required this.onReady,
    required this.onMessage,
    required this.onFailed,
    required this.onFullscreen,
  });

  /// Whether the page can go to this address by itself.
  final bool Function(Uri address) allows;

  /// A link to an address that it cannot go to.
  final void Function(Uri address) onLeave;
  final VoidCallback onReady;

  /// What the page says with `Fedi3.postMessage`.
  final void Function(String message) onMessage;
  final VoidCallback onFailed;

  /// The page wants the whole screen for the given widget, or for its own one
  /// when that is null. Called without [leave] when it gives the screen back.
  final void Function(Widget? content, {VoidCallback? leave}) onFullscreen;
}

/// A web page inside the app, drawn by the web view of the system: the one of
/// Android, of Apple, or WebView2 on Windows. Linux has none, because the only
/// one is as large as a browser.
abstract class EmbeddedPage {
  static bool get available =>
      debugCreate != null || Platform.isAndroid || _apple || Platform.isWindows;

  static final bool _apple = Platform.isIOS || Platform.isMacOS;

  @visibleForTesting
  static EmbeddedPage Function(EmbeddedPageEvents events)? debugCreate;

  static EmbeddedPage create(EmbeddedPageEvents events) =>
      debugCreate?.call(events) ??
      (Platform.isWindows ? _WindowsPage(events) : _MobilePage(events));

  Future<void> open(Uri address, {required Map<String, String> headers});
  Future<void> run(String script);
  Widget view();
  Future<void> dispose();
}

class _MobilePage implements EmbeddedPage {
  _MobilePage(this._events);

  final EmbeddedPageEvents _events;
  final _controller = web.WebViewController();

  @override
  Future<void> open(Uri address, {required Map<String, String> headers}) async {
    final platform = _controller.platform;
    if (platform is android.AndroidWebViewController) {
      await platform.setMediaPlaybackRequiresUserGesture(false);
      await platform.setCustomWidgetCallbacks(
        onShowCustomWidget: (content, leave) =>
            _events.onFullscreen(content, leave: leave),
        onHideCustomWidget: () => _events.onFullscreen(null),
      );
    }
    await _controller.setJavaScriptMode(web.JavaScriptMode.unrestricted);
    await _controller.addJavaScriptChannel('Fedi3',
        onMessageReceived: (message) => _events.onMessage(message.message));
    await _controller.setNavigationDelegate(web.NavigationDelegate(
      onNavigationRequest: (request) =>
          !request.isMainFrame || _stays(_events, request.url)
              ? web.NavigationDecision.navigate
              : web.NavigationDecision.prevent,
      onPageFinished: (_) => _events.onReady(),
      onWebResourceError: (error) {
        if (error.isForMainFrame ?? false) _events.onFailed();
      },
    ));
    await _controller.loadRequest(address, headers: headers);
  }

  @override
  Future<void> run(String script) => _controller.runJavaScript(script);

  @override
  Widget view() => web.WebViewWidget(controller: _controller);

  /// The web view goes away with the memory of its controller, which can take
  /// minutes: until then the page would go on playing.
  @override
  Future<void> dispose() => _controller.loadRequest(Uri.parse('about:blank'));
}

class _WindowsPage implements EmbeddedPage {
  _WindowsPage(this._events);

  final EmbeddedPageEvents _events;
  final _controller = win.WindowsWebViewController(
    const win.WindowsWebViewControllerCreationParams(
      mediaPlaybackPolicy:
          win.WebViewMediaPlaybackPolicy.allowWithoutUserGesture,
      browserAcceleratorKeysEnabled: false,
      downloadsEnabled: false,
    ),
  );

  @override
  Future<void> open(Uri address, {required Map<String, String> headers}) async {
    await _controller.setJavaScriptMode(win.JavaScriptMode.unrestricted);
    await _controller.addJavaScriptChannel(win.JavaScriptChannelParams(
      name: 'Fedi3',
      onMessageReceived: (message) => _events.onMessage(message.message),
    ));
    final navigation = win.WindowsNavigationDelegate(
        const win.PlatformNavigationDelegateCreationParams());
    await navigation.setOnNavigationRequest((request) =>
        !request.isMainFrame || _stays(_events, request.url)
            ? win.NavigationDecision.navigate
            : win.NavigationDecision.prevent);
    await navigation.setOnPageFinished((_) => _events.onReady());
    await navigation.setOnWebResourceError((error) {
      if (error.isForMainFrame ?? false) _events.onFailed();
    });
    await _controller.setPlatformNavigationDelegate(navigation);
    await _controller.setFullscreenDelegate(win.WebViewFullscreenDelegate(
      onEnter: (request) => _events.onFullscreen(request.content,
          leave: () => unawaited(request.exit())),
      onExit: () => _events.onFullscreen(null),
    ));
    await _controller
        .loadRequest(win.LoadRequestParams(uri: address, headers: headers));
  }

  @override
  Future<void> run(String script) => _controller.runJavaScript(script);

  @override
  Widget view() => Builder(
      builder: win.WindowsWebViewWidget(
              win.PlatformWebViewWidgetCreationParams(controller: _controller))
          .build);

  @override
  Future<void> dispose() => _controller.dispose();
}

bool _stays(EmbeddedPageEvents events, String url) {
  final address = Uri.tryParse(url);
  if (address == null) return false;
  if (url == 'about:blank' || events.allows(address)) return true;
  events.onLeave(address);
  return false;
}
