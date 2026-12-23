/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_media.dart';
import '../../../services/call/call_session.dart';
import '../../theme/ui_tokens.dart';

/// The buttons at the bottom of a call.
class CallControls extends StatelessWidget {
  const CallControls({super.key, required this.session});

  final CallSession session;

  /// A device that is missing or refused is told, and the call goes on.
  Future<void> _try(BuildContext context, Future<void> Function() action,
      String failed) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await action();
    } catch (error) {
      debugPrint('Call control: $error');
      messenger.showSnackBar(SnackBar(content: Text(failed)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final media = session.media;
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.fromLTRB(16, 10, 16, 16),
      decoration: BoxDecoration(
        color: const Color(UiTokens.darkSurface),
        borderRadius: const BorderRadius.vertical(
          top: Radius.circular(UiTokens.radiusCard),
        ),
        border: Border.all(color: const Color(UiTokens.darkBorder)),
      ),
      child: Wrap(
        alignment: WrapAlignment.center,
        spacing: 20,
        runSpacing: 12,
        children: [
          _CallButton(
            icon: media.micOn ? Icons.mic_rounded : Icons.mic_off_rounded,
            label: media.micOn ? l10n.callMute : l10n.callUnmute,
            active: media.micOn,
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
            onTap: () =>
                _try(context, session.toggleCamera, l10n.callCameraFailed),
          ),
          if (callOnMobile && media.cameraOn)
            _CallButton(
              icon: Icons.cameraswitch_rounded,
              label: l10n.callSwitchCamera,
              onTap: () => _try(
                  context, session.switchCamera, l10n.callSwitchCameraFailed),
            ),
          _CallButton(
            icon: Icons.screen_share_rounded,
            label: l10n.callScreenShare,
            active: media.sharing,
            onTap: () =>
                _try(context, session.toggleScreen, l10n.callScreenShareFailed),
          ),
          _CallButton(
            icon: Icons.call_end_rounded,
            label: l10n.callEnd,
            danger: true,
            onTap: session.hangUp,
          ),
        ],
      ),
    );
  }
}

class _CallButton extends StatelessWidget {
  const _CallButton({
    required this.icon,
    required this.label,
    required this.onTap,
    this.active = true,
    this.danger = false,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final bool active;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    final color = danger
        ? const Color(0xFFFF5A6E)
        : (active ? colors.primary : colors.onSurfaceVariant);
    return Semantics(
      button: true,
      child: InkWell(
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        onTap: onTap,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 50,
              height: 50,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: danger ? color : color.withAlpha(30),
                border: Border.all(color: color.withAlpha(90)),
              ),
              child: Icon(icon, color: danger ? Colors.white : color, size: 24),
            ),
            const SizedBox(height: 4),
            Text(label,
                style: const TextStyle(fontSize: 11, color: Colors.white70)),
          ],
        ),
      ),
    );
  }
}
