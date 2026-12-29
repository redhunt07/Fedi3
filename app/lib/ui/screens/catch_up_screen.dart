/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../widgets/catch_up_card.dart';
import '../widgets/timeline_activity_card.dart';

/// The posts of "What I missed", in their two groups. Pops `true` when the
/// reader says they are caught up.
class CatchUpScreen extends StatelessWidget {
  const CatchUpScreen(
      {super.key, required this.appState, required this.catchUp});

  final AppState appState;
  final CatchUp catchUp;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final edge = postsEdgeToEdge(context);
    final scheme = Theme.of(context).colorScheme;
    final side = edge ? 0.0 : 16.0;

    Widget section(String title, String hint) => Padding(
          padding: const EdgeInsets.fromLTRB(16, 18, 16, 10),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Semantics(
                header: true,
                child: Text(title,
                    style: Theme.of(context)
                        .textTheme
                        .titleMedium
                        ?.copyWith(fontWeight: FontWeight.w800)),
              ),
              const SizedBox(height: 2),
              Text(hint,
                  style: TextStyle(
                      color: scheme.onSurfaceVariant,
                      fontSize: UiTokens.textMeta)),
            ],
          ),
        );

    Widget post(Map<String, dynamic> activity) => Padding(
          padding: EdgeInsets.fromLTRB(side, 0, side, edge ? 0 : 12),
          child: TimelineActivityCard(
            key: ValueKey(activity['id']),
            appState: appState,
            activity: activity,
          ),
        );

    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(
        title: Text(l.catchUpTitle),
        backgroundColor: postBackground(context),
      ),
      body: Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          // Built as they scroll in: each post may carry photos and videos.
          child: CustomScrollView(
            slivers: [
              if (catchUp.quiet.isNotEmpty) ...[
                SliverToBoxAdapter(
                    child: section(l.catchUpQuietSection, l.catchUpQuietHint)),
                SliverList.builder(
                  itemCount: catchUp.quiet.length,
                  itemBuilder: (context, i) => post(catchUp.quiet[i]),
                ),
              ],
              if (catchUp.shared.isNotEmpty) ...[
                SliverToBoxAdapter(
                    child:
                        section(l.catchUpSharedSection, l.catchUpSharedHint)),
                SliverList.builder(
                  itemCount: catchUp.shared.length,
                  itemBuilder: (context, i) => post(catchUp.shared[i]),
                ),
              ],
              SliverList.list(
                children: [
                  if (catchUp.isEmpty)
                    Padding(
                      padding: const EdgeInsets.all(32),
                      child: Text(l.catchUpEmpty, textAlign: TextAlign.center),
                    ),
                  Padding(
                    padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
                    child: Text(
                      l.catchUpPrivacy,
                      textAlign: TextAlign.center,
                      style: TextStyle(
                          color: scheme.onSurfaceVariant,
                          fontSize: UiTokens.textMeta),
                    ),
                  ),
                  Center(
                    child: FilledButton.icon(
                      onPressed: () => Navigator.of(context).pop(true),
                      icon: const Icon(Icons.done_all_rounded),
                      label: Text(l.catchUpDone),
                    ),
                  ),
                  const SizedBox(height: 24),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
