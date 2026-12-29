/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../../services/actor_repository.dart';
import '../../theme/ui_tokens.dart';
import '../chat/chat_avatar.dart';

/// Behind a call without video. Painted once.
const callBackdrop = BoxDecoration(
  gradient: LinearGradient(
    begin: Alignment.topCenter,
    end: Alignment.bottomCenter,
    colors: [Color(0xFF241F52), Color(UiTokens.darkBg)],
  ),
);

/// Name and picture of somebody in a call, from their profile when it is known.
class CallPerson extends StatefulWidget {
  const CallPerson({
    super.key,
    required this.actor,
    required this.name,
    required this.builder,
  });

  /// Empty for a group.
  final String actor;

  /// Shown until the profile arrives.
  final String name;
  final Widget Function(BuildContext context, String name, String imageUrl)
      builder;

  @override
  State<CallPerson> createState() => _CallPersonState();
}

class _CallPersonState extends State<CallPerson> {
  ActorProfile? _profile;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  @override
  void didUpdateWidget(CallPerson oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.actor == widget.actor) return;
    _profile = null;
    unawaited(_load());
  }

  Future<void> _load() async {
    final actor = widget.actor;
    if (actor.isEmpty) return;
    try {
      final profile = await ActorRepository.instance.getActor(actor);
      if (mounted && actor == widget.actor && profile != null) {
        setState(() => _profile = profile);
      }
    } catch (_) {
      // The call does not depend on the picture.
    }
  }

  @override
  Widget build(BuildContext context) {
    final name = _profile?.displayName.trim() ?? '';
    return widget.builder(
        context, name.isEmpty ? widget.name : name, _profile?.iconUrl ?? '');
  }
}

/// A large picture. While [ringing], rings leave it.
class CallAvatar extends StatelessWidget {
  const CallAvatar({
    super.key,
    required this.name,
    this.imageUrl = '',
    this.group = false,
    this.size = 120,
    this.ringing = false,
    this.speaking = false,
  });

  final String name;
  final String imageUrl;
  final bool group;
  final double size;
  final bool ringing;
  final bool speaking;

  @override
  Widget build(BuildContext context) {
    final accent = Theme.of(context).colorScheme.primary;
    final avatar =
        ChatAvatar(name: name, imageUrl: imageUrl, group: group, size: size);
    if (ringing) return _Rings(size: size, color: accent, child: avatar);
    return AnimatedContainer(
      duration: const Duration(milliseconds: 160),
      padding: const EdgeInsets.all(4),
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        border:
            Border.all(color: speaking ? accent : Colors.transparent, width: 3),
      ),
      child: avatar,
    );
  }
}

class _Rings extends StatefulWidget {
  const _Rings({required this.size, required this.color, required this.child});

  final double size;
  final Color color;
  final Widget child;

  @override
  State<_Rings> createState() => _RingsState();
}

class _RingsState extends State<_Rings> with SingleTickerProviderStateMixin {
  late final AnimationController _loop = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 2200),
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _loop.stop();
    } else if (!_loop.isAnimating) {
      _loop.repeat();
    }
  }

  @override
  void dispose() {
    _loop.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final area = widget.size * 1.7;
    return RepaintBoundary(
      child: SizedBox.square(
        dimension: area,
        child: Stack(
          alignment: Alignment.center,
          children: [
            for (final start in const [0.0, 0.5])
              AnimatedBuilder(
                animation: _loop,
                child: Container(
                  width: area,
                  height: area,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    border: Border.all(color: widget.color, width: 2),
                  ),
                ),
                builder: (context, ring) {
                  final step = (_loop.value + start) % 1;
                  return Opacity(
                    opacity: (1 - step) * 0.55,
                    child:
                        Transform.scale(scale: 0.58 + step * 0.42, child: ring),
                  );
                },
              ),
            widget.child,
          ],
        ),
      ),
    );
  }
}
