/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_local_notifications/flutter_local_notifications.dart';

import '../l10n/l10n_ext.dart';
import 'call/call_platform.dart';
import 'incoming_call_notifications.dart';
import 'rung_call.dart';

class NotificationService {
  NotificationService._();

  static final FlutterLocalNotificationsPlugin _plugin =
      FlutterLocalNotificationsPlugin();
  static bool _ready = false;
  static final _taps = StreamController<String>.broadcast();
  static Stream<String> get taps => _taps.stream;
  static String? pendingThread;
  static void _onTap(NotificationResponse response) {
    final thread = response.payload;
    if (thread == null || thread.isEmpty || thread.length > 512) return;
    pendingThread = thread;
    _taps.add(thread);
  }

  static Future<void>? _starting;

  /// Connects to the notifications of the system. The interface does not wait
  /// for it: on Linux a desktop without them answers only after seconds. A
  /// notification that comes meanwhile waits and is then shown.
  static Future<void> init() => _starting ??= _init();

  static Future<bool> _isReady() async {
    await _starting;
    return _ready;
  }

  static Future<void> _init() async {
    const android = AndroidInitializationSettings('@drawable/ic_notification');
    const darwin = DarwinInitializationSettings();
    const linux = LinuxInitializationSettings(defaultActionName: 'Open');
    const settings = InitializationSettings(
      android: android,
      iOS: darwin,
      macOS: darwin,
      linux: linux,
    );
    try {
      await _plugin
          .initialize(
              settings: settings, onDidReceiveNotificationResponse: _onTap)
          .timeout(const Duration(seconds: 3));
      _ready = true;
      if (Platform.isAndroid) {
        // Channels keep the sound they were created with; drop the previous
        // generation so the Discord tones take effect on upgraded installs.
        final android = _plugin.resolvePlatformSpecificImplementation<
            AndroidFlutterLocalNotificationsPlugin>();
        await android?.deleteNotificationChannel(
            channelId: 'fedi3_activity_v2');
        await android?.deleteNotificationChannel(channelId: 'fedi3_chat_v2');
        await android?.deleteNotificationChannel(channelId: 'fedi3_call_v2');
      }
      final launch = await _plugin.getNotificationAppLaunchDetails();
      if (launch?.didNotificationLaunchApp ?? false) {
        final response = launch?.notificationResponse;
        if (response != null) _onTap(response);
      }
    } catch (_) {
      // Missing D-Bus/notification daemon must not prevent startup.
      _ready = false;
    }
  }

  /// Whether Android shows the notifications of the app. True when it does not
  /// say.
  static Future<bool> allowed() async {
    if (!Platform.isAndroid) return true;
    try {
      return await _plugin
              .resolvePlatformSpecificImplementation<
                  AndroidFlutterLocalNotificationsPlugin>()
              ?.areNotificationsEnabled() ??
          true;
    } catch (_) {
      return true;
    }
  }

  /// Asks Android to show notifications. True when it does.
  static Future<bool> requestPermission() async {
    if (!Platform.isAndroid) return true;
    try {
      return await _plugin
              .resolvePlatformSpecificImplementation<
                  AndroidFlutterLocalNotificationsPlugin>()
              ?.requestNotificationsPermission() ??
          false;
    } catch (error) {
      debugPrint('Notifications not asked for: $error');
      return false;
    }
  }

  static Future<void> showActivityNotification(
      {required String title, required String body}) async {
    if (!await _isReady()) return;
    const details = NotificationDetails(
      android: AndroidNotificationDetails(
        'fedi3_activity_v3',
        'Activity',
        channelDescription: 'Timeline activity',
        importance: Importance.defaultImportance,
        priority: Priority.defaultPriority,
        sound: RawResourceAndroidNotificationSound('fedi3_activity'),
      ),
      linux: LinuxNotificationDetails(),
      macOS: DarwinNotificationDetails(),
      iOS: DarwinNotificationDetails(),
    );
    try {
      if (Platform.isAndroid) {
        final allowed = await _plugin
            .resolvePlatformSpecificImplementation<
                AndroidFlutterLocalNotificationsPlugin>()
            ?.areNotificationsEnabled();
        if (allowed == false) return;
      }
      await _plugin.show(
          id: 1002, title: title, body: body, notificationDetails: details);
    } catch (_) {/* Notification service may disappear after initialization. */}
  }

