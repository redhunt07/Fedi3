/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:visibility_detector/visibility_detector.dart';

import '../../services/embedded_page.dart';
import '../../services/user_activity.dart';
import '../utils/open_url.dart';

/// A video of YouTube in the player that YouTube gives to other apps.
///
/// Its terms ask for that player, whole and with nothing over it, at least 200
/// points wide and tall, and want to know which app shows it: without that
/// header it answers with the error 153. It is only loaded for a video that was
/// tapped, in the version that waits to track who watches.
class YouTubePlayer extends StatefulWidget {
  const YouTubePlayer({super.key, required this.id, required this.onFailed});

  final String id;

  /// The player cannot be shown on this device.
  final VoidCallback onFailed;

  static bool get available => EmbeddedPage.available;

  static const _site = 'www.youtube-nocookie.com';
  static const _app = 'https://org.fedi3.client';

  static Uri address(String id) => Uri.https(_site, '/embed/$id',
      const {'autoplay': '1', 'playsinline': '1', 'rel': '0'});

  @override
  State<YouTubePlayer> createState() => _YouTubePlayerState();
}

class _YouTubePlayerState extends State<YouTubePlayer> {
  late final EmbeddedPage _page;
  final Key _visibilityKey = UniqueKey();
  Route<void>? _fullscreen;

  /// The page itself gave the screen back.
  bool _left = false;
  bool _playing = false;

  /// The page is in the full screen, and not here.
  bool _moved = false;

  /// Only one plays at a time.
  static _YouTubePlayerState? _last;

  static const _tellPlaying = '''
(() => {
  const find = () => {
    const video = document.querySelector('video');
    if (!video) return setTimeout(find, 500);
    const tell = () =>
        Fedi3.postMessage(video.paused || video.ended ? 'paused' : 'playing');
    for (const name of ['playing', 'pause', 'ended']) {
      video.addEventListener(name, tell);
    }
    tell();
  };
  find();
})();
''';

  @override
  void initState() {
    super.initState();
    _page = EmbeddedPage.create(EmbeddedPageEvents(
      allows: (address) =>
          address.host == YouTubePlayer._site &&
          address.path.startsWith('/embed/'),
      onLeave: (address) => unawaited(openUrlExternal('$address')),
      onReady: () => _run(_tellPlaying),
      onMessage: (message) => _heard(message == 'playing'),
      onFailed: _fail,
      onFullscreen: _turn,
    ));
    _open();
  }

  Future<void> _open() async {
    try {
      await _page.open(YouTubePlayer.address(widget.id),
          headers: const {'Referer': YouTubePlayer._app});
    } catch (error) {
      // No WebView2 on this Windows, or the web view of Android is turned off.
      debugPrint('YouTube player not opened: $error');
      _fail();
    }
  }

  void _fail() {
    if (mounted) widget.onFailed();
  }

  void _run(String script) =>
      unawaited(_page.run(script).catchError((Object _) {}));

  void _pause() => _run("document.querySelector('video')?.pause();");

  void _heard(bool playing) {
    if (!mounted) return;
    _playing = playing;
    UserActivity.setPlaying(this, playing);
    if (!playing) return;
    final last = _last;
    if (last != null && last != this && last.mounted) last._pause();
    _last = this;
  }

  void _turn(Widget? content, {VoidCallback? leave}) {
    if (!mounted) return;
    if (leave == null) {
      final route = _fullscreen;
      if (route == null) return;
      _left = true;
      if (route.isActive) Navigator.of(context).removeRoute(route);
      return;
    }
    if (_fullscreen != null) return;
    _left = false;
    final route = _fullscreen = MaterialPageRoute<void>(
      fullscreenDialog: true,
      builder: (_) => _FullscreenPage(child: content ?? _page.view()),
    );
    setState(() => _moved = content == null);
    unawaited(Navigator.of(context).push(route));
    unawaited(route.completed.then((_) {
      _fullscreen = null;
      // The page does not know of the back button.
      if (!_left) leave();
      if (mounted) setState(() => _moved = false);
    }));
  }

  @override
  void dispose() {
    VisibilityDetectorController.instance.forget(_visibilityKey);
    UserActivity.setPlaying(this, false);
    if (_last == this) _last = null;
    unawaited(_page.dispose().catchError((Object _) {}));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return VisibilityDetector(
      key: _visibilityKey,
      onVisibilityChanged: (info) {
        if (info.visibleFraction < 0.1 && _playing && _fullscreen == null) {
          _pause();
        }
      },
      child: LayoutBuilder(
        builder: (context, box) => SizedBox(
          width: double.infinity,
          height: max(200, box.maxWidth * 9 / 16),
          child: ColoredBox(
            color: Colors.black,
            child: _moved ? null : _page.view(),
          ),
        ),
      ),
    );
  }
}

class _FullscreenPage extends StatefulWidget {
  const _FullscreenPage({required this.child});

  final Widget child;

  @override
  State<_FullscreenPage> createState() => _FullscreenPageState();
}

class _FullscreenPageState extends State<_FullscreenPage> {
  @override
  void initState() {
    super.initState();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
  }

  @override
  void dispose() {
    SystemChrome.setEnabledSystemUIMode(
      SystemUiMode.manual,
      overlays: SystemUiOverlay.values,
    );
    super.dispose();
  }

  @override
  Widget build(BuildContext context) =>
      Scaffold(backgroundColor: Colors.black, body: widget.child);
}
