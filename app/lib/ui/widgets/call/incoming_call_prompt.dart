/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import '../../../core/core_api.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../services/app_activity.dart';
import '../../../services/call/call_platform.dart';
import '../../../services/call/call_session.dart';
import '../../../services/incoming_call_notifications.dart';
import '../../../services/notification_service.dart';
import '../../../services/settled_calls.dart';
import '../../../services/sound_service.dart';
import '../../../state/app_state.dart';
import '../../screens/call_screen.dart';
import '../../theme/misskey_theme.dart';
import '../../theme/ui_tokens.dart';
import 'call_layer.dart';
import 'call_person.dart';

/// Rings for the calls of every chat, wherever the user is in the app.
class IncomingCallListener {
  IncomingCallListener({required this.appState, required this.context});

  final AppState appState;

  /// The shell's context, or null once it is gone.
  final BuildContext? Function() context;
  IncomingCallNotifications? _calls;
  DialogRoute<bool>? _prompt;

  bool get ringing => _prompt != null;

  void start() {
    final config = appState.config;
    if (config == null || _calls != null) return;
    final base = config.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    _calls = IncomingCallNotifications(
      api: CoreApi(config: config),
      selfActor: '$base/users/${config.username.trim()}',
      onInvite: (call) async => unawaited(_onInvite(call)),
      onEnded: () async => _close(),
      onMissed: NotificationService.showMissedCall,
      paused: () => appState.leftToService,
    )..start();
    debugPrint('[call] listening');
  }

  void stop() {
    if (_calls != null) debugPrint('[call] not listening');
    _calls?.stop();
    _calls = null;
    _close();
  }

  /// Looks for calls now. In the background Android has a service for it.
  void poll() => unawaited(_calls?.poll());

  void _close() {
    unawaited(NotificationService.cancelCallNotification());
    final prompt = _prompt;
    _prompt = null;
    // Another screen, such as a tapped notification, can be above it.
    if (prompt?.isActive ?? false) prompt!.navigator?.removeRoute(prompt);
  }

  /// Takes the cover off the phone's lock screen once [prompt] fills it. The
  /// phone can lock, and be covered, at any moment while the call rings.
  void _uncover(DialogRoute<bool> prompt) {
    if (identical(_prompt, prompt) &&
        AppActivity.foreground &&
        (prompt.animation?.isCompleted ?? false)) {
      unawaited(CallPlatform.showOnLock());
    }
  }

  Future<void> _onInvite(IncomingCall call) async {
    final current = CallSession.current.value;
    debugPrint('[call] invitation, foreground=${AppActivity.foreground} '
        'busy=${current != null}');
    if (current != null) {
      final answer = current.crosses(call.signal);
      if (answer != null) unawaited(SettledCalls.settle(call.callId));
      if (answer == true) return current.answerInstead(call.signal);
      // A group goes on without this account, which can join it afterwards.
      if (answer == null && !call.isGroup && call.callId != current.callId) {
        await _decline(call, reason: 'busy');
        if (await SettledCalls.settle(call.callId)) {
          await NotificationService.showMissedCall(call);
        }
      }
      return;
    }
    // The newest call takes the place of one that still rings.
    _close();
    final context = this.context();
    if (context == null || !context.mounted) return;
    if (!AppActivity.foreground) {
      unawaited(NotificationService.showCallNotification(
        title: context.l10n.callIncoming,
        body: call.title,
        callId: call.callId,
      ));
    }
    final accepted = await _ask(context, call);
    if (accepted == null) return;
    unawaited(SettledCalls.settle(call.callId));
    unawaited(NotificationService.cancelCallNotification());
    if (!accepted) return _decline(call);
    if (!context.mounted) return;
    await CallScreen.open(
      context,
      CallScreen(
        appState: appState,
        threadId: call.threadId,
        title: call.title,
        mediaType: call.isVideo ? 'video' : 'audio',
        isGroup: call.isGroup,
        incoming: true,
        callId: call.callId,
        remoteActor: call.from,
        conference: call.isConference,
        conferenceRoomId: call.isConference ? call.callId : null,
      ),
    );
  }

