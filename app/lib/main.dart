/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io' show Directory, Platform;
import 'dart:ui' show DartPluginRegistrant, PlatformDispatcher;

import 'package:file_selector_platform_interface/file_selector_platform_interface.dart';
import 'package:path_provider/path_provider.dart';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:media_kit/media_kit.dart';

import 'state/app_state.dart';
import 'state/prefs_store.dart';
import 'state/config_store.dart';
import 'ui/app_root.dart';
import 'ui/utils/chat_preview.dart';
import 'core/core_api.dart';
import 'core/fedi3_core.dart' show CorePowerMode;
import 'l10n/l10n_ext.dart';
import 'model/chat_models.dart';
import 'services/android_file_picker.dart';
import 'services/android_push.dart';
import 'services/app_lock.dart';
import 'services/recents_privacy.dart';
import 'services/core_event_stream.dart';
import 'services/call_activity_marker.dart';
import 'services/desktop_badge.dart';
import 'services/desktop_tray.dart';
import 'services/incoming_call_notifications.dart';
import 'services/libmpv.dart';
import 'services/notification_service.dart';
import 'services/background_presence.dart';
import 'services/background_wake.dart';
import 'services/relay_spool_poller.dart';
import 'services/screen_reader.dart';
import 'state/peer_presence_store.dart';
import 'services/mobile_push_service.dart';
import 'services/telemetry_service.dart';

Future<void> main(List<String> args) async {
  await runZonedGuarded(() async {
    WidgetsFlutterBinding.ensureInitialized();
    // A frozen UI reports "not responding" without any clue. Logging only the
    // frames that blew the budget points at the real culprit (build or raster)
    // instead of guessing.
    SchedulerBinding.instance.addTimingsCallback((timings) {
      for (final t in timings) {
        if (t.totalSpan.inMilliseconds >= 120) {
          debugPrint('[frame] build=${t.buildDuration.inMilliseconds}ms '
              'raster=${t.rasterDuration.inMilliseconds}ms '
              'total=${t.totalSpan.inMilliseconds}ms');
        }
      }
    });
    if (kDebugMode) debugPrint('[startup] binding ready');
    if (Platform.isAndroid) FileSelectorPlatform.instance = AndroidFilePicker();
    // D6/H-55: media_kit ships libmpv on Linux too, so it must always be
    // initialized. A failure here must not prevent the app from starting.
    try {
      MediaKit.ensureInitialized(libmpv: loadedLibmpv());
    } catch (_) {
      // Media playback will degrade gracefully; the rest of the app works.
    }
    if (kDebugMode) debugPrint('[startup] media_kit done');
    await NotificationService.init();
    if (kDebugMode) debugPrint('[startup] notifications done');
    // Android exposes no HOME directory, so both the config store and the Rust
    // core must be pointed at the app support directory explicitly.
    String? coreDataDirBase;
    if (Platform.isAndroid) {
      final support = await getApplicationSupportDirectory();
      final sep = Platform.pathSeparator;
      ConfigStore.useBaseDirectory(Directory('${support.path}${sep}config'));
      coreDataDirBase = '${support.path}${sep}core';
    }
    final appState = await AppState.load();
    appState.useCoreDataDirBase(coreDataDirBase);
    if (kDebugMode) debugPrint('[startup] app state loaded');
    try {
      await MobilePushService.instance.initialize(appState);
    } catch (_) {}
    AndroidPush.instance.start(appState);
    if (kDebugMode) debugPrint('[startup] push service done');
    await TelemetryService.init(() => appState.prefs);
    if (kDebugMode) debugPrint('[startup] telemetry done, runApp');

    FlutterError.onError = (details) {
      FlutterError.presentError(details);
      TelemetryService.record(
        'flutter_error',
        details.exceptionAsString(),
        data: {'stack': details.stack?.toString()},
      );
    };
    PlatformDispatcher.instance.onError = (error, stack) {
      TelemetryService.record(
        'platform_error',
        error.toString(),
        data: {'stack': stack.toString()},
      );
      return true;
    };

    AppLock.instance.load();
    RecentsPrivacy(AppLock.instance).start();
    unawaited(ScreenReader.watch());
    runApp(ScreenReaderScope(child: AppRoot(appState: appState)));
    // Keep a release-visible, non-sensitive marker for Android cold-start checks.
    if (Platform.isAndroid) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        debugPrint('Fedi3 first frame ready');
      });
    }
    // Desktop: closing the window hides the app in the tray, the core keeps
    // running; the tray menu restores it or quits for real (stopping the core).
    // The native tray is created only after the first frame: initializing it
    // before runApp leaves the GTK window without a painted surface here.
    // FEDI3_NO_TRAY=1 keeps the plain window for debugging the desktop shell.
    WidgetsBinding.instance
        .addPostFrameCallback((_) => DesktopBadge.follow(appState));
    if (Platform.environment['FEDI3_NO_TRAY'] != '1') {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        unawaited(DesktopTray.initialize(
          locale: appState.prefs.flutterLocale,
          onQuit: () async {
            try {
              await PeerPresenceStore.instance.leave(PresenceStatus.offline);
              await appState.stopCore().timeout(const Duration(seconds: 20));
            } catch (_) {}
          },
        ));
      });
    }
  }, (error, stack) {
    TelemetryService.record(
      'zone_error',
      error.toString(),
      data: {'stack': stack.toString()},
      force: kDebugMode,
    );
  });
}

