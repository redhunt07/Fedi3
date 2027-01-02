/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/video_compressor.dart';
import '../theme/ui_tokens.dart';

/// Shows how far the conversion of a video is. Takes no space otherwise.
class VideoProgress extends StatelessWidget {
  const VideoProgress({super.key, this.color});

  final Color? color;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<int?>(
      valueListenable: VideoCompressor.progress,
      builder: (context, percent, _) {
        if (percent == null) return const SizedBox.shrink();
        return Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                context.l10n.mediaPreparingVideo(percent),
                style: TextStyle(fontSize: UiTokens.textCaption, color: color),
              ),
              const SizedBox(height: 4),
              LinearProgressIndicator(value: percent / 100, color: color),
            ],
          ),
        );
      },
    );
  }
}
