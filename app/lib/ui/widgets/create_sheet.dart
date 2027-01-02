/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../screens/compose_screen.dart';
import '../screens/live_screen.dart';
import '../screens/visual_feed_screen.dart';
import '../utils/app_sheet.dart';
import '../theme/ui_tokens.dart';

/// What the "+" on the home bar can create.
enum CreateKind { post, story, reel, live }

bool get _mobile => Platform.isAndroid || Platform.isIOS;

/// Opens the create menu (post, story, reel, live) and then the chosen
/// composer. Returns what was opened, or null when the sheet was dismissed.
Future<CreateKind?> showCreateSheet(
    BuildContext context, AppState appState) async {
  final running = appState.isRunning;
  final kind = await showAppSheet<CreateKind>(
    context: context,
    showDragHandle: true,
    builder: (context) {
      final l = context.l10n;
      final scheme = Theme.of(context).colorScheme;
      Widget tile(CreateKind kind, IconData icon, String title, String hint,
          {bool enabled = true, Color? color}) {
        return ListTile(
          enabled: enabled && running,
          leading: Container(
            width: 42,
            height: 42,
            decoration: BoxDecoration(
              color: (color ?? scheme.primary).withAlpha(36),
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
            ),
            child: Icon(icon, color: color ?? scheme.primary),
          ),
          title:
              Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
          subtitle: Text(enabled ? hint : l.createMobileOnly),
          onTap: () => Navigator.of(context).pop(kind),
        );
      }

      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
            child: Text(l.createTitle,
                textAlign: TextAlign.center,
                style: Theme.of(context)
                    .textTheme
                    .titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
          ),
          const Divider(height: 1),
          tile(CreateKind.post, Icons.grid_on_rounded, l.createPost,
              l.createPostHint),
          tile(CreateKind.story, Icons.add_circle_outline_rounded,
              l.createStory, l.createStoryHint,
              enabled: _mobile),
          tile(CreateKind.reel, Icons.slow_motion_video_rounded, l.createReel,
              l.createReelHint,
              enabled: _mobile),
          tile(CreateKind.live, Icons.sensors_rounded, l.createLive,
              l.createLiveHint,
              color: liveRed),
          const SizedBox(height: 8),
        ],
      );
    },
  );
  if (kind == null || !context.mounted) return null;
  switch (kind) {
    case CreateKind.post:
      await Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => ComposeScreen(appState: appState),
      ));
    case CreateKind.story:
    case CreateKind.reel:
      await Navigator.of(context).push(MaterialPageRoute<bool>(
        builder: (_) => VisualComposer(
          appState: appState,
          kind: kind == CreateKind.story ? 'story' : 'reel',
        ),
      ));
    case CreateKind.live:
      await showGoLiveSheet(context, appState);
  }
  return kind;
}
