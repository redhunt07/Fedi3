/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/voice/voice_player.dart';
import '../../../services/voice/waveform.dart';
import '../call/call_labels.dart';
import 'waveform_view.dart';
import '../../theme/ui_tokens.dart';

/// A voice message, or another sound, in a chat.
class VoiceTile extends StatelessWidget {
  const VoiceTile({
    super.key,
    required this.url,
    this.isSelf = false,
    this.duration,
    this.waveform,
  });

  final String url;
  final bool isSelf;

  /// Length and shape given by the sender. Without them the length is known
  /// when it plays.
  final Duration? duration;
  final String? waveform;

  /// For the sounds without a shape.
  static final List<double> _flat = List.filled(Waveform.bars, 0.25);

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = isSelf ? Colors.white : scheme.onSurface;
    final player = VoicePlayer.instance;
    final shape = Waveform.decode(waveform);
    return Container(
      width: 260,
      padding: const EdgeInsets.fromLTRB(6, 6, 10, 6),
      decoration: BoxDecoration(
        color: isSelf
            ? Colors.white.withAlpha(28)
            : scheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
      ),
      child: ListenableBuilder(
        listenable: player,
        builder: (context, _) {
          final current = player.isCurrent(url);
          final length = current && player.duration > Duration.zero
              ? player.duration
              : duration ?? Duration.zero;
          final position = current ? player.position : Duration.zero;
          final progress = length == Duration.zero
              ? 0.0
              : (position.inMilliseconds / length.inMilliseconds)
                  .clamp(0.0, 1.0);
          return Row(
            children: [
              _button(context, player, current, color),
              const SizedBox(width: 6),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    SizedBox(
                      height: 26,
                      child: WaveformView(
                        levels: shape.isEmpty ? _flat : shape,
                        color: color,
                        progress: current ? progress : 0,
                        onSeek: current ? player.seek : null,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      length == Duration.zero
                          ? context.l10n.chatAudioNote
                          : callClock(current ? position : length),
                      style: TextStyle(
                        fontSize: UiTokens.textBadge,
                        color: color.withAlpha(190),
                        fontFeatures: const [FontFeature.tabularFigures()],
                      ),
                    ),
                  ],
                ),
              ),
              if (current)
                TextButton(
                  onPressed: player.nextSpeed,
                  style: TextButton.styleFrom(
                    foregroundColor: color,
                    minimumSize: const Size(44, 36),
                    padding: EdgeInsets.zero,
                  ),
                  child: Text('${_number(player.speed)}×'),
                ),
            ],
          );
        },
      ),
    );
  }

  Widget _button(
      BuildContext context, VoicePlayer player, bool current, Color color) {
    final failed = player.failed == url;
    final playing = current && player.playing;
    final loading = current && player.loading;
    return SizedBox.square(
      dimension: 42,
      child: IconButton(
        padding: EdgeInsets.zero,
        tooltip: failed
            ? context.l10n.retry
            : playing
                ? context.l10n.voicePause
                : context.l10n.voicePlay,
        onPressed: loading ? null : () => player.toggle(url),
        icon: loading
            ? SizedBox.square(
                dimension: 18,
                child: CircularProgressIndicator(strokeWidth: 2, color: color),
              )
            : Icon(
                failed
                    ? Icons.refresh_rounded
                    : playing
                        ? Icons.pause_rounded
                        : Icons.play_arrow_rounded,
                color: color,
                size: 28,
              ),
      ),
    );
  }

  static String _number(double speed) =>
      speed == speed.roundToDouble() ? '${speed.round()}' : '$speed';
}
