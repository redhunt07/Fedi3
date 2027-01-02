/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'dart:ui' show AppExitResponse;
import '../services/android_push.dart';
import '../services/app_activity.dart';
import '../services/app_lock.dart';
import '../services/background_presence.dart';
import '../services/call/call_session.dart';
import '../services/invite_inbox.dart';
import '../services/mobile_push_service.dart';
import 'package:cupertino_ui/cupertino_ui.dart';
import 'package:flutter_localizations/flutter_localizations.dart'
    hide GlobalMaterialLocalizations, GlobalCupertinoLocalizations;

import '../core/fedi3_core.dart' show CorePowerMode;
import '../model/ui_prefs.dart';
import '../services/user_activity.dart';
import '../state/app_state.dart';
import '../state/peer_presence_store.dart';
import '../l10n/gen/app_localizations.dart';
import '../l10n/l10n_ext.dart';
import 'screens/chat_thread_screen.dart';
import 'screens/first_run_screen.dart';
import 'screens/initial_sync_screen.dart';
import 'screens/profile_screen.dart';
import 'shell.dart';
import 'theme/misskey_theme.dart';
import 'utils/chat_actions.dart';
import 'widgets/app_lock_gate.dart';
import 'widgets/auto_start_core.dart';
import 'widgets/call/call_bar.dart';
import 'widgets/call/call_layer.dart';
import 'widgets/file_reading_bar.dart';
import 'theme/ui_tokens.dart';

class AppRoot extends StatefulWidget {
  const AppRoot({super.key, required this.appState});

  final AppState appState;

  @override
  State<AppRoot> createState() => _AppRootState();
}

class _AppRootState extends State<AppRoot> with WidgetsBindingObserver {
  /// Replaced when the account is removed, see [_onAccount].
  var _navigator = GlobalKey<NavigatorState>();
  late bool _hasAccount;
  late int _accountEpoch = appState.accountEpoch;
  late final AppLifecycleListener _lifecycle;
  AppState get appState => widget.appState;

  /// Theme objects are expensive to build and are re-created on every
  /// AppState notification otherwise (unread counters, prefs writes). Cache
  /// them by the visual identity that actually changes the theme.
  String? _themeKey;
  ThemeData? _lightTheme;
  ThemeData? _darkTheme;

  (ThemeData, ThemeData) _themes(UiPrefs prefs) {
    final key = '${prefs.accent}|${prefs.density}';
    if (key != _themeKey) {
      _themeKey = key;
      _lightTheme = MisskeyTheme.light(
          accent: prefs.accentColor, density: prefs.visualDensity);
      _darkTheme = MisskeyTheme.dark(
          accent: prefs.accentColor, density: prefs.visualDensity);
    }
    return (_lightTheme!, _darkTheme!);
  }

  /// Android hands an opened `fedi3://invite` link over as a route. Registered
  /// before WidgetsApp, so the Navigator never sees it.
  @override
  Future<bool> didPushRouteInformation(RouteInformation information) async =>
      InviteInbox.instance.offer(information.uri.toString());

  /// The pages above the home belong to the account. Once it is removed they
  /// have nothing to show and would hide the first-run screen, so a new
  /// navigator drops them all at once. Popping them would build them again,
  /// without an account, while they slide away.
  void _onAccount() {
    final hasAccount = appState.config != null;
    // Another account was opened: its pages start from scratch as well.
    final other = appState.accountEpoch != _accountEpoch;
    if (_hasAccount && !hasAccount || other) {
      _navigator = GlobalKey<NavigatorState>();
    }
    _hasAccount = hasAccount;
    _accountEpoch = appState.accountEpoch;
  }

  /// With an account, an invitation opens the profile of who sent it. Without
  /// one, the first-run screen uses it.
  void _onInvite() {
    if (InviteInbox.instance.value == null || appState.config == null) return;
    final navigator = _navigator.currentState;
    if (navigator == null) return;
    final invite = InviteInbox.instance.take()!;
    navigator.push(MaterialPageRoute<void>(
      builder: (_) =>
          ProfileScreen(appState: appState, actorUrl: invite.actorUrl),
    ));
  }

