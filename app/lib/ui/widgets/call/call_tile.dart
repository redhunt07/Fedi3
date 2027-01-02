/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:math' as math;

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_session.dart';
import '../../theme/ui_tokens.dart';
import 'call_person.dart';

/// One person of the call: the picture, or the photo of the profile when there
/// is none.
class CallTile extends StatelessWidget {
  const CallTile({
    super.key,
    required this.person,
    this.zoom = false,
    this.alone = false,
  });

  final CallParticipant person;

  /// A shared screen can be enlarged to read it on a phone.
  final bool zoom;

  /// The only other person: the tile is the whole screen, whose bar says who
  /// it is.
  final bool alone;

  @override
  Widget build(BuildContext context) => CallPerson(
        actor: person.actor,
        name: person.name,
        builder: alone ? _whole : _tile,
      );

  Widget _tile(BuildContext context, String name, String imageUrl) {
    final accent = Theme.of(context).colorScheme.primary;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 160),
      decoration: BoxDecoration(
        color: const Color(UiTokens.darkSurface),
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
      ),
      // Above the picture, so that who speaks does not make it smaller.
      foregroundDecoration: BoxDecoration(
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        border: Border.all(
          color: person.speaking ? accent : const Color(UiTokens.darkBorder),
          width: person.speaking ? 3 : 1,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (person.showsVideo)
            _picture()
          else
            Center(
              child: LayoutBuilder(
                builder: (context, box) => CallAvatar(
                  name: name,
                  imageUrl: imageUrl,
                  size: (box.biggest.shortestSide * 0.45).clamp(36.0, 112.0),
                ),
              ),
            ),
          Positioned(
            left: 8,
            right: 8,
            bottom: 8,
            child: Align(
              alignment: Alignment.centerLeft,
              child: _caption(context, name),
            ),
          ),
        ],
      ),
    );
  }

  Widget _whole(BuildContext context, String name, String imageUrl) {
    if (person.showsVideo) return _picture();
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            CallAvatar(
                name: name, imageUrl: imageUrl, speaking: person.speaking),
            const SizedBox(height: 18),
            Text(
              name,
              textAlign: TextAlign.center,
              style: const TextStyle(
                  fontSize: UiTokens.textDisplay,
                  fontWeight: FontWeight.w700,
                  color: Colors.white),
            ),
            if (person.muted || person.weak || !person.connected) ...[
              const SizedBox(height: 10),
              _caption(context, ''),
            ],
          ],
        ),
      ),
    );
  }

  Widget _picture() => LayoutBuilder(
        builder: (context, box) => ValueListenableBuilder(
          valueListenable: person.renderer!,
          builder: (context, value, _) {
            // Filling the space loses the edges: only a camera held the same
            // way as the space does it, never a shared screen.
            final sameWay = value.width > 0 &&
                (value.aspectRatio > 1) == (box.maxWidth > box.maxHeight);
            final view = RTCVideoView(
              person.renderer!,
              objectFit: sameWay && !person.screen
                  ? RTCVideoViewObjectFit.RTCVideoViewObjectFitCover
                  : RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
            );
            return zoom ? InteractiveViewer(maxScale: 5, child: view) : view;
          },
        ),
      );

  /// Readable on any picture.
  Widget _caption(BuildContext context, String name) {
    final text = [
      if (name.isNotEmpty) name,
      if (!person.connected) context.l10n.callConnecting,
    ].join(' · ');
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: Colors.black54,
        borderRadius: BorderRadius.circular(UiTokens.radiusSm),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (person.muted)
            const Icon(Icons.mic_off_rounded,
                size: 16, color: Color(0xFFFF8A98)),
          if (person.weak) ...[
            if (person.muted) const SizedBox(width: 4),
            Tooltip(
              message: context.l10n.callWeakConnection,
              child: const Icon(Icons.signal_cellular_alt_1_bar_rounded,
                  size: 16, color: Colors.amberAccent),
            ),
          ],
          if (text.isNotEmpty) ...[
            if (person.muted || person.weak) const SizedBox(width: 5),
            Flexible(
              child: Text(
                text,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                    fontSize: UiTokens.textCaption, color: Colors.white),
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Everybody in the call. A shared screen, or the person that the user taps,
/// takes most of the space.
class CallStage extends StatefulWidget {
  const CallStage({super.key, required this.people, this.onTap});

  final List<CallParticipant> people;

  /// Told of every tap first. True when the tap is used up.
  final bool Function()? onTap;

  @override
  State<CallStage> createState() => _CallStageState();
}

class _CallStageState extends State<CallStage> {
  String? _pinned;

  static const _gap = 8.0;

  @override
  Widget build(BuildContext context) {
    final people = widget.people;
    final large = people.where((p) => p.actor == _pinned).firstOrNull ??
        people.where((p) => p.screen && p.showsVideo).firstOrNull;
    if (people.length == 1) {
      final person = people.first;
      return GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: widget.onTap,
        child: CallTile(person: person, zoom: person.screen, alone: true),
      );
    }
    if (large == null) return _grid(people);
    final others = people.where((p) => p != large).toList();
    return LayoutBuilder(
      builder: (context, box) {
        // Beside it when there is more room there.
        final wide = box.maxWidth > box.maxHeight;
        final strip = ListView.separated(
          scrollDirection: wide ? Axis.vertical : Axis.horizontal,
          itemCount: others.length,
          separatorBuilder: (_, __) => const SizedBox.square(dimension: _gap),
          itemBuilder: (_, index) =>
              SizedBox(width: 132, height: 100, child: _tile(others[index])),
        );
        return Flex(
          direction: wide ? Axis.horizontal : Axis.vertical,
          children: [
            Expanded(child: _tile(large, zoom: true)),
            const SizedBox.square(dimension: _gap),
            SizedBox(
                width: wide ? 132 : null,
                height: wide ? null : 100,
                child: strip),
          ],
        );
      },
    );
  }

  Widget _tile(CallParticipant person, {bool zoom = false}) => GestureDetector(
        key: ValueKey(person.actor),
        onTap: () {
          if (widget.onTap?.call() ?? false) return;
          setState(
              () => _pinned = _pinned == person.actor ? null : person.actor);
        },
        child: CallTile(person: person, zoom: zoom),
      );

  /// Rows of equal height; the people of the last one share its width.
  Widget _grid(List<CallParticipant> people) => LayoutBuilder(
        builder: (context, box) {
          final count = people.length;
          var columns = 1;
          var best = 0.0;
          for (var c = 1; c <= count; c++) {
            final width = box.maxWidth / c;
            final height = box.maxHeight / (count / c).ceil();
            // The largest face that fits: a picture is about 4:3 either way.
            final face = math.min(
                math.min(width, height), math.max(width, height) * 0.75);
            if (face > best) {
              best = face;
              columns = c;
            }
          }
          // Many people on a small screen scroll rather than vanish.
          if (best < 110) columns = math.max(2, box.maxWidth ~/ 150);
          final rows = (count / columns).ceil();
          final height =
              math.max(110.0, (box.maxHeight - _gap * (rows - 1)) / rows);
          return ListView.separated(
            padding: EdgeInsets.zero,
            itemCount: rows,
            separatorBuilder: (_, __) => const SizedBox(height: _gap),
            itemBuilder: (_, row) => SizedBox(
              height: height,
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final (i, person)
                      in people.skip(row * columns).take(columns).indexed) ...[
                    if (i > 0) const SizedBox(width: _gap),
                    Expanded(child: _tile(person)),
                  ],
                ],
              ),
            ),
          );
        },
      );
}
