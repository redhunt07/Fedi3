/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/voice/voice_player.dart';
import '../../utils/media_url.dart';
import '../call/call_labels.dart';
import '../fedi_media_player.dart';
import '../network_picture.dart';
import '../../theme/ui_tokens.dart';

/// A video message in a chat: a circle that plays where it is.
class VideoNoteTile extends StatefulWidget {
  const VideoNoteTile({super.key, required this.url, this.duration});

  final String url;
  final Duration? duration;

  @override
  State<VideoNoteTile> createState() => _VideoNoteTileState();
}

class _VideoNoteTileState extends State<VideoNoteTile> {
  static const _size = 200.0;

  /// The player exists only while the message plays: each one has a decoder.
  bool _open = false;
  bool _paused = false;
  Duration _position = Duration.zero;
  Duration _length = Duration.zero;

  void _toggle() {
    if (!_open || _paused) unawaited(VoicePlayer.instance.stop());
    setState(() {
      _paused = _open && !_paused;
      _open = true;
    });
  }

  void _onProgress(Duration position, Duration length) {
    if (!mounted) return;
    setState(() {
      _position = position;
      _length = length;
    });
  }

  void _onCompleted() {
    if (!mounted) return;
    setState(() {
      _open = false;
      _paused = false;
      _position = Duration.zero;
    });
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final length = _length > Duration.zero ? _length : widget.duration;
    final playing = _open && !_paused;
    return Semantics(
      button: true,
      label: '${l10n.chatVideoNote}. '
          '${playing ? l10n.voicePause : l10n.voicePlay}',
      child: SizedBox.square(
        dimension: _size,
        child: Stack(
          fit: StackFit.expand,
          children: [
            Padding(
              padding: const EdgeInsets.all(5),
              child: ClipOval(
                child: ColoredBox(
                  color: scheme.surfaceContainerHighest,
                  child: _open ? _player() : _poster(scheme),
                ),
              ),
            ),
            if (_open && length != null && length > Duration.zero)
              CircularProgressIndicator(
                value: (_position.inMilliseconds / length.inMilliseconds)
                    .clamp(0.0, 1.0),
                strokeWidth: 3,
                color: scheme.primary,
              ),
            if (!playing)
              const IgnorePointer(
                child: Icon(Icons.play_circle_fill_rounded,
                    color: Colors.white, size: 52),
              ),
            if (length != null)
              Align(
                alignment: const Alignment(0, 0.82),
                child: IgnorePointer(child: _clock(length)),
              ),
            Material(
              type: MaterialType.transparency,
              child: InkWell(
                customBorder: const CircleBorder(),
                onTap: _toggle,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _player() => FediMediaPlayer(
        url: widget.url,
        autoplay: true,
        fit: BoxFit.cover,
        showControls: false,
        posterUrl: thumbUrl(widget.url),
        paused: _paused,
        onProgress: _onProgress,
        onCompleted: _onCompleted,
      );

  Widget _poster(ColorScheme scheme) => networkPicture(
        thumbUrl(widget.url),
        fit: BoxFit.cover,
        cacheWidth: 480,
        errorBuilder: (_, __, ___) =>
            Icon(Icons.videocam_rounded, color: scheme.outline, size: 40),
      );

  Widget _clock(Duration length) => DecoratedBox(
        decoration: BoxDecoration(
          color: Colors.black.withAlpha(140),
          borderRadius: BorderRadius.circular(UiTokens.radiusSm),
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
          child: Text(
            callClock(_open ? _position : length),
            style: const TextStyle(
              color: Colors.white,
              fontSize: UiTokens.textBadge,
              fontFeatures: [FontFeature.tabularFigures()],
            ),
          ),
        ),
      );
}