  /// Entering a group is asked first: any page can open such a link.
  Future<void> _onGroupInvite() async {
    final link = InviteInbox.instance.group.value;
    if (link == null || appState.config == null) return;
    final context = _navigator.currentContext;
    if (context == null) return;
    InviteInbox.instance.group.value = null;
    final l = context.l10n;
    if (!await confirmChatAction(context,
        title: l.chatJoinTitle,
        hint: l.chatJoinConfirm,
        action: l.chatJoinAction)) {
      return;
    }
    if (!context.mounted || !await joinGroup(context, appState, link)) return;
    if (!context.mounted) return;
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ChatThreadScreen(
        appState: appState,
        threadId: link.threadId,
        title: l.chatGroup,
        isGroup: true,
      ),
    ));
  }

  @override
  void initState() {
    super.initState();
    // Before MaterialApp registers its own observer, to be asked first.
    WidgetsBinding.instance.addObserver(this);
    _hasAccount = appState.config != null;
    // Before the AnimatedBuilder below, which then builds with the new key.
    appState.addListener(_onAccount);
    UserActivity.watch();
    // Report both the chosen background presence and whether the interface is
    // in the foreground. While it is, the interface owns the core, and the
    // keep-alive service must not start, adopt or stop one — otherwise the two
    // fight over the single Rust process and cycle it (presence drops, calls
    // miss). AppActivity treats `inactive` as foreground, which on some phones
    // (ColorOS) is where a backgrounded app lingers.
    BackgroundPresence.answer(() => UiPresence(
          foreground: AppActivity.foreground,
          status: PeerPresenceStore.instance.backgroundStatus(),
        ));
    InviteInbox.instance.addListener(_onInvite);
    InviteInbox.instance.group.addListener(_onGroupInvite);
    InviteInbox.instance
        .offer(WidgetsBinding.instance.platformDispatcher.defaultRouteName);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _onInvite();
      unawaited(_onGroupInvite());
    });
    _lifecycle = AppLifecycleListener(
        onStateChange: _onLifecycle,
        onExitRequested: () async {
          try {
            await CallSession.current.value
                ?.hangUp()
                .timeout(const Duration(seconds: 3));
            await PeerPresenceStore.instance.leave(PresenceStatus.offline);
            await appState.stopCore().timeout(const Duration(seconds: 20));
          } catch (_) {}
          return AppExitResponse.exit;
        });
    // Android can open the app with the phone locked, for example after an
    // update, and hide it before this point: nothing would say it again.
    final now = WidgetsBinding.instance.lifecycleState;
    if (now == AppLifecycleState.hidden || now == AppLifecycleState.paused) {
      _onLifecycle(now!);
    }
  }

  void _onLifecycle(AppLifecycleState state) {
    AppActivity.update(state);
    debugPrint('[app] $state');
    MobilePushService.instance.setForeground(AppActivity.foreground);
    AndroidPush.instance.setForeground(AppActivity.foreground);
    // The native core polls the network on a foreground cadence. Once the
    // UI is no longer visible, stretch it: on a phone the radio is the
    // single largest battery consumer of a backgrounded client.
    appState.setPowerMode(
      AppActivity.foreground
          ? CorePowerMode.foreground
          : CorePowerMode.background,
    );
    // The push-only keep-alive service owns the background: it starts the
    // core on demand and stops it when idle. Leave an active call alone.
    if (AppActivity.foreground) {
      unawaited(appState.ensureCoreRunning().then((running) {
        debugPrint('[core] running=$running');
        if (running) unawaited(PeerPresenceStore.instance.publish());
      }));
    } else if (AppActivity.shouldStopCore(
        platform: defaultTargetPlatform, coreHeld: appState.coreHeld)) {
      unawaited(_leaveAndStopCore());
    }
  }

  /// The contacts learn that the user is away before the core stops.
  ///
  /// The core goes on for a moment: when a call turns the screen on, Android
  /// can hide the app and show it again at once, and the call would wait for
  /// the core to stop and start.
  Future<void> _leaveAndStopCore() async {
    await Future.wait([
      PeerPresenceStore.instance.leave(PresenceStatus.afk),
      Future<void>.delayed(const Duration(seconds: 3)),
    ]);
    // The user may have come back, or answered a call, in the meantime.
    if (AppActivity.shouldStopCore(
        platform: defaultTargetPlatform, coreHeld: appState.coreHeld)) {
      await appState.stopCore();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    appState.removeListener(_onAccount);
    UserActivity.unwatch();
    BackgroundPresence.close();
    InviteInbox.instance.removeListener(_onInvite);
    InviteInbox.instance.group.removeListener(_onGroupInvite);
    _lifecycle.dispose();
    AppActivity.update(AppLifecycleState.resumed);
    unawaited(appState.stopCore());
    super.dispose();
  }

  /// The back button must not close the pages hidden by the lock screen.
  @override
  Future<bool> didPopRoute() async =>
      CallLayer.back() || appState.config != null && AppLock.instance.locked;

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: appState,
      builder: (context, _) {
        final prefs = appState.prefs;
        final (lightTheme, darkTheme) = _themes(prefs);
        return MaterialApp(
          navigatorKey: _navigator,
          onGenerateTitle: (context) => AppLocalizations.of(context)!.appTitle,
          theme: lightTheme,
          darkTheme: darkTheme,
          themeMode: prefs.flutterThemeMode,
          locale: prefs.flutterLocale,
          localizationsDelegates: const [
            AppLocalizations.delegate,
            GlobalMaterialLocalizations.delegate,
            GlobalWidgetsLocalizations.delegate,
            GlobalCupertinoLocalizations.delegate,
          ],
          supportedLocales: const [
            Locale('en'),
            Locale('it'),
          ],
          builder: (context, child) {
            final mq = MediaQuery.of(context);
            final page = MediaQuery(
              data: mq.copyWith(textScaler: TextScaler.linear(prefs.textScale)),
              child: Stack(
                fit: StackFit.expand,
                children: [
                  // A call is used without the PIN, the rest of the app not.
                  CallBarHost(
                    child: AppLockGate(
                      lock: AppLock.instance,
                      active: appState.config != null,
                      child: child ?? const SizedBox.shrink(),
                    ),
                  ),
                  const CallLayer(),
                  const FileReadingBar(),
                  // Closing an account takes a few seconds: say so, and keep
                  // the hands off the page that is going away.
                  if (appState.switchingAccount) const _SwitchingAccount(),
                ],
              ),
            );
            final theme = Theme.of(context);
            final icons = theme.brightness == Brightness.dark
                ? Brightness.light
                : Brightness.dark;
            // The buttons of the system follow the theme of the app, which can
            // differ from the one of the phone.
            return AnnotatedRegion<SystemUiOverlayStyle>(
              value: SystemUiOverlayStyle(
                statusBarColor: Colors.transparent,
                statusBarIconBrightness: icons,
                statusBarBrightness: theme.brightness,
                systemNavigationBarColor:
                    theme.navigationBarTheme.backgroundColor,
                systemNavigationBarIconBrightness: icons,
                systemNavigationBarContrastEnforced: false,
              ),
              child: page,
            );
          },
          home: appState.config == null
              ? FirstRunScreen(
                  key: ValueKey(appState.accountEpoch), appState: appState)
              : AutoStartCore(
                  // The state of the shell belongs to the open account.
                  key: ValueKey(appState.accountEpoch),
                  appState: appState,
                  // Nothing alerts while the account is copied: only the shell does.
                  child: prefs.deviceSyncPending
                      ? InitialSyncScreen(appState: appState)
                      : Shell(appState: appState)),
        );
      },
    );
  }
}

/// Covers the app while one account closes and the next one opens.
class _SwitchingAccount extends StatelessWidget {
  const _SwitchingAccount();

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Stack(
      fit: StackFit.expand,
      children: [
        ModalBarrier(
          dismissible: false,
          color: scheme.scrim.withValues(alpha: 0.4),
        ),
        Center(
          child: Material(
            color: scheme.surfaceContainerHigh,
            elevation: 6,
            borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 18),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  // Still on purpose: the wait is a few seconds, and nothing
                  // else on the page moves while the account closes.
                  Icon(Icons.hourglass_top_rounded, color: scheme.primary),
                  const SizedBox(width: 16),
                  Text(
                    AppLocalizations.of(context)!.accountsSwitching,
                    style: Theme.of(context).textTheme.bodyLarge,
                  ),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}