/// Entry point for the Android keep-alive service engine.
///
/// Push-only mode: the service does not keep the Rust core or the P2P swarm
/// alive while the phone is idle. It polls the relay's chat spool over HTTPS;
/// when new items exist it starts the core, lets it sync and show the real
/// notifications (chat previews, incoming calls, activity), then stops it
/// again after a quiet period. Accounts without a relay (P2P-only) keep the
/// core running, because there is no relay spool to poll.
@pragma('vm:entry-point')
Future<void> backgroundMain() async {
  WidgetsFlutterBinding.ensureInitialized();
  DartPluginRegistrant.ensureInitialized();
  await NotificationService.init();
  if (!Platform.isAndroid) return;
  final support = await getApplicationSupportDirectory();
  final sep = Platform.pathSeparator;
  ConfigStore.useBaseDirectory(Directory('${support.path}${sep}config'));
  final appState = await AppState.load(watchdogEnabled: false);
  appState.useCoreDataDirBase('${support.path}${sep}core');
  final cfg = appState.config;
  debugPrint('[bg] cfg=${cfg != null}');
  if (cfg == null) return;
  final l10n = systemLocalizations();
  final lastChatSeen = appState.prefs.lastChatSeenMs;

  StreamSubscription<CoreEvent>? events;
  IncomingCallNotifications? calls;
  Timer? quiet;
  Timer? hardStop;
  Timer? finish;
  var coreUp = false;
  var starting = false;
  // Waiting for news that may not be shown would only use the battery.
  final silent = !await NotificationService.allowed();

  late final void Function() armQuiet;
  late final void Function() armHardStop;
  late final RelaySpoolPoller poller;
  late final Future<void> Function({bool force}) stopBackgroundCore;
  late final Future<bool> Function() leaveCoreToUi;
  late final void Function() armFinish;

  armQuiet = () {
    quiet?.cancel();
    quiet = Timer(const Duration(seconds: 30), () {
      // The core tells whether the call was answered on another device.
      if (calls?.waiting ?? false) return armQuiet();
      debugPrint('[bg] quiet fired');
      unawaited(stopBackgroundCore());
    });
  };

  // A wake may keep receiving events (one per synced item), so the quiet timer
  // alone can be re-armed forever. Cap how long a push-only core may stay up;
  // an active call re-arms the cap while its heartbeat stays fresh.
  armHardStop = () {
    hardStop?.cancel();
    hardStop = Timer(const Duration(seconds: 120), () {
      debugPrint('[bg] hard stop fired');
      unawaited(stopBackgroundCore(force: true));
    });
  };

  stopBackgroundCore = ({bool force = false}) async {
    quiet?.cancel();
    quiet = null;
    // The UI isolate owns the call screen; its hold flag is not visible here.
    // The heartbeat file is: while a call is active keep the core (signalling
    // runs in it) and check again after another quiet period.
    if (await CallActivityMarker.isActive()) {
      debugPrint('[bg] call active, keeping core');
      armQuiet();
      if (force) armHardStop();
      return;
    }
    if (await leaveCoreToUi()) return;
    // A cancelled SSE subscription can take a while to unwind; the core must
    // not wait for it forever.
    try {
      await (events?.cancel() ?? Future<void>.value())
          .timeout(const Duration(seconds: 3));
    } catch (_) {}
    events = null;
    calls?.stop();
    calls = null;
    hardStop?.cancel();
    hardStop = null;
    if (coreUp) {
      coreUp = false;
      try {
        await appState.stopCore().timeout(const Duration(seconds: 25));
      } catch (e) {
        debugPrint('[bg] core stop error: $e');
      }
      debugPrint('[bg] core stopped (idle)');
      armFinish();
      await BackgroundWake.release();
    }
  };

  // While the interface is in the foreground it owns the core and delivers
  // everything through its own event stream. The service must then stay out of
  // the way: starting, adopting or stopping a core would make the two fight
  // over the single Rust process and cycle it (presence drops, calls miss).
  // Null means the app is closed (no interface isolate) — the service owns the
  // core then.
  Future<bool> uiOwnsCore() async =>
      (await BackgroundPresence.probe())?.foreground ?? false;

  // The user opened the app, perhaps from our own notification, and it took up
  // the core that runs here. Stopping it would leave an open chat without its
  // messages until the app started another one.
  leaveCoreToUi = () async {
    if (!poller.enabled || !coreUp || !await uiOwnsCore()) return false;
    quiet?.cancel();
    quiet = null;
    hardStop?.cancel();
    hardStop = null;
    calls?.stop();
    calls = null;
    unawaited(events?.cancel());
    events = null;
    coreUp = false;
    appState.leaveCore();
    // The app said so when it opened, perhaps before the core was ready here.
    appState.setPowerMode(CorePowerMode.foreground);
    debugPrint('[bg] core left to the app');
    armFinish();
    await BackgroundWake.release();
    return true;
  };

  // With push there is nothing to wait for: the service ends once the core is
  // down, and the next wakeup starts it. Without push it stays, and asks again
  // only after it had something to do.
  armFinish = () {
    finish?.cancel();
    finish = Timer(const Duration(seconds: 30), () async {
      // The end of the core arms it again.
      if (coreUp || starting) return;
      if (await uiOwnsCore() ||
          await CallActivityMarker.isActive() ||
          await appState.probeCoreHealth()) {
        return armFinish();
      }
      await BackgroundWake.finish(silent: silent);
    });
  };

  Future<void> showPendingActivityAlerts() async {
    if (await CoreApi(config: cfg).claimNotificationAlerts() == 0) return;
    await NotificationService.showActivityNotification(
        title: l10n.activityNotificationTitle,
        body: l10n.activityNotificationBody);
  }

  Future<void> startBackgroundCore({bool pushOnly = true}) async {
    if (starting) throw StateError("Core startup pending");
    final wasUp = coreUp;
    starting = true;
    try {
      // Before the start: its first round of work follows the profile.
      appState.setPowerMode(CorePowerMode.background);
      if (!await appState.ensureCoreRunning()) {
        throw StateError(appState.lastError ?? "Background core did not start");
      }
      coreUp = true;
      if (await leaveCoreToUi()) return;
      appState.setPowerMode(CorePowerMode.background);
      calls ??= IncomingCallNotifications(
        api: CoreApi(config: cfg),
        selfActor:
            '${cfg.publicBaseUrl.replaceFirst(RegExp(r'/$'), '')}/users/${cfg.username}',
        onInvite: (call) => NotificationService.showCallNotification(
          title: l10n.callIncoming,
          body: call.title,
          callId: call.callId,
        ),
        onEnded: NotificationService.cancelCallNotification,
        onMissed: NotificationService.showMissedCall,
      )..start();
      events ??= CoreEventStream(config: cfg)
          .stream(background: true, reconnect: true)
          .listen((ev) async {
        // The app in view shows it by itself.
        if (await leaveCoreToUi()) return;
        if (pushOnly && coreUp) armQuiet();
        if (ev.kind == 'notification') {
          try {
            await showPendingActivityAlerts();
          } catch (e) {
            debugPrint('[bg] activity alert deferred: $e');
          }
        } else if (ev.kind == 'chat' && ev.activityType == 'call') {
          await calls?.poll();
        } else if (ev.kind == 'chat' &&
            (ev.activityType == 'message' || ev.activityType == 'system') &&
            ev.tsMs > lastChatSeen) {
          // The app changes them while this service runs.
          final muted = (await PrefsStore.load()).prefs.mutedChats;
          if (muted.contains(ev.activityId)) return;
          var body = l10n.chatNewMessageBody;
          try {
            final threads =
                await CoreApi(config: cfg).fetchChatThreads(limit: 20);
            final items = (threads['items'] as List?) ?? const <dynamic>[];
            for (final item in items.whereType<Map<String, dynamic>>()) {
              if (item['thread_id'] != ev.activityId) continue;
              final peers =
                  (item['peer_usernames'] as List?)?.cast<String>() ?? const [];
              // With the app locked, the text is not shown outside of it.
              final preview = AppLock.instance.enabledOnDisk
                  ? l10n.chatNewMessageBody
                  : chatThreadPreview(l10n, ChatThreadItem.fromJson(item)) ??
                      l10n.chatNewMessageBody;
              final title = (item['title'] as String?) ?? '';
              final who = title.isNotEmpty
                  ? title
                  : (peers.isNotEmpty ? '@${peers.first}' : '');
              if (who.isNotEmpty || preview.isNotEmpty) {
                body = who.isEmpty ? preview : '$who: $preview';
              }
              break;
            }
          } catch (_) {
            // Keep the generic body when the thread list is unavailable.
          }
          await NotificationService.showChatNotification(
            title: l10n.chatTitle,
            body: body,
            threadId: ev.activityId,
          );
        }
      }, onError: (_) {
        unawaited(stopBackgroundCore());
      });
      try {
        await showPendingActivityAlerts();
      } catch (e) {
        debugPrint('[bg] activity alert deferred: $e');
      }
      if (pushOnly) {
        armQuiet();
        if (!wasUp) armHardStop();
      }
    } catch (e) {
      debugPrint('[bg] core start failed: $e');
      coreUp = false;
      rethrow;
    } finally {
      starting = false;
    }
  }

  poller = RelaySpoolPoller(
    config: cfg,
    directory: support,
    presence: BackgroundPresence.ask,
    onNewItems: () async {
      if (await uiOwnsCore()) return;
      // Without this the phone sleeps again before the core has started.
      await BackgroundWake.hold(const Duration(seconds: 30));
      await startBackgroundCore();
    },
    onNewNotifications: (cursor) async {
      if (await uiOwnsCore()) return;
      final api = CoreApi(config: cfg);
      await api.refreshAccountState();
      for (var i = 0; i < 30; i++) {
        final profile = await api.fetchAccountProfile();
        if (((profile['cursor'] as num?)?.toInt() ?? 0) >= cursor) {
          await showPendingActivityAlerts();
          return;
        }
        await Future<void>.delayed(const Duration(milliseconds: 500));
      }
      throw TimeoutException('Personal notification sync is still pending');
    },
  );
  if (poller.enabled) {
    if (silent) {
      debugPrint('[bg] notifications are off, nothing to wait for');
    } else {
      BackgroundWake.onAskAgain(() {
        armFinish();
        poller.askAgain();
      });
      await poller.start();
      debugPrint('[bg] push-only spool poller started');
    }
    // Adopt a core left running by a previous engine, a call hold or a race
    // with the UI's stop: the quiet timer drains it and stops it. Without this
    // the orphan core would keep the P2P swarm and the relay tunnel alive.
    // Never adopt while the interface is in the foreground: that core is the
    // interface's own, and stopping it out from under it is what cycled it.
    if (!await uiOwnsCore() && await appState.probeCoreHealth()) {
      debugPrint('[bg] adopting running core');
      await startBackgroundCore();
    }
    // Safety net for cores that appear later (for example a UI engine that
    // died without stopping its core): one loopback probe per minute.
    Timer.periodic(const Duration(seconds: 60), (_) {
      unawaited(() async {
        if (coreUp || starting) return;
        if (await uiOwnsCore()) return;
        if (await appState.probeCoreHealth()) {
          debugPrint('[bg] adopting running core');
          await startBackgroundCore();
        }
      }());
    });
    armFinish();
  } else {
    // P2P-only account: no relay spool to poll, keep the core running.
    await startBackgroundCore(pushOnly: false);
    debugPrint('[bg] P2P-only core started');
  }
}
