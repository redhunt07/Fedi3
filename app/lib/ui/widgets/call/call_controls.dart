/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_media.dart';
import '../../../services/call/call_session.dart';
import '../../theme/ui_tokens.dart';

/// A device that is missing or refused is told, and the call goes on.
Future<void> tryCallAction(
    BuildContext context, Future<void> Function() action, String failed) async {
  final messenger = ScaffoldMessenger.of(context);
  try {
    await action();
  } catch (error) {
    debugPrint('Call control: $error');
    messenger.showSnackBar(SnackBar(content: Text(failed)));
  }
}

/// The buttons at the bottom of a call.
class CallControls extends StatelessWidget {
  const CallControls({super.key, required this.session});

  final CallSession session;

  /// Height of the bar, without the space of the system below it.
  static const double height = 116;

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final media = session.media;
    return Center(
      heightFactor: 1,
      child: Container(
        constraints: const BoxConstraints(maxWidth: 460),
        margin: const EdgeInsets.fromLTRB(10, 0, 10, 10),
        padding: const EdgeInsets.fromLTRB(8, 12, 8, 10),
        decoration: BoxDecoration(
          color: const Color(0xF0161A24),
          borderRadius: BorderRadius.circular(UiTokens.radiusSheet),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _CallButton(
              icon: media.micOn ? Icons.mic_rounded : Icons.mic_off_rounded,
              label: media.micOn ? l10n.callMute : l10n.callUnmute,
              active: !media.micOn,
              onTap: session.toggleMic,
            ),
            if (callOnMobile)
              _CallButton(
                icon: media.speakerOn
                    ? Icons.volume_up_rounded
                    : Icons.volume_down_rounded,
                label: l10n.callSpeaker,
                active: media.speakerOn,
                onTap: session.toggleSpeaker,
              ),
            _CallButton(
              icon: media.cameraOn
                  ? Icons.videocam_rounded
                  : Icons.videocam_off_rounded,
              label: l10n.callCamera,
              active: media.cameraOn,
              onTap: () => tryCallAction(
                  context, session.toggleCamera, l10n.callCameraFailed),
            ),
            _CallButton(
              icon: Icons.screen_share_rounded,
              label: l10n.callScreenShare,
              active: media.sharing,
              onTap: () => tryCallAction(
                  context, session.toggleScreen, l10n.callScreenShareFailed),
            ),
            _CallButton(
              icon: Icons.call_end_rounded,
              label: l10n.callEnd,
              danger: true,
              onTap: session.hangUp,
            ),
          ],
        ),
      ),
    );
  }
}

/// Turns to the other camera of the phone.
class SwitchCameraButton extends StatelessWidget {
  const SwitchCameraButton({super.key, required this.session});

  final CallSession session;

  @override
  Widget build(BuildContext context) => IconButton(
        tooltip: context.l10n.callSwitchCamera,
        onPressed: () => tryCallAction(
            context, session.switchCamera, context.l10n.callSwitchCameraFailed),
        iconSize: 20,
        color: Colors.white,
        style: IconButton.styleFrom(backgroundColor: Colors.black45),
        icon: const Icon(Icons.cameraswitch_rounded),
      );
}

/// A button: light when what it says is on.
class _CallButton extends StatelessWidget {
  const _CallButton({
    required this.icon,
    required this.label,
    required this.onTap,
    this.active = false,
    this.danger = false,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final bool active;
  final bool danger;

  @override
  Widget build(BuildContext context) => Expanded(
        child: Semantics(
          button: true,
          toggled: danger ? null : active,
          child: InkResponse(
            radius: 36,
            onTap: onTap,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                AnimatedContainer(
                  duration: const Duration(milliseconds: 160),
                  width: 52,
                  height: 52,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: danger
                        ? const Color(UiTokens.callEnd)
                        : active
                            ? Colors.white
                            : const Color(0x26FFFFFF),
                  ),
                  child: Icon(icon,
                      color: active ? const Color(0xFF12151D) : Colors.white,
                      size: 25),
                ),
                const SizedBox(height: 6),
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  textScaler: MediaQuery.textScalerOf(context)
                      .clamp(maxScaleFactor: 1.3),
                  style: const TextStyle(
                      fontSize: UiTokens.textBadge, color: Colors.white70),
                ),
              ],
            ),
          ),
        ),
      );
}