  static Future<void> showChatNotification(
      {required String title, required String body, String? threadId}) async {
    if (!await _isReady()) return;
    const details = NotificationDetails(
      android: AndroidNotificationDetails(
        'fedi3_chat_v3',
        'Chat',
        channelDescription: 'Chat messages',
        importance: Importance.high,
        priority: Priority.high,
        sound: RawResourceAndroidNotificationSound('fedi3_chat'),
      ),
      linux: LinuxNotificationDetails(),
      macOS: DarwinNotificationDetails(),
      iOS: DarwinNotificationDetails(),
    );
    try {
      if (Platform.isAndroid) {
        final allowed = await _plugin
            .resolvePlatformSpecificImplementation<
                AndroidFlutterLocalNotificationsPlugin>()
            ?.areNotificationsEnabled();
        if (allowed == false) return;
      }
      await _plugin.show(
          id: 1001,
          title: title,
          body: body,
          notificationDetails: details,
          payload: threadId);
    } catch (_) {/* Notification service may disappear after initialization. */}
  }

  /// Rings for an incoming call while the app is in the background. The tap
  /// brings the app forward and the shell then shows its call prompt.
  ///
  /// A call that rang already comes back without sound and does not open the
  /// app: on a locked phone it would do so over and over.
  static Future<void> showCallNotification(
      {required String title,
      required String body,
      required String callId}) async {
    if (!await _isReady()) return;
    final again = await RungCall.again(callId);
    final details = NotificationDetails(
      android: AndroidNotificationDetails(
        'fedi3_call_v3',
        'Calls',
        channelDescription: 'Incoming calls',
        importance: Importance.max,
        priority: Priority.max,
        category: AndroidNotificationCategory.call,
        timeoutAfter: 60000,
        fullScreenIntent: !again,
        silent: again,
        sound: const RawResourceAndroidNotificationSound('fedi3_call'),
      ),
      linux: const LinuxNotificationDetails(),
      macOS: const DarwinNotificationDetails(),
      iOS: const DarwinNotificationDetails(),
    );
    try {
      if (Platform.isAndroid) {
        final allowed = await _plugin
            .resolvePlatformSpecificImplementation<
                AndroidFlutterLocalNotificationsPlugin>()
            ?.areNotificationsEnabled();
        if (allowed == false) return;
      }
      if (!again) await CallPlatform.expectOnLock();
      await _plugin.show(
          id: 1004, title: title, body: body, notificationDetails: details);
    } catch (e) {
      debugPrint('[bg] showCall error: $e');
    }
  }

  /// Tells of a call that nobody answered. The tap opens its chat.
  static Future<void> showMissedCall(IncomingCall call) async {
    if (!await _isReady()) return;
    final l10n = systemLocalizations();
    final details = NotificationDetails(
      android: AndroidNotificationDetails(
        'fedi3_missed_call',
        'Missed calls',
        channelDescription: 'Calls that were not answered',
        importance: Importance.high,
        priority: Priority.high,
        category: AndroidNotificationCategory.missedCall,
        // One for each chat: the last call takes the place of the one before.
        tag: call.threadId,
        when: call.at.millisecondsSinceEpoch,
        sound: const RawResourceAndroidNotificationSound('fedi3_activity'),
      ),
      linux: const LinuxNotificationDetails(),
      macOS: const DarwinNotificationDetails(),
      iOS: const DarwinNotificationDetails(),
    );
    try {
      await _plugin.show(
          id: 1005,
          title: call.title,
          body: call.isVideo ? l10n.callMissedVideo : l10n.callMissed,
          notificationDetails: details,
          payload: call.threadId);
    } catch (error) {
      debugPrint('[call] missed call not shown: $error');
    }
  }

  static Future<void> cancelCallNotification() async {
    if (!await _isReady()) return;
    try {
      await _plugin.cancel(id: 1004);
    } catch (_) {}
  }
}
