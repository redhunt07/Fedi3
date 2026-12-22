import '../services/app_activity.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../core/core_api.dart';
import '../state/app_state.dart';
import '../state/peer_presence_store.dart';
import '../l10n/l10n_ext.dart';
import '../model/core_config.dart';
import '../model/chat_models.dart';
import '../services/core_event_stream.dart';
import '../services/incoming_call_notifications.dart';
import '../services/client_update_service.dart';
import 'screens/client_updates_screen.dart';
import '../services/announcements_service.dart';
import '../services/busy_activity.dart';
import '../services/notification_service.dart';
import '../services/sound_service.dart';
import 'screens/announcements_screen.dart';
import 'screens/compose_screen.dart';
import 'screens/notifications_screen.dart';
import 'screens/chat_thread_screen.dart';
import 'screens/profile_screen.dart';
import 'screens/reels_screen.dart';
import 'screens/relays_screen.dart';
import 'screens/search_screen.dart';
import 'screens/settings_screen.dart';
import 'screens/timelines_screen.dart';
import 'screens/chat_screen.dart';
import 'screens/call_screen.dart';
import 'widgets/fedi3_ui.dart';
import 'widgets/right_sidebar.dart';
import 'theme/ui_tokens.dart';

class Shell extends StatefulWidget {
  const Shell({super.key, required this.appState});

  final AppState appState;

  @override
  State<Shell> createState() => _ShellState();
}

class _ShellState extends State<Shell> with SingleTickerProviderStateMixin {
  int _index = 0;
  final GlobalKey _searchScreenKey = GlobalKey();
  late final List<Widget> _pages;

