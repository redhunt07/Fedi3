/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/post_views.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../screens/chat_thread_screen.dart';
import '../utils/app_sheet.dart';
import 'fedi3_ui.dart';
import 'person_tile.dart';
import 'status_avatar.dart';
import '../theme/ui_tokens.dart';

/// `1234` as `1.2K`, in the language of the app.
String compactCount(BuildContext context, int value) => NumberFormat.compact(
        locale: Localizations.localeOf(context).toLanguageTag())
    .format(value);

const _likeRed = Color(UiTokens.like);

/// Under a story of this account: the pictures of the last who watched it, and
/// how many they are.
class StoryViewersBar extends StatelessWidget {
  const StoryViewersBar({super.key, required this.views, required this.onTap});

  final PostViews views;
  final VoidCallback onTap;

  static const _size = 26.0;
  static const _step = 17.0;

  @override
  Widget build(BuildContext context) {
    final faces = views.viewers.take(3).toList();
    return Align(
      alignment: Alignment.centerLeft,
      child: Semantics(
        button: true,
        child: InkWell(
          onTap: onTap,
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (faces.isEmpty)
                  const Icon(Icons.visibility_outlined, color: Colors.white)
                else
                  SizedBox(
                    width: _size + 2 + _step * (faces.length - 1),
                    height: _size + 2,
                    child: Stack(
                      children: [
                        for (final (i, viewer) in faces.indexed)
                          Positioned(
                            left: _step * i,
                            child: Container(
                              padding: const EdgeInsets.all(1),
                              decoration: const BoxDecoration(
                                  shape: BoxShape.circle, color: Colors.white),
                              child: _Face(
                                  key: ValueKey(viewer.actor),
                                  actor: viewer.actor,
                                  size: _size),
                            ),
                          ),
                      ],
                    ),
                  ),
                const SizedBox(width: 10),
                Flexible(
                  child: Text(
                    context.l10n.storySeenBy(
                        views.count, compactCount(context, views.count)),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                        color: Colors.white, fontWeight: FontWeight.w600),
                  ),
                ),
                const SizedBox(width: 6),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _Face extends StatefulWidget {
  const _Face({super.key, required this.actor, required this.size});

  final String actor;
  final double size;

  @override
  State<_Face> createState() => _FaceState();
}

class _FaceState extends State<_Face> {
  late final Future<ActorProfile?> _profile =
      ActorRepository.instance.getActor(widget.actor);

  @override
  Widget build(BuildContext context) => FutureBuilder<ActorProfile?>(
        future: _profile,
        builder: (context, snapshot) => StatusAvatar(
            imageUrl: snapshot.data?.iconUrl ?? '', size: widget.size),
      );
}

/// Who watched a story of this account. [views] can change while it is open.
Future<void> showStoryViewers(
  BuildContext context, {
  required AppState appState,
  required ValueNotifier<PostViews> views,
}) =>
    showAppSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => FractionallySizedBox(
        heightFactor: 0.7,
        child: ValueListenableBuilder(
          valueListenable: views,
          builder: (context, value, _) =>
              StoryViewersList(appState: appState, views: value),
        ),
      ),
    );

class StoryViewersList extends StatelessWidget {
  const StoryViewersList(
      {super.key, required this.appState, required this.views});

  final AppState appState;
  final PostViews views;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final theme = Theme.of(context);
    final likes = views.viewers.where((v) => v.liked).length;
    Widget total(IconData icon, int count, String label, {Color? color}) =>
        Semantics(
          label: label,
          excludeSemantics: true,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 22, color: color),
              const SizedBox(width: 6),
              Text(compactCount(context, count),
                  style: theme.textTheme.titleMedium
                      ?.copyWith(fontWeight: FontWeight.w700)),
            ],
          ),
        );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 0, 16, 12),
          child: Row(
            children: [
              total(
                  Icons.visibility_outlined,
                  views.count,
                  l.storySeenBy(
                      views.count, compactCount(context, views.count))),
              if (likes > 0) ...[
                const SizedBox(width: 20),
                total(Icons.favorite_rounded, likes, '${l.storyLike}: $likes',
                    color: _likeRed),
              ],
            ],
          ),
        ),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 14, 16, 6),
          child: Text(l.storyViewers,
              style: theme.textTheme.titleMedium
                  ?.copyWith(fontWeight: FontWeight.w700)),
        ),
        Expanded(
          child: views.viewers.isEmpty
              ? SingleChildScrollView(
                  padding: const EdgeInsets.all(24),
                  child: EmptyState(
                    icon: Icons.visibility_outlined,
                    title: l.storySeenBy(0, '0'),
                    message: l.storyViewersHint,
                  ),
                )
              : ListView.builder(
                  itemCount: views.viewers.length,
                  itemBuilder: (context, index) {
                    final viewer = views.viewers[index];
                    return PersonTile(
                      key: ValueKey(viewer.actor),
                      appState: appState,
                      actorUrl: viewer.actor,
                      showStatus: false,
                      badge: viewer.liked ? const _LikeBadge() : null,
                      trailing: _MessageButton(
                          appState: appState, actor: viewer.actor),
                    );
                  },
                ),
        ),
      ],
    );
  }
}

class _LikeBadge extends StatelessWidget {
  const _LikeBadge();

  @override
  Widget build(BuildContext context) => Semantics(
        label: context.l10n.storyLike,
        child: Container(
          padding: const EdgeInsets.all(2),
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: Theme.of(context).colorScheme.surfaceContainerLow,
          ),
          child: const Icon(Icons.favorite_rounded, size: 15, color: _likeRed),
        ),
      );
}

class _MessageButton extends StatefulWidget {
  const _MessageButton({required this.appState, required this.actor});

  final AppState appState;
  final String actor;

  @override
  State<_MessageButton> createState() => _MessageButtonState();
}

class _MessageButtonState extends State<_MessageButton> {
  bool _busy = false;

  Future<void> _open() async {
    final config = widget.appState.config;
    if (config == null) return;
    final l = context.l10n;
    setState(() => _busy = true);
    try {
      final resp = await CoreApi(config: config)
          .createChatThread(recipients: [widget.actor]);
      final thread = resp['thread_id']?.toString() ?? '';
      if (!mounted) return;
      if (thread.isEmpty) throw StateError(l.chatNewFailed);
      unawaited(Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => ChatThreadScreen(
          appState: widget.appState,
          threadId: thread,
          title:
              '@${Uri.tryParse(widget.actor)?.pathSegments.lastOrNull ?? ''}',
        ),
      )));
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(
          content:
              Text(e is StateError ? e.message : l.settingsErr(e.toString()))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => IconButton(
        tooltip: context.l10n.storyMessageViewer,
        onPressed: _busy ? null : _open,
        icon: Transform.rotate(
            angle: -0.45, child: const Icon(Icons.send_outlined, size: 22)),
      );
}
