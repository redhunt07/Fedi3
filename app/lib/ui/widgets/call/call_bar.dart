/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_session.dart';
import '../../screens/call_screen.dart';
import 'call_labels.dart';
import 'call_layer.dart';
import '../../theme/ui_tokens.dart';

/// The call in progress while its screen is closed: a tap goes back to it.
///
/// It sits above [child], which is the whole app, so that the call can be
/// ended from any screen.
class CallBarHost extends StatelessWidget {
  const CallBarHost({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: Listenable.merge([CallSession.current, CallScreen.visible]),
        builder: (context, child) {
          final session = CallSession.current.value;
          final shown = session != null && !CallScreen.visible.value;
          return Column(
            children: [
              if (shown) _CallBar(session: session),
              Expanded(
                // The bar already keeps clear of the status bar.
                child: MediaQuery.removePadding(
                  context: context,
                  removeTop: shown,
                  child: child!,
                ),
              ),
            ],
          );
        },
        child: child,
      );
}

class _CallBar extends StatelessWidget {
  const _CallBar({required this.session});

  final CallSession session;

  void _open(BuildContext context) => CallLayer.push(
      context,
      MaterialPageRoute<void>(
          builder: (_) => CallScreen.resume(session: session)));

  @override
  Widget build(BuildContext context) {
    const color = Colors.white;
    return Material(
      color: const Color(UiTokens.callAnswer),
      child: SafeArea(
        bottom: false,
        child: SizedBox(
          height: 40,
          child: Row(
            children: [
              Expanded(
                child: Semantics(
                  button: true,
                  label: context.l10n.callReturn,
                  child: InkWell(
                    onTap: () => _open(context),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 14),
                      child: Row(
                        children: [
                          Icon(
                            session.hasVideo
                                ? Icons.videocam_rounded
                                : Icons.call_rounded,
                            size: 18,
                            color: color,
                          ),
                          const SizedBox(width: 8),
                          Flexible(
                            child: Text(
                              session.title,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                  color: color, fontWeight: FontWeight.w600),
                            ),
                          ),
                          const SizedBox(width: 8),
                          CallStatusText(
                            session: session,
                            style: const TextStyle(
                                color: color, fontSize: UiTokens.textCaption),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              ListenableBuilder(
                listenable: session,
                builder: (context, _) => IconButton(
                  onPressed: session.toggleMic,
                  iconSize: 20,
                  color: color,
                  icon: Icon(session.media.micOn
                      ? Icons.mic_rounded
                      : Icons.mic_off_rounded),
                ),
              ),
              IconButton(
                onPressed: session.hangUp,
                iconSize: 20,
                color: color,
                icon: const Icon(Icons.call_end_rounded),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