  /// Null when the call was settled without the user.
  Future<bool?> _ask(BuildContext context, IncomingCall call) async {
    late final DialogRoute<bool> prompt;
    prompt = DialogRoute<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => IncomingCallDialog(
        call: call,
        onAnswer: (accept) {
          // From here on nothing else may close the dialog.
          _prompt = null;
          unawaited(
              accept ? CallPlatform.hideOnLock() : CallPlatform.leaveLock());
          Navigator.of(context).pop(accept);
        },
      ),
    );
    _prompt = prompt;
    unawaited(SoundService.playCallLoop());
    final timeout = Timer(const Duration(seconds: 60), () {
      if (identical(_prompt, prompt)) _close();
    });
    final answer = CallLayer.push(context, prompt);
    prompt.animation?.addStatusListener((_) => _uncover(prompt));
    final uncover = Timer.periodic(
        const Duration(milliseconds: 500), (_) => _uncover(prompt));
    debugPrint('[call] page opened');
    final accepted = await answer;
    debugPrint('[call] page closed, accepted=$accepted');
    timeout.cancel();
    uncover.cancel();
    if (_prompt == null) {
      unawaited(SoundService.stopCall());
      if (accepted == null) unawaited(CallPlatform.leaveLock());
    }
    return accepted;
  }

  Future<void> _decline(IncomingCall call, {String? reason}) async {
    final config = appState.config;
    if (config == null) return;
    try {
      await CoreApi(config: config).sendChatCallSignal(
        threadId: call.threadId,
        callId: call.callId,
        action: 'decline',
        to: call.from,
        data: reason == null ? null : {'reason': reason},
      );
    } catch (error) {
      // The caller stops by itself after a minute.
      debugPrint('Call not declined: $error');
    }
  }
}

/// The whole screen of a phone or tablet, a card on a computer.
class IncomingCallDialog extends StatelessWidget {
  const IncomingCallDialog(
      {super.key, required this.call, required this.onAnswer});

  final IncomingCall call;
  final ValueChanged<bool> onAnswer;

  @override
  Widget build(BuildContext context) {
    // Above the lock screen of a tablet a card would leave the app in view.
    final phone = defaultTargetPlatform == TargetPlatform.android ||
        MediaQuery.sizeOf(context).width < UiTokens.desktopBreakpoint;
    final body = _body(context, phone);
    return PopScope(
      // The back button must not silently refuse a call.
      canPop: false,
      child: Theme(
        data: MisskeyTheme.dark(accent: Theme.of(context).colorScheme.primary),
        child: phone
            ? Dialog.fullscreen(
                backgroundColor: const Color(UiTokens.darkBg),
                child: DecoratedBox(
                  decoration: callBackdrop,
                  child: SafeArea(child: body),
                ),
              )
            : Dialog(
                clipBehavior: Clip.antiAlias,
                child: DecoratedBox(
                  decoration: callBackdrop,
                  child: SizedBox(width: 360, child: body),
                ),
              ),
      ),
    );
  }

  Widget _body(BuildContext context, bool phone) {
    final l10n = context.l10n;
    final kind = call.isVideo ? l10n.callIncomingVideo : l10n.callIncomingAudio;
    final who = CallPerson(
      actor: call.isGroup ? '' : call.from,
      name: call.title,
      builder: (context, name, imageUrl) => Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          CallAvatar(
            name: name,
            imageUrl: imageUrl,
            group: call.isGroup,
            size: phone ? 128 : 96,
            ringing: true,
          ),
          const SizedBox(height: 8),
          Text(
            name,
            textAlign: TextAlign.center,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
                fontSize: UiTokens.textDisplay,
                fontWeight: FontWeight.w700,
                color: Colors.white),
          ),
          const SizedBox(height: 6),
          Text(
            call.isGroup ? '${call.caller} · $kind' : kind,
            textAlign: TextAlign.center,
            style: const TextStyle(
                fontSize: UiTokens.textBody, color: Colors.white70),
          ),
        ],
      ),
    );
    final answers = Row(
      mainAxisAlignment: MainAxisAlignment.spaceEvenly,
      children: [
        _AnswerButton(
          icon: Icons.call_end_rounded,
          label: l10n.callDecline,
          color: const Color(UiTokens.callEnd),
          onTap: () => onAnswer(false),
        ),
        _AnswerButton(
          icon: call.isVideo ? Icons.videocam_rounded : Icons.call_rounded,
          label: l10n.callAccept,
          color: const Color(UiTokens.callAnswer),
          onTap: () => onAnswer(true),
        ),
      ],
    );
    if (!phone) {
      return Padding(
        padding: const EdgeInsets.fromLTRB(24, 28, 24, 24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [who, const SizedBox(height: 28), answers],
        ),
      );
    }
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 24),
      child: Column(
        children: [
          Expanded(child: Center(child: SingleChildScrollView(child: who))),
          answers,
          const SizedBox(height: 36),
        ],
      ),
    );
  }
}

class _AnswerButton extends StatelessWidget {
  const _AnswerButton({
    required this.icon,
    required this.label,
    required this.color,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final Color color;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => MergeSemantics(
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onTap,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Material(
                color: color,
                shape: const CircleBorder(),
                child: InkWell(
                  customBorder: const CircleBorder(),
                  onTap: onTap,
                  child: SizedBox.square(
                    dimension: 74,
                    child: Icon(icon, size: 34, color: Colors.white),
                  ),
                ),
              ),
              const SizedBox(height: 10),
              Text(label,
                  style: const TextStyle(
                      fontSize: UiTokens.textLabel, color: Colors.white)),
            ],
          ),
        ),
      );
}
