/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
// The surface can only be sized through the Android controller itself.
// ignore: implementation_imports
import 'package:media_kit_video/src/video_controller/android_video_controller/real.dart';

import 'libmpv.dart';
import 'user_activity.dart';

/// Creates the player of every video shown by the app.
///
/// Phones record portrait videos as landscape pictures plus a rotation. The
/// software renderer of libmpv (up to 0.41 at least), used on computers without
/// a usable GPU context, says it can rotate but does not: it crops the picture
/// with the sizes swapped and aborts the whole app. On desktop the picture is
/// therefore turned by a filter, before it reaches the renderer.
Player createVideoPlayer({
  PlayerConfiguration configuration = const PlayerConfiguration(),
}) {
  // Loading the video library takes time and memory: the first player does it,
  // not the start of the app.
  MediaKit.ensureInitialized(libmpv: loadedLibmpv());
  final player = Player(configuration: configuration);
  final native = player.platform;
  // Watching counts as using the app.
  player.stream.playing.listen(
    (playing) => UserActivity.setPlaying(player, playing),
    onDone: () => UserActivity.setPlaying(player, false),
  );
  if (Platform.isAndroid && native is NativePlayer) {
    _EngineShutdown.instance.watch(native);
  }
  if ((Platform.isLinux || Platform.isWindows) && native is NativePlayer) {
    var observing = false;
    Future<void> set(String name, String value) =>
        native.setProperty(name, value, waitForInitialization: false);
    // Runs before each file is opened, so no frame can come first.
    native.onLoadHooks.add(() async {
      await set('video-rotate', 'no');
      await set('vf', '');
      // media_kit draws from the thread that draws the whole app on Linux (it
      // sets this by itself on Windows). By default libmpv holds that thread
      // until each frame is due, which leaves no time to scroll or animate.
      if (Platform.isLinux) await set('video-timing-offset', '0');
      if (Platform.isLinux) {
        // Without a working sound system libmpv falls back on SDL, which is one
        // for the whole process: with several players, as in the reels, one
        // that closes takes it away from one that opens and the app crashes.
        // libmpv refuses a list with an output it does not know, and keeps the
        // one before: older builds have no PipeWire.
        await set('ao', 'pulse,alsa');
        await set('ao', 'pipewire,pulse,alsa,jack');
        // Its decoders (VDPAU, CUDA) come from the driver of the computer and
        // run inside the app, once per player: the processor is enough here.
        if (hasNvidiaDriver()) await set('hwdec', 'no');
      }
      if (observing) return;
      observing = true;
      await native.observeProperty(
        'current-tracks/video/demux-rotation',
        (value) async {
          final filter = rotationFilter(int.tryParse(value) ?? 0);
          if (filter.isEmpty) return;
          // The filter needs pictures in system memory.
          await set('hwdec', 'no');
          await set('vf', filter);
        },
        waitForInitialization: false,
      );
    });
  }
  return player;
}

/// Whether the NVIDIA driver is loaded. [root] is for tests.
@visibleForTesting
bool hasNvidiaDriver({String root = ''}) =>
    File('$root/proc/driver/nvidia/version').existsSync() ||
    Directory('$root/sys/module/nvidia').existsSync();

/// Emits when [player] cannot open or play its file.
///
/// `Player.stream.error` leaves out the fatal messages of mpv, such as the one
/// for a file without any video or sound.
Stream<void> playbackFailures(Player player) =>
    player.stream.log.where((entry) =>
        entry.level == 'fatal' ||
        (entry.level == 'error' &&
            const {'cplayer', 'stream', 'file'}.contains(entry.prefix)));

/// Lets a server take its time before [player] gives up. A shared video keeps
/// it waiting for what comes much later in the video.
Future<void> waitLonger(Player player) async {
  final native = player.platform;
  if (native is NativePlayer) await native.setProperty('network-timeout', '60');
}

/// Gives the picture its size before a segmented video opens, on Android.
///
/// Otherwise the surface takes it when the first frame is there, and the player
/// seeks to where it is to draw on the new one. In a segmented video that has
/// just started, that seek ends one segment later and the beginning is lost.
Future<void> prepareSurface(
  VideoController controller, {
  required int width,
  required int height,
}) async {
  if (!Platform.isAndroid) return;
  final surface = await controller.platform.future;
  if (surface is! AndroidVideoController) return;
  bool ready() =>
      surface.rect.value?.width == width &&
      surface.rect.value?.height == height;
  if (ready()) return;
  await const MethodChannel('com.alexmercerind/media_kit_video').invokeMethod(
    'VideoOutputManager.SetSurfaceSize',
    {
      'handle': '${await controller.player.handle}',
      'width': '$width',
      'height': '$height',
    },
  );
  for (var i = 0; i < 20 && !ready(); i++) {
    await Future<void>.delayed(const Duration(milliseconds: 25));
  }
  // The seek to the current position is the last thing done under this lock.
  await surface.lock.synchronized(() {});
}

/// mpv filter that turns the picture clockwise by [degrees].
String rotationFilter(int degrees) => switch (degrees % 360) {
      90 => 'lavfi=[transpose=clock]',
      180 => 'lavfi=[hflip,vflip]',
      270 => 'lavfi=[transpose=cclock]',
      _ => '',
    };

/// Android can destroy the interface, and the Dart code with it, while the
/// process goes on for the notifications. A player left open keeps calling back
/// into code that is gone, which crashes the app when the next video opens.
class _EngineShutdown with WidgetsBindingObserver {
  _EngineShutdown._() {
    WidgetsBinding.instance.addObserver(this);
  }

  static final _EngineShutdown instance = _EngineShutdown._();

  final Set<NativePlayer> _players = {};

  void watch(NativePlayer player) {
    _players.add(player);
    player.release.add(() async {
      _players.remove(player);
    });
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.detached) return;
    // The last code that runs before the engine goes away: nothing here waits.
    for (final player in _players) {
      closeAbandonedPlayer(player);
    }
    _players.clear();
  }
}

/// Cuts the callbacks of [player] and tells libmpv to stop, without waiting.
@visibleForTesting
void closeAbandonedPlayer(NativePlayer player) {
  if (player.ctx == nullptr) return;
  player.mpv.mpv_set_wakeup_callback(player.ctx, nullptr, nullptr);
  final quit = 'quit'.toNativeUtf8();
  final command = calloc<Pointer<Utf8>>(2);
  command[0] = quit;
  player.mpv.mpv_command_async(player.ctx, 0, command.cast());
  calloc
    ..free(command)
    ..free(quit);
}
