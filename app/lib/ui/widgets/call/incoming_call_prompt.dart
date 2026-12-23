/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../../core/core_api.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../services/app_activity.dart';
import '../../../services/call/call_session.dart';
import '../../../services/incoming_call_notifications.dart';
import '../../../services/notification_service.dart';
import '../../../services/sound_service.dart';
import '../../../state/app_state.dart';
import '../../screens/call_screen.dart';

/// Rings for the calls of every chat, wherever the user is in the app.
class IncomingCallListener {
  IncomingCallListener({required this.appState, required this.context});

  final AppState appState;

  /// The shell's context, or null once it is gone.
  final BuildContext? Function() context;
  IncomingCallNotifications? _calls;
  Route<bool>? _prompt;

  void start() {
    final config = appState.config;
    if (config == null || _calls != null) return;
    final base = config.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
    _calls = IncomingCallNotifications(
      api: CoreApi(config: config),
      selfActor: '$base/users/${config.username.trim()}',
      onInvite: (call) async => unawaited(_onInvite(call)),
      onEnded: () async => _close(),
    )..start();
  }

  void stop() {
    _calls?.stop();
    _calls = null;
    _close();
  }

  /// Looks for calls now. In the background Android has a service for it.
  void poll() {
    if (Platform.isAndroid && !AppActivity.foreground) return;
    unawaited(_calls?.poll());
  }

  void _close() {
    unawaited(NotificationService.cancelCallNotification());
    final prompt = _prompt;
    _prompt = null;
    // Another screen, such as a tapped notification, can be above it.
    if (prompt?.isActive ?? false) prompt!.navigator?.removeRoute(prompt);
  }

  Future<void> _onInvite(IncomingCall call) async {
    final current = CallSession.current.value;
    if (current != null) {
      final answer = current.crosses(call.signal);
      if (answer == true) return current.answerInstead(call.signal);
      // A group goes on without this account, which can join it afterwards.
      if (answer == null && !call.isGroup && call.callId != current.callId) {
        await _decline(call, reason: 'busy');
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
        threadId: call.threadId,
      ));
    }
    final accepted = await _ask(context, call);
    if (accepted == null) return;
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
          Navigator.of(context).pop(accept);
        },
      ),
    );
    _prompt = prompt;
    unawaited(SoundService.playCallLoop());
    final timeout = Timer(const Duration(seconds: 60), () {
      if (identical(_prompt, prompt)) _close();
    });
    final accepted =
        await Navigator.of(context, rootNavigator: true).push(prompt);
    timeout.cancel();
    if (_prompt == null) unawaited(SoundService.stopCall());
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

class IncomingCallDialog extends StatelessWidget {
  const IncomingCallDialog(
      {super.key, required this.call, required this.onAnswer});

  final IncomingCall call;
  final ValueChanged<bool> onAnswer;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final theme = Theme.of(context);
    final kind = call.isVideo ? l10n.callIncomingVideo : l10n.callIncomingAudio;
    return PopScope(
      // The back button must not silently refuse a call.
      canPop: false,
      child: AlertDialog(
        title: Text(l10n.callIncoming),
        content: Row(
          children: [
            CircleAvatar(
              radius: 24,
              backgroundColor: theme.colorScheme.primary.withAlpha(35),
              child: Icon(
                call.isGroup
                    ? Icons.groups_rounded
                    : call.isVideo
                        ? Icons.videocam_rounded
                        : Icons.call_rounded,
                color: theme.colorScheme.primary,
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(call.title),
                  Text(
                    call.isGroup ? '${call.caller} · $kind' : kind,
                    style: theme.textTheme.labelSmall,
                  ),
                ],
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => onAnswer(false),
            child: Text(l10n.callDecline),
          ),
          FilledButton(
            onPressed: () => onAnswer(true),
            child: Text(l10n.callAccept),
          ),
        ],
      ),
    );
  }
}
