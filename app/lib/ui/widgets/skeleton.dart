/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../theme/ui_tokens.dart';

/// Shape of a page while its content loads.
///
/// One slow fade moves all the blocks together: a single layer changes its
/// opacity and nothing inside is painted again. Without animations it is still.
class Skeleton extends StatefulWidget {
  const Skeleton({super.key, required this.child});

  /// Posts: author, text and, for one in two, a photo.
  factory Skeleton.posts({Key? key, int count = 3}) => Skeleton(
        key: key,
        child: Column(
          children: [
            for (var i = 0; i < count; i++) _PostShape(photo: i.isEven),
          ],
        ),
      );

  /// Rows with a picture and two lines: chats, people, notifications.
  factory Skeleton.rows({Key? key, int count = 8, double avatar = 52}) =>
      Skeleton(
        key: key,
        child: Column(
          children: [
            for (var i = 0; i < count; i++)
              _RowShape(avatar: avatar, width: 120.0 + (i * 37) % 70),
          ],
        ),
      );

  final Widget child;

  @override
  State<Skeleton> createState() => _SkeletonState();
}

class _SkeletonState extends State<Skeleton>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 900),
    value: 1,
    lowerBound: 0.45,
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _pulse.value = 1;
    } else if (!_pulse.isAnimating) {
      _pulse.repeat(reverse: true);
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
        child: FadeTransition(
          opacity: _pulse,
          // Never scrolls by itself, and may be taller than its place.
          child: SingleChildScrollView(
            physics: const NeverScrollableScrollPhysics(),
            primary: false,
            child: RepaintBoundary(child: widget.child),
          ),
        ),
      );
}

/// One grey block of a [Skeleton].
class SkeletonBlock extends StatelessWidget {
  const SkeletonBlock({
    super.key,
    this.width,
    this.height = 12,
    this.radius = 6,
  });

  const SkeletonBlock.circle(double size, {super.key})
      : width = size,
        height = size,
        radius = size / 2;

  final double? width;
  final double height;
  final double radius;

  @override
  Widget build(BuildContext context) => Container(
        width: width,
        height: height,
        decoration: BoxDecoration(
          color: Theme.of(context).colorScheme.surfaceContainerHighest,
          borderRadius: BorderRadius.circular(radius),
        ),
      );
}

class _PostShape extends StatelessWidget {
  const _PostShape({required this.photo});

  final bool photo;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.fromLTRB(14, 14, 14, 18),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const Row(
              children: [
                SkeletonBlock.circle(40),
                SizedBox(width: UiTokens.gapMd),
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SkeletonBlock(width: 130),
                    SizedBox(height: UiTokens.gapSm),
                    SkeletonBlock(width: 90, height: 10),
                  ],
                ),
              ],
            ),
            const SizedBox(height: 14),
            const SkeletonBlock(width: double.infinity),
            const SizedBox(height: UiTokens.gapSm),
            const SkeletonBlock(width: 220),
            if (photo) ...[
              const SizedBox(height: 14),
              const SkeletonBlock(
                  width: double.infinity, height: 260, radius: 12),
            ],
          ],
        ),
      );
}

class _RowShape extends StatelessWidget {
  const _RowShape({required this.avatar, required this.width});

  final double avatar;
  final double width;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
        child: Row(
          children: [
            SkeletonBlock.circle(avatar),
            const SizedBox(width: 14),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  SkeletonBlock(width: width),
                  const SizedBox(height: UiTokens.gapSm),
                  const SkeletonBlock(width: double.infinity, height: 10),
                ],
              ),
            ),
          ],
        ),
      );
}
