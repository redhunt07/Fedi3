/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../screens/profile_screen.dart';
import '../utils/app_sheet.dart';
import 'actor_hover_card.dart';
import 'instance_badge.dart';
import 'status_avatar.dart';
import '../theme/ui_tokens.dart';

/// An account named in a text: picture, short name and badge of its server.
/// With the mouse its preview shows on hover and a click opens the profile; with
/// a finger the tap shows the preview, which leads to the profile.
class MentionPill extends StatefulWidget {
  const MentionPill({
    super.key,
    required this.appState,
    required this.actorUrl,
    required this.label,
    this.solid = false,
  });

  final AppState appState;
  final String actorUrl;

  /// As it was written: `@name` or `@name@server`.
  final String label;

  /// Hides what is behind, to be read on a coloured bubble.
  final bool solid;

  @override
  State<MentionPill> createState() => _MentionPillState();
}

class _MentionPillState extends State<MentionPill> {
  ActorProfile? _actor;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant MentionPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.actorUrl != widget.actorUrl) _load();
  }

  Future<void> _load() async {
    final url = widget.actorUrl.trim();
    if (url.isEmpty) return;
    final p = await ActorRepository.instance.getActor(url);
    if (!mounted || url != widget.actorUrl.trim()) return;
    setState(() => _actor = p);
  }

  void _openProfile() {
    final url = widget.actorUrl.trim();
    if (url.isEmpty) return;
    Navigator.of(context).push(MaterialPageRoute(
        builder: (_) =>
            ProfileScreen(appState: widget.appState, actorUrl: url)));
  }

  void _tap() {
    if (RendererBinding.instance.mouseTracker.mouseIsConnected) {
      return _openProfile();
    }
    final url = widget.actorUrl.trim();
    if (url.isEmpty) return;
    showAppSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (sheet) => Padding(
        padding: const EdgeInsets.fromLTRB(20, 0, 20, 16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ActorPreview(actorUrl: url),
            const SizedBox(height: 16),
            FilledButton(
              onPressed: () {
                Navigator.of(sheet).pop();
                _openProfile();
              },
              child: Text(sheet.l10n.reelsViewProfile),
            ),
          ],
        ),
      ),
    );
  }

  String get _name {
    final known = _actor?.preferredUsername ?? '';
    if (known.isNotEmpty) return known;
    return widget.label.trim().replaceFirst(RegExp('^@'), '').split('@').first;
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return ActorHoverCard(
      actorUrl: widget.actorUrl,
      onTap: _tap,
      child: Container(
        // Low enough to sit in a line of text without pushing the others away.
        padding: const EdgeInsets.fromLTRB(4, 2, 4, 2),
        decoration: BoxDecoration(
          color: widget.solid
              ? scheme.surface
              : scheme.surfaceContainerHighest.withAlpha(140),
          borderRadius: BorderRadius.circular(UiTokens.radiusPill),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            _TinyAvatar(
              url: (_actor?.iconUrl ?? '').trim(),
              size: 18,
              showStatus: true,
              statusKey: _actor?.statusKey,
            ),
            const SizedBox(width: 6),
            Flexible(
              child: Text(
                _name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                    color: scheme.onSurface,
                    fontSize: UiTokens.textCaption,
                    fontWeight: FontWeight.w600),
              ),
            ),
            const SizedBox(width: 6),
            Flexible(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 170),
                // The preview says the same: no tooltip on top of it.
                child: IgnorePointer(
                  child: InstanceBadge(
                    actorUrl: widget.actorUrl,
                    isFedi3: _actor?.isFedi3 ?? false,
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _TinyAvatar extends StatelessWidget {
  const _TinyAvatar({
    required this.url,
    required this.size,
    this.showStatus = false,
    this.statusKey,
  });

  final String url;
  final double size;
  final bool showStatus;
  final String? statusKey;

  @override
  Widget build(BuildContext context) {
    return StatusAvatar(
      imageUrl: url,
      size: size,
      showStatus: showStatus,
      statusKey: statusKey,
    );
  }
}