  /// Reels come last in the page list so the other indexes stay stable.
  late final int _reelsIndex;
  StreamSubscription<CoreEvent>? _chatStream;
  Timer? _chatDebounce;
  Timer? _chatRetry;
  CoreConfig? _chatStreamConfig;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;
  Timer? _updatesTimer;
  Timer? _updatesInitialCheck;
  bool _checkingUpdates = false;
  String? _notifiedUpdate;
  Timer? _announcementsTimer;
  Timer? _announcementsInitialCheck;
  bool _announcementsUnread = false;
  bool _announcementsChecking = false;
  StreamSubscription<String>? _notificationTaps;
  StreamSubscription<CoreEvent>? _activityStream;
  CoreConfig? _activityStreamConfig;
  Timer? _activityDebounce;
  Timer? _callPollTimer;
  ChatCallSignal? _pendingCallSignal;
  StreamSubscription<bool>? _activitySub;
  int _lastCallSignalMs = 0;
  int _lastCallSignalId = 0;
  bool _pollingCalls = false;
  String? _incomingCallId;
  String? _incomingCallFrom;
  Timer? _incomingCallTimer;
  bool _callPromptOpen = false;
  bool _callAnsweredElsewhere = false;
  late final AnimationController _sectionFade = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 220),
    value: 1,
  );

  @override
  void initState() {
    super.initState();
    BusyActivity.depth.addListener(_onBusyChanged);
    _notificationTaps = NotificationService.taps.listen(_openNotifiedThread);
    _activitySub = AppActivity.changes.listen((foreground) {
      // Re-evaluate the poller cadence as soon as the lifecycle changes, so a
      // returning client rings without waiting out a background interval.
      if (_callPollTimer != null) {
        _scheduleCallPoll(immediate: foreground);
      }
      if (!foreground || !mounted) return;
      final pending = _pendingCallSignal;
      if (pending == null) return;
      _pendingCallSignal = null;
      unawaited(NotificationService.cancelCallNotification());
      // Ignore a call that stopped ringing long before the app came back.
      if (DateTime.now().millisecondsSinceEpoch - pending.createdAtMs >
          const Duration(seconds: 120).inMilliseconds) {
        return;
      }
      unawaited(_showGlobalIncomingCall(
        threadId: pending.threadId,
        title: pending.threadTitle.isNotEmpty
            ? pending.threadTitle
            : pending.fromActor.split('/').last,
        media: pending.data['media']?.toString() ?? 'audio',
        signal: pending,
      ));
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final pending = NotificationService.pendingThread;
      if (pending != null) _openNotifiedThread(pending);
      // The startup request can run before the plugin has an activity and is
      // then dropped silently; ask again once the UI is attached so Android 13+
      // actually shows the grant dialog.
      if (Platform.isAndroid) {
        unawaited(NotificationService.requestPermission());
      }
    });
    _pages = <Widget>[
      TimelinesScreen(
        appState: widget.appState,
        onOpenNotifications: _openNotifications,
      ),
      SearchScreen(key: _searchScreenKey, appState: widget.appState),
      ChatScreen(appState: widget.appState),
      NotificationsScreen(appState: widget.appState, active: false),
      RelaysScreen(appState: widget.appState),
      SettingsScreen(appState: widget.appState),
      if (widget.appState.config != null)
        ProfileScreen(
          appState: widget.appState,
          actorUrl: _selfActorUrl(widget.appState.config!),
          onOpenSettings: _openSettings,
        ),
    ];
    _reelsIndex = _pages.length;
    _pages.add(ReelsScreen(appState: widget.appState, active: false));
    _lastRunning = widget.appState.isRunning;
    _appStateListener = () {
      final running = widget.appState.isRunning;
      final cfg = widget.appState.config;
      final configChanged = !identical(_chatStreamConfig, cfg);
      if (!running) {
        _stopChatStream();
        _activityStream?.cancel();
        _activityStream = null;
        _activityDebounce?.cancel();
        _stopCallPolling();
      } else if (running && (!_lastRunning || configChanged)) {
        _startChatStream();
        _startActivityStream();
        _startCallPolling();
      }
      _lastRunning = running;
    };
    widget.appState.addListener(_appStateListener);
    if (widget.appState.isRunning) {
      _startChatStream();
      _startActivityStream();
      _startCallPolling();
    }
    if (kReleaseMode) {
      _updatesInitialCheck =
          Timer(const Duration(seconds: 8), _checkClientUpdates);
      _updatesTimer = AppActivity.periodic(
          const Duration(hours: 6), (_) => _checkClientUpdates());
    }
    _announcementsTimer = AppActivity.periodic(
        const Duration(hours: 6), (_) => _checkAnnouncements());
    _announcementsInitialCheck =
        Timer(const Duration(seconds: 4), _checkAnnouncements);
  }

  Future<void> _checkClientUpdates() async {
    if (_checkingUpdates || !AppActivity.foreground) return;
    _checkingUpdates = true;
    try {
      final update = await ClientUpdateService().check(
          os: Platform.operatingSystem, architecture: clientArchitecture);
      if (!mounted ||
          update == null ||
          !update.available ||
          _notifiedUpdate == update.version.toString()) {
        return;
      }
      _notifiedUpdate = update.version.toString();
      // Calls, lives, stories and reels own the screen: no banner over them.
      if (BusyActivity.busy) {
        _notifiedUpdate = null;
        return;
      }
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
        // With an action a SnackBar persists by default; it must go away.
        persist: false,
        duration: const Duration(seconds: 6),
        content: Text(
            context.l10n.clientUpdatesAvailable(update.version.toString())),
        action: SnackBarAction(
            label: context.l10n.clientUpdatesTitle,
            onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(
                builder: (_) => const ClientUpdatesScreen()))),
      ));
    } catch (_) {
      // An unavailable update server must never interrupt the social client.
    } finally {
      _checkingUpdates = false;
    }
  }

  Future<void> _checkAnnouncements() async {
    if (_announcementsChecking) return;
    _announcementsChecking = true;
    try {
      final update = await AnnouncementsService.checkForUpdates(
        languageCode:
            WidgetsBinding.instance.platformDispatcher.locale.languageCode,
      );
      if (!mounted) return;
      if (update.hasNew) {
        setState(() => _announcementsUnread = true);
        // While a call, live, story or reel is on screen the banner would sit
        // over it; the unread flag keeps it available for the next visit.
        if (BusyActivity.busy) return;
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            // With an action a SnackBar persists by default; it must go away.
            persist: false,
            duration: const Duration(seconds: 6),
            // Floating keeps the banner clear of the compose FAB; a fixed
            // banner overlapped it and stole the "open" tap.
            behavior: SnackBarBehavior.floating,
            margin: const EdgeInsets.fromLTRB(12, 0, 12, 84),
            content: Text(context.l10n.announcementsNewAlert),
            action: SnackBarAction(
              label: context.l10n.announcementsOpen,
              onPressed: _openAnnouncements,
            ),
          ),
        );
      }
    } catch (_) {
      // Offline is fine: the cached copy stays available in the screen.
    } finally {
      _announcementsChecking = false;
    }
  }

  Future<void> _openAnnouncements() async {
    setState(() => _announcementsUnread = false);
    await Navigator.of(context).push(
      MaterialPageRoute<void>(builder: (_) => const AnnouncementsScreen()),
    );
  }

  /// Entering a call, live, story or reel hides any banner already on screen
  /// and publishes the busy presence; leaving restores the chosen status.
  void _onBusyChanged() {
    final busy = BusyActivity.busy;
    if (busy && mounted) ScaffoldMessenger.maybeOf(context)?.clearSnackBars();
    unawaited(PeerPresenceStore.instance.setAutoBusy(busy));
  }

  @override
  void dispose() {
    BusyActivity.depth.removeListener(_onBusyChanged);
    _incomingCallTimer?.cancel();
    _notificationTaps?.cancel();
    _activitySub?.cancel();
    unawaited(SoundService.stopCall());
    _chatStream?.cancel();
    _activityStream?.cancel();
    _activityDebounce?.cancel();
    _chatDebounce?.cancel();
    _chatRetry?.cancel();
    _updatesTimer?.cancel();
    _updatesInitialCheck?.cancel();
    _announcementsTimer?.cancel();
    _announcementsInitialCheck?.cancel();
    _callPollTimer?.cancel();
    widget.appState.removeListener(_appStateListener);
    _sectionFade.dispose();
    super.dispose();
  }

  Future<void> _openNotifiedThread(String threadId) async {
    if (!mounted || !widget.appState.isRunning) return;
    NotificationService.pendingThread = null;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      // Resolve a local thread rather than trusting a URL from the payload.
      await CoreApi(config: cfg)
          .fetchChatMessages(threadId: threadId, limit: 1);
      if (!mounted) return;
      await Navigator.of(context).push(MaterialPageRoute<void>(
          builder: (_) => ChatThreadScreen(
              appState: widget.appState,
              threadId: threadId,
              title: context.l10n.chatTitle)));
    } catch (_) {}
  }

  /// Inbox activity (reactions, follows, mentions) must reach the notification
  /// shade even when the user is on another tab: the notifications screen only
  /// reacts while it is mounted.
  void _startActivityStream() {
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    if (identical(_activityStreamConfig, cfg) && _activityStream != null) {
      return;
    }
    _activityStreamConfig = cfg;
    _activityStream?.cancel();
    _activityStream = CoreEventStream(config: cfg)
        .stream(background: !Platform.isAndroid, reconnect: true)
        .listen((ev) {
      if (!mounted || ev.kind != 'notification') return;
      _activityDebounce?.cancel();
      _activityDebounce = Timer(const Duration(milliseconds: 350), () {
        if (!mounted) return;
        unawaited(_showPendingActivityAlerts());
      });
    }, onError: (_) {}, onDone: () {});
    unawaited(_showPendingActivityAlerts());
  }

  Future<void> _showPendingActivityAlerts() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final count = await CoreApi(config: cfg).claimNotificationAlerts();
      if (!mounted || count == 0) return;
      if (_index == 3 && AppActivity.foreground) {
        widget.appState.clearUnreadNotifications();
      } else if (AppActivity.foreground) {
        await SoundService.playActivity();
      } else {
        await NotificationService.showActivityNotification(
            title: context.l10n.activityNotificationTitle,
            body: context.l10n.activityNotificationBody);
      }
    } catch (_) {/* The durable claim remains pending on transport failure. */}
  }

  void _startChatStream() {
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    if (identical(_chatStreamConfig, cfg) && _chatStream != null) return;
    _chatStreamConfig = cfg;
    _chatStream?.cancel();
    _chatStream = CoreEventStream(config: cfg)
        .stream(kind: 'chat', background: !Platform.isAndroid)
        .listen((ev) {
      if (!mounted) return;
      if (ev.kind != 'chat') return;
      if (ev.activityType == 'call') {
        _pollIncomingCall();
        return;
      }
      if (ev.activityType != 'message' && ev.activityType != 'system') return;
      final lastSeen = widget.appState.prefs.lastChatSeenMs;
      if (ev.tsMs <= lastSeen) return;
      _chatDebounce?.cancel();
      _chatDebounce = Timer(const Duration(milliseconds: 350), () {
        if (!mounted) return;
        final onChatTab = _index == 2;
        if (!onChatTab || !AppActivity.foreground) {
          widget.appState.incrementUnreadChats();
          if (AppActivity.foreground) {
            // Busy (call, live, story, reel): sound only, no banner.
            if (!BusyActivity.busy) _showChatSnack();
            unawaited(SoundService.playChat());
          }
          // A visible app already shows the banner and the sound: a system
          // notification would duplicate it as a heads-up.
          if (!AppActivity.foreground) {
            NotificationService.showChatNotification(
              title: context.l10n.chatTitle,
              body: context.l10n.chatNewMessageBody,
              threadId: ev.activityId,
            );
          }
        }
      });
    }, onError: (_) => _scheduleChatRetry(), onDone: _scheduleChatRetry);
  }

  void _stopChatStream() {
    _chatRetry?.cancel();
    _chatStream?.cancel();
    _chatStream = null;
  }

  void _scheduleChatRetry() {
    if (!mounted) return;
    _chatStream = null;
    if (!widget.appState.isRunning) return;
    _chatRetry?.cancel();
    _chatRetry = Timer(const Duration(seconds: 2), () {
      if (!mounted) return;
      _startChatStream();
      _startActivityStream();
    });
  }

  void _startCallPolling() {
    if (!widget.appState.isRunning) return;
    if (_lastCallSignalMs == 0) {
      _lastCallSignalMs = DateTime.now().millisecondsSinceEpoch -
          const Duration(seconds: 60).inMilliseconds;
    }
    _scheduleCallPoll(immediate: true);
  }

  /// Self-rescheduling poller. A visible client keeps the 3 s cadence; while
  /// the UI is backgrounded the Android keep-alive isolate owns call polling
  /// anyway, so the activity engine only needs a cheap safety net.
  void _scheduleCallPoll({bool immediate = false}) {
    _callPollTimer?.cancel();
    _callPollTimer = null;
    if (!widget.appState.isRunning) return;
    final interval = AppActivity.foreground
        ? const Duration(seconds: 3)
        : const Duration(seconds: 10);
    _callPollTimer = Timer(immediate ? Duration.zero : interval, () {
      if (!mounted) return;
      unawaited(_pollIncomingCall());
      _scheduleCallPoll();
    });
  }

  void _stopCallPolling() {
    _callPollTimer?.cancel();
    _callPollTimer = null;
    _lastCallSignalMs = 0;
    _lastCallSignalId = 0;
  }

  Future<void> _pollIncomingCall() async {
    if (!mounted || !widget.appState.isRunning || _pollingCalls) {
      return;
    }
    // Calls for other chats must still ring while a pushed route is visible.
    if (CallScreen.active > 0 ||
        (!AppActivity.foreground && Platform.isAndroid)) {
      return;
    }
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final self = _selfActorUrl(cfg);
    _pollingCalls = true;
    try {
      final signals = await api.fetchGlobalChatCallSignals(
          afterId: _lastCallSignalId, afterMs: _lastCallSignalMs, limit: 200);
      final ended = signals.where(endsCall).map((s) => s.callId).toSet();
      // A call answered on another client of the same account is owned there:
      // stop ringing here and never send a busy decline.
      final accepted = signals
          .where((s) => s.action == 'accept')
          .map((s) => s.callId)
          .toSet();
      // Advance in ID order: two events in the same millisecond are distinct.
      for (final signal in signals) {
        if (signal.id > _lastCallSignalId) _lastCallSignalId = signal.id;
        if (signal.createdAtMs > _lastCallSignalMs) {
          _lastCallSignalMs = signal.createdAtMs;
        }
      }
      // Close a prompt that is already open when the caller hangs up or when
      // another linked client answers or declines.
      if (_callPromptOpen) {
        if (mounted &&
            signals.any((s) => stopsRinging(s,
                callId: _incomingCallId,
                caller: _incomingCallFrom,
                self: self))) {
          _callAnsweredElsewhere = true;
          Navigator.of(context, rootNavigator: true).pop(false);
        }
        return;
      }
      final pending = _pendingCallSignal;
      if (pending != null &&
          signals.any((s) => stopsRinging(s,
              callId: pending.callId, caller: pending.fromActor, self: self))) {
        _pendingCallSignal = null;
        unawaited(NotificationService.cancelCallNotification());
      }
      // Several calls can be ringing at once (a group where members invite each
      // other); the newest one wins, otherwise a stale invite steals the prompt.
      ChatCallSignal? newest;
      for (final signal in signals) {
        if (signal.action != 'invite' ||
            signal.fromActor == self ||
            ended.contains(signal.callId) ||
            accepted.contains(signal.callId) ||
            signal.callId == _incomingCallId ||
            DateTime.now().millisecondsSinceEpoch - signal.createdAtMs >
                60000) {
          continue;
        }
        if (newest == null || signal.createdAtMs > newest.createdAtMs) {
          newest = signal;
        }
      }
      if (newest != null) {
        final signal = newest;
        _incomingCallId = signal.callId;
        final title = signal.threadTitle.isNotEmpty
            ? signal.threadTitle
            : signal.fromActor.split('/').last;
        final media = signal.data['media']?.toString() ?? 'audio';
        if (!mounted) return;
        if (!AppActivity.foreground) {
          // A dialog is invisible in the background: ring through the system
          // notification and keep the signal for the next resume.
          _pendingCallSignal = signal;
          unawaited(NotificationService.showCallNotification(
            title: context.l10n.callIncoming,
            body: title,
            threadId: signal.threadId,
          ));
          return;
        }
        // Not awaited: polling goes on while the prompt rings, or it would
        // never learn that the call was answered on another device.
        unawaited(_showGlobalIncomingCall(
            threadId: signal.threadId,
            title: title,
            media: media,
            signal: signal));
        return;
      }
    } catch (_) {
      // Polling is best-effort; the chat thread screen still polls when open.
    } finally {
      _pollingCalls = false;
    }
  }

  Future<void> _showGlobalIncomingCall({
    required String threadId,
    required String title,
    required String media,
    required ChatCallSignal signal,
  }) async {
    if (_callPromptOpen || !mounted || !IncomingCallGate.claim(signal.callId)) {
      return;
    }
    _callPromptOpen = true;
    _callAnsweredElsewhere = false;
    _incomingCallId = signal.callId;
    _incomingCallFrom = signal.fromActor;
    // Loop the dedicated ringtone while the incoming-call prompt is open.
    unawaited(SoundService.playCallLoop());
    _incomingCallTimer?.cancel();
    _incomingCallTimer = Timer(const Duration(seconds: 60), () {
      if (!mounted || !_callPromptOpen) return;
      Navigator.of(context, rootNavigator: true).pop(false);
    });
    final from = signal.fromActor;
    final accepted = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.callIncoming),
        content: Row(
          children: [
            CircleAvatar(
              radius: 24,
              backgroundColor:
                  Theme.of(context).colorScheme.primary.withAlpha(35),
              child: Icon(
                media == 'video' ? Icons.videocam_rounded : Icons.call_rounded,
                color: Theme.of(context).colorScheme.primary,
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(title),
                  Text(
                    media == 'video'
                        ? context.l10n.callIncomingVideo
                        : context.l10n.callIncomingAudio,
                    style: Theme.of(context).textTheme.labelSmall,
                  ),
                ],
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.callDecline),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.callAccept),
          ),
        ],
      ),
    );
    _incomingCallTimer?.cancel();
    _incomingCallTimer = null;
    await SoundService.stopCall();
    _callPromptOpen = false;
    final answeredElsewhere = _callAnsweredElsewhere;
    _callAnsweredElsewhere = false;
    if (accepted != true) {
      _incomingCallId = null;
      // The caller left or another linked client replied: nothing to decline.
      if (!answeredElsewhere) {
        try {
          await CoreApi(config: widget.appState.config!).sendChatCallSignal(
            threadId: threadId,
            callId: signal.callId,
            action: 'decline',
            to: from,
          );
        } catch (_) {}
      }
      return;
    }
    if (!mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => CallScreen(
          appState: widget.appState,
          threadId: threadId,
          title: title,
          mediaType: media,
          isGroup: false,
          incoming: true,
          callId: signal.callId,
          remoteActor: from,
        ),
      ),
    );
    _incomingCallId = null;
  }

  bool get _isDesktopPlatform =>
      defaultTargetPlatform == TargetPlatform.linux ||
      defaultTargetPlatform == TargetPlatform.macOS ||
      defaultTargetPlatform == TargetPlatform.windows;

  String _selfActorUrl(CoreConfig config) {
    final base = config.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    final user = config.username.trim();
    return '$base/users/$user';
  }

  void _openSettings() {
    if (!mounted) return;
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => SettingsScreen(appState: widget.appState),
      ),
    );
  }

  void _openRelays() {
    if (!mounted) return;
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => RelaysScreen(appState: widget.appState),
      ),
    );
  }

  void _selectSection(int index) {
    if (!mounted || index < 0 || index >= _pages.length) return;
    // Phones expose five labelled primary sections; relay management and
    // settings open as full pages instead of crowding the bottom bar.
    final isWide =
        MediaQuery.of(context).size.width >= UiTokens.desktopBreakpoint;
    if (!isWide && index >= 4 && index < 6) {
      if (index == 4) {
        _openRelays();
      } else {
        _openSettings();
      }
      return;
    }
    if (_index == index) return;
    // A pending "new message" banner must not linger over the chat list.
    ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar();
    setState(() {
      _index = index;
      _pages[3] =
          NotificationsScreen(appState: widget.appState, active: index == 3);
      _pages[_reelsIndex] =
          ReelsScreen(appState: widget.appState, active: index == _reelsIndex);
    });
    if (index == 3) widget.appState.clearUnreadNotifications();
    if (!MediaQuery.of(context).disableAnimations) {
      _sectionFade.forward(from: 0.35);
    }
  }

  void _openComposer() {
    if (!mounted) return;
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ComposeScreen(appState: widget.appState),
      ),
    );
  }

  /// Phones reach notifications from the heart on the home bar, as a page of
  /// its own; desktop keeps them in the sidebar.
  Future<void> _openNotifications() async {
    if (!mounted) return;
    final isWide =
        MediaQuery.of(context).size.width >= UiTokens.desktopBreakpoint;
    if (isWide) {
      _selectSection(3);
      return;
    }
    widget.appState.clearUnreadNotifications();
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) =>
          NotificationsScreen(appState: widget.appState, active: true),
    ));
    if (mounted) widget.appState.clearUnreadNotifications();
  }

  void _focusSearch() {
    _selectSection(1);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final editable = _findEditableText(_searchScreenKey.currentContext);
      editable?.focusNode.requestFocus();
    });
  }

  EditableText? _findEditableText(BuildContext? root) {
    if (root == null) return null;
    EditableText? found;
    void visit(Element element) {
      if (found != null) return;
      final widget = element.widget;
      if (widget is EditableText) {
        found = widget;
        return;
      }
      element.visitChildren(visit);
    }

    root.visitChildElements(visit);
    return found;
  }

  void _closeTopRoute() {
    final navigator = Navigator.maybeOf(context);
    if (navigator != null && navigator.canPop()) {
      navigator.maybePop();
    }
  }

  Map<ShortcutActivator, VoidCallback> _shortcutBindings() {
    return {
      const SingleActivator(LogicalKeyboardKey.digit1, control: true): () =>
          _selectSection(0),
      const SingleActivator(LogicalKeyboardKey.digit2, control: true): () =>
          _selectSection(1),
      const SingleActivator(LogicalKeyboardKey.digit3, control: true): () =>
          _selectSection(2),
      const SingleActivator(LogicalKeyboardKey.digit4, control: true): () =>
          _selectSection(3),
      const SingleActivator(LogicalKeyboardKey.digit5, control: true): () =>
          _selectSection(4),
      const SingleActivator(LogicalKeyboardKey.digit6, control: true): () =>
          _selectSection(5),
      const SingleActivator(LogicalKeyboardKey.digit7, control: true): () =>
          _selectSection(6),
      const SingleActivator(LogicalKeyboardKey.digit8, control: true): () =>
          _selectSection(_reelsIndex),
      const SingleActivator(LogicalKeyboardKey.keyN, control: true):
          _openComposer,
      const SingleActivator(LogicalKeyboardKey.keyF, control: true):
          _focusSearch,
      const SingleActivator(LogicalKeyboardKey.escape): _closeTopRoute,
    };
  }

  Widget _wrapWithShortcuts(Widget child) {
    if (!_isDesktopPlatform) return child;
    return CallbackShortcuts(
      bindings: _shortcutBindings(),
      // The focus node exists only so keyboard events inside the shell have a
      // descendant to start from; it is skipped by Tab traversal.
      child: Focus(
        autofocus: true,
        skipTraversal: true,
        child: child,
      ),
    );
  }

  /// Every page stays mounted inside the IndexedStack, so their floating
  /// action buttons would otherwise expose duplicate default Hero tags to the
  /// navigator whenever a route is pushed (a debug assertion and a wrong hero
  /// source in release). HeroMode limits hero collection to the visible page.
  /// TickerMode stops animations (shimmer, particles, spinners) on hidden
  /// pages: IndexedStack only paints the selected child, but hidden tickers
  /// keep requesting frames and burning CPU/GPU.
  List<Widget> _shellPages({bool wide = false}) => [
        for (var i = 0; i < _pages.length; i++)
          TickerMode(
            enabled: i == _index,
            child: HeroMode(
              enabled: i == _index,
              child: PrimaryScrollController.none(
                child: wide && i != 0 && i != 2 && i != _reelsIndex
                    ? _CenteredSection(child: _pages[i])
                    : _pages[i],
              ),
            ),
          ),
      ];

  @override
  Widget build(BuildContext context) {
    final isWide =
        MediaQuery.of(context).size.width >= UiTokens.desktopBreakpoint;
    final unread = widget.appState.unreadNotifications;
    final unreadChats = widget.appState.unreadChats;
    final items = _navItems(context, unread, unreadChats);

    if (!isWide) {
      return _wrapWithShortcuts(
        Scaffold(
          body: AnimatedBuilder(
            animation: _sectionFade,
            builder: (context, child) => Opacity(
              opacity: 0.55 + 0.45 * _sectionFade.value,
              child: child,
            ),
            child: IndexedStack(
              key: const ValueKey('shell-pages'),
              index: _index,
              children: _shellPages(),
            ),
          ),
          bottomNavigationBar: Builder(builder: (context) {
            // Home, search, reels, chat and the profile; notifications sit
            // behind the heart on the home bar.
            final sections = <int>[
              0,
              1,
              _reelsIndex,
              2,
              if (_reelsIndex > 6) 6,
            ];
            final selected = sections.indexOf(_index);
            final reels = _index == _reelsIndex;
            final bar = NavigationBar(
              selectedIndex: selected < 0 ? 0 : selected,
              onDestinationSelected: (i) => _selectSection(sections[i]),
              destinations: [
                for (final s in sections)
                  NavigationDestination(
                    tooltip: '${items[s].label} (${items[s].shortcut})',
                    icon: Badge(
                      isLabelVisible: items[s].badge > 0,
                      label: Text(
                          items[s].badge > 99 ? '99+' : '${items[s].badge}'),
                      child: Icon(items[s].icon),
                    ),
                    selectedIcon: Badge(
                      isLabelVisible: items[s].badge > 0,
                      label: Text(
                          items[s].badge > 99 ? '99+' : '${items[s].badge}'),
                      child: Icon(items[s].activeIcon),
                    ),
                    label: items[s].label,
                  ),
              ],
            );
            if (!reels) return bar;
            // The bar goes dark over the full-screen videos.
            return Theme(
              data: Theme.of(context).copyWith(
                colorScheme: ColorScheme.fromSeed(
                  seedColor: Theme.of(context).colorScheme.primary,
                  brightness: Brightness.dark,
                  surface: Colors.black,
                ),
                navigationBarTheme:
                    Theme.of(context).navigationBarTheme.copyWith(
                          backgroundColor: Colors.black,
                          surfaceTintColor: Colors.transparent,
                          indicatorColor: Colors.white24,
                        ),
              ),
              child: bar,
            );
          }),
        ),
      );
    }

    final width = MediaQuery.of(context).size.width;
    // The right column (quick compose, notifications, trends) belongs to the
    // reading sections; elsewhere it duplicated the page (notifications) or
    // squeezed it (chat with list + conversation, settings, relays).
    final showRightSidebar =
        width >= UiTokens.rightSidebarBreakpoint && _index <= 1;
    return _wrapWithShortcuts(
      Scaffold(
        body: Row(
          children: [
            _FediRail(
              appState: widget.appState,
              items: items,
              order: [
                0,
                _reelsIndex,
                for (var i = 1; i < _pages.length; i++)
                  if (i != _reelsIndex) i,
              ],
              index: _index,
              onSelect: _selectSection,
              onBrandTap: _openAnnouncements,
              onCompose: _openComposer,
              hasBrandNews: _announcementsUnread,
              expanded: width >= UiTokens.sidebarExpandBreakpoint,
            ),
            Expanded(
              child: AnimatedBuilder(
                animation: _sectionFade,
                builder: (context, child) => Opacity(
                  opacity: 0.55 + 0.45 * _sectionFade.value,
                  child: child,
                ),
                child: IndexedStack(
                  key: const ValueKey('shell-pages'),
                  index: _index,
                  children: _shellPages(wide: true),
                ),
              ),
            ),
            if (showRightSidebar)
              Container(
                width: UiTokens.rightSidebarWidth,
                decoration: BoxDecoration(
                  border: Border(
                    left: BorderSide(
                        color: Theme.of(context).colorScheme.outlineVariant),
                  ),
                ),
                child: RightSidebar(appState: widget.appState),
              ),
          ],
        ),
      ),
    );
  }

  List<_RailItem> _navItems(BuildContext context, int unread, int unreadChats) {
    final items = <_RailItem>[
      _RailItem(
          icon: Icons.home_outlined,
          activeIcon: Icons.home_rounded,
          label: context.l10n.navTimeline,
          shortcut: 'Ctrl+1'),
      _RailItem(
          icon: Icons.search_rounded,
          activeIcon: Icons.manage_search_rounded,
          label: context.l10n.navSearch,
          shortcut: 'Ctrl+2'),
      _RailItem(
          icon: Icons.chat_bubble_outline_rounded,
          activeIcon: Icons.chat_bubble_rounded,
          label: context.l10n.navChat,
          shortcut: 'Ctrl+3',
          badge: unreadChats),
      _RailItem(
          icon: Icons.notifications_none_rounded,
          activeIcon: Icons.notifications_rounded,
          label: context.l10n.navNotifications,
          shortcut: 'Ctrl+4',
          badge: unread),
      _RailItem(
          icon: Icons.hub_outlined,
          activeIcon: Icons.hub_rounded,
          label: context.l10n.navRelays,
          shortcut: 'Ctrl+5'),
      _RailItem(
          icon: Icons.settings_outlined,
          activeIcon: Icons.settings_rounded,
          label: context.l10n.navSettings,
          shortcut: 'Ctrl+6'),
    ];
    if (_reelsIndex > 6) {
      items.add(_RailItem(
          icon: Icons.person_outline_rounded,
          activeIcon: Icons.person_rounded,
          label: context.l10n.settingsAccount,
          shortcut: 'Ctrl+7'));
    }
    items.add(_RailItem(
        icon: Icons.slow_motion_video_outlined,
        activeIcon: Icons.slow_motion_video_rounded,
        label: context.l10n.navReels,
        shortcut: 'Ctrl+8'));
    return items;
  }

  void _showChatSnack() {
    final messenger = ScaffoldMessenger.maybeOf(context);
    if (messenger == null) return;
    messenger.clearSnackBars();
    messenger.showSnackBar(
      SnackBar(
        content: Text(context.l10n.chatNewMessage),
        behavior: SnackBarBehavior.floating,
        // Float above the composer so it never hides the input field.
        margin: const EdgeInsets.fromLTRB(16, 0, 16, 88),
        duration: const Duration(seconds: 5),
        // With an action a SnackBar persists by default; it must go away.
        persist: false,
        action: SnackBarAction(
          label: context.l10n.chatOpen,
          onPressed: () {
            messenger.hideCurrentSnackBar();
            setState(() => _index = 2);
          },
        ),
      ),
    );
  }
}

class _RailItem {
  const _RailItem({
    required this.icon,
    required this.activeIcon,
    required this.label,
    required this.shortcut,
    this.badge = 0,
  });

  final IconData icon;
  final IconData activeIcon;
  final String label;
  final String shortcut;
  final int badge;
}

/// Desktop sidebar.
///
/// Wide windows get a labelled sidebar (brand, primary "compose" action,
/// sections with readable labels and unread counters, presence at the bottom);
/// narrower desktop windows get the same structure as an icon rail with
/// tooltips. No perpetual animations: an idle shell must not repaint.
class _FediRail extends StatelessWidget {
  const _FediRail({
    required this.appState,
    required this.items,
    required this.order,
    required this.index,
    required this.onSelect,
    required this.onBrandTap,
    required this.onCompose,
    required this.hasBrandNews,
    required this.expanded,
  });

  final AppState appState;
  final List<_RailItem> items;

  /// Page indexes in the order the rail lists them.
  final List<int> order;
  final int index;
  final ValueChanged<int> onSelect;
  final VoidCallback onBrandTap;
  final VoidCallback onCompose;
  final bool hasBrandNews;
  final bool expanded;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final hPad = expanded ? 14.0 : 12.0;
    return AnimatedContainer(
      duration: UiTokens.motionBase,
      curve: Curves.easeOutCubic,
      width: expanded ? UiTokens.railWidthExpanded : UiTokens.railWidth,
      decoration: BoxDecoration(
        color: scheme.surfaceContainerLow,
        border: Border(
          right: BorderSide(color: scheme.outlineVariant, width: 1),
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: EdgeInsets.fromLTRB(hPad + 4, 20, hPad, 18),
            child: Tooltip(
              message: context.l10n.announcementsTitle,
              child: InkWell(
                borderRadius: BorderRadius.circular(14),
                onTap: onBrandTap,
                child: Row(
                  mainAxisAlignment: expanded
                      ? MainAxisAlignment.start
                      : MainAxisAlignment.center,
                  children: [
                    Stack(
                      clipBehavior: Clip.none,
                      children: [
                        const BrandMark(size: 40, animated: true),
                        if (hasBrandNews)
                          Positioned(
                            right: -3,
                            top: -3,
                            child: Container(
                              width: 12,
                              height: 12,
                              decoration: BoxDecoration(
                                color: scheme.secondary,
                                shape: BoxShape.circle,
                                border: Border.all(
                                  color: scheme.surfaceContainerLow,
                                  width: 2,
                                ),
                              ),
                            ),
                          ),
                      ],
                    ),
                    if (expanded) ...[
                      const SizedBox(width: 12),
                      Text(
                        'Fedi3',
                        style: text.headlineSmall?.copyWith(
                          fontWeight: FontWeight.w700,
                          letterSpacing: -0.6,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            ),
          ),
          Padding(
            padding: EdgeInsets.symmetric(horizontal: hPad),
            child: expanded
                ? FilledButton.icon(
                    onPressed: onCompose,
                    style: FilledButton.styleFrom(
                      minimumSize: const Size.fromHeight(50),
                      textStyle: text.labelLarge?.copyWith(fontSize: 15),
                    ),
                    icon: const Icon(Icons.edit_rounded, size: 20),
                    label: Text(context.l10n.composeExpand),
                  )
                : Tooltip(
                    message: '${context.l10n.composeTitle} (Ctrl+N)',
                    child: FilledButton(
                      onPressed: onCompose,
                      style: FilledButton.styleFrom(
                        minimumSize: const Size(56, 52),
                        padding: EdgeInsets.zero,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(18),
                        ),
                      ),
                      child: const Icon(Icons.edit_rounded, size: 22),
                    ),
                  ),
          ),
          const SizedBox(height: 14),
          Expanded(
            child: FocusTraversalGroup(
              policy: OrderedTraversalPolicy(),
              child: ListView(
                padding: EdgeInsets.symmetric(horizontal: hPad, vertical: 4),
                children: [
                  for (var n = 0; n < order.length; n++)
                    Padding(
                      padding: const EdgeInsets.symmetric(vertical: 2),
                      child: FocusTraversalOrder(
                        order: NumericFocusOrder(n.toDouble()),
                        child: _RailButton(
                          item: items[order[n]],
                          active: order[n] == index,
                          expanded: expanded,
                          onTap: () => onSelect(order[n]),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
          Padding(
            padding: EdgeInsets.fromLTRB(hPad, 8, hPad, 14),
            child: _PresenceButton(appState: appState, expanded: expanded),
          ),
        ],
      ),
    );
  }
}

/// Presence selector shown at the bottom of the desktop sidebar, with the
/// state of the local core next to it.
class _PresenceButton extends StatelessWidget {
  const _PresenceButton({required this.appState, required this.expanded});

  final AppState appState;
  final bool expanded;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final running = appState.isRunning;
    return ValueListenableBuilder<PresenceStatus>(
      valueListenable: PeerPresenceStore.instance.selfStatus,
      builder: (context, presence, _) {
        final coreLabel =
            running ? context.l10n.coreOnline : context.l10n.coreOffline;
        return PopupMenuButton<PresenceStatus>(
          tooltip: context.l10n.presenceChangeTooltip,
          position: PopupMenuPosition.over,
          offset: const Offset(8, -8),
          constraints: const BoxConstraints(minWidth: 200, maxWidth: 240),
          onSelected: (status) async {
            await appState.updatePrefs((current) =>
                current.copyWith(presenceStatus: presenceStatusName(status)));
            await PeerPresenceStore.instance.setSelfStatus(status);
          },
          itemBuilder: (context) => [
            for (final status in PresenceStatus.values)
              PopupMenuItem<PresenceStatus>(
                value: status,
                height: 42,
                child: Row(
                  children: [
                    StatusDot(color: _presenceColor(status), size: 9),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(
                        _presenceLabel(context, status),
                        style: TextStyle(
                          fontWeight: status == presence
                              ? FontWeight.w700
                              : FontWeight.w500,
                        ),
                      ),
                    ),
                    if (status == presence)
                      Icon(Icons.check_rounded,
                          size: 18, color: scheme.primary),
                  ],
                ),
              ),
          ],
          child: Container(
            padding: EdgeInsets.symmetric(
                horizontal: expanded ? 12 : 0, vertical: 10),
            decoration: BoxDecoration(
              color: expanded ? scheme.surfaceContainerHigh : null,
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              border:
                  expanded ? Border.all(color: scheme.outlineVariant) : null,
            ),
            child: expanded
                ? Row(
                    children: [
                      StatusDot(color: _presenceColor(presence), size: 10),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Text(
                              _presenceLabel(context, presence),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: text.titleSmall,
                            ),
                            const SizedBox(height: 1),
                            Text(
                              coreLabel,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: text.bodySmall?.copyWith(
                                color: running
                                    ? scheme.onSurfaceVariant
                                    : scheme.error,
                              ),
                            ),
                          ],
                        ),
                      ),
                      Icon(Icons.unfold_more_rounded,
                          size: 18, color: scheme.onSurfaceVariant),
                    ],
                  )
                : Column(
                    children: [
                      StatusDot(color: _presenceColor(presence), size: 10),
                      const SizedBox(height: 6),
                      Text(
                        _presenceLabel(context, presence),
                        textAlign: TextAlign.center,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: text.labelSmall?.copyWith(fontSize: 10.5),
                      ),
                    ],
                  ),
          ),
        );
      },
    );
  }
}

String _presenceLabel(BuildContext context, PresenceStatus status) {
  return switch (status) {
    PresenceStatus.online => context.l10n.presenceOnline,
    PresenceStatus.busy => context.l10n.presenceBusy,
    PresenceStatus.afk => context.l10n.presenceAfk,
    PresenceStatus.offline => context.l10n.presenceOffline,
  };
}

Color _presenceColor(PresenceStatus status) {
  return switch (status) {
    PresenceStatus.online => const Color(0xFF3DDC97),
    PresenceStatus.busy => const Color(0xFFFF5A6E),
    PresenceStatus.afk => const Color(0xFFF2A33A),
    PresenceStatus.offline => const Color(0xFF8B93A5),
  };
}

class _RailButton extends StatefulWidget {
  const _RailButton({
    required this.item,
    required this.active,
    required this.expanded,
    required this.onTap,
  });

  final _RailItem item;
  final bool active;
  final bool expanded;
  final VoidCallback onTap;

  @override
  State<_RailButton> createState() => _RailButtonState();
}

class _RailButtonState extends State<_RailButton> {
  bool _hover = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final active = widget.active;
    final expanded = widget.expanded;
    final bg = active
        ? scheme.primary.withAlpha(30)
        : _hover
            ? scheme.onSurface.withAlpha(12)
            : Colors.transparent;
    final fg = active ? scheme.primary : scheme.onSurfaceVariant;
    final badge = widget.item.badge;
    final badgeText = badge > 99 ? '99+' : '$badge';
    final icon = Icon(active ? widget.item.activeIcon : widget.item.icon,
        size: 24, color: fg);
    return AccessibleTooltip(
      message: '${widget.item.label} (${widget.item.shortcut})',
      button: true,
      selected: active,
      child: Focus(
        onFocusChange: (hasFocus) => setState(() => _focused = hasFocus),
        onKeyEvent: (node, event) {
          if (event is KeyDownEvent &&
              (event.logicalKey == LogicalKeyboardKey.enter ||
                  event.logicalKey == LogicalKeyboardKey.space)) {
            widget.onTap();
            return KeyEventResult.handled;
          }
          return KeyEventResult.ignored;
        },
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: widget.onTap,
            child: AnimatedContainer(
              duration: UiTokens.motionFast,
              curve: Curves.easeOutCubic,
              height: expanded ? 48 : 52,
              padding: EdgeInsets.symmetric(horizontal: expanded ? 14 : 0),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(14),
                border: Border.all(
                  color: _focused && !active
                      ? scheme.primary.withAlpha(150)
                      : Colors.transparent,
                ),
              ),
              child: expanded
                  ? Row(
                      children: [
                        icon,
                        const SizedBox(width: 14),
                        Expanded(
                          child: Text(
                            widget.item.label,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: text.titleMedium?.copyWith(
                              color: active
                                  ? scheme.onSurface
                                  : scheme.onSurface.withAlpha(215),
                              fontWeight:
                                  active ? FontWeight.w700 : FontWeight.w500,
                            ),
                          ),
                        ),
                        if (badge > 0)
                          Container(
                            constraints: const BoxConstraints(minWidth: 22),
                            padding: const EdgeInsets.symmetric(
                                horizontal: 7, vertical: 2),
                            decoration: BoxDecoration(
                              color: scheme.primary,
                              borderRadius: BorderRadius.circular(99),
                            ),
                            child: Text(
                              badgeText,
                              textAlign: TextAlign.center,
                              style: text.labelSmall?.copyWith(
                                color: scheme.onPrimary,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ),
                      ],
                    )
                  : Center(
                      child: Badge(
                        isLabelVisible: badge > 0,
                        label: Text(badgeText),
                        child: icon,
                      ),
                    ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Desktop sections other than the timeline and chat read best as a centred
/// column instead of lines and cards stretched across the whole window.
class _CenteredSection extends StatelessWidget {
  const _CenteredSection({required this.child});

  final Widget child;

  static const double maxWidth = 880;

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      color: Theme.of(context).scaffoldBackgroundColor,
      child: Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: maxWidth),
          child: child,
        ),
      ),
    );
  }
}
