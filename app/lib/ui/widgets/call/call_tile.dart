/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/call/call_session.dart';
import '../../theme/ui_tokens.dart';

/// One person of the call: the picture, or the initial when there is none.
class CallTile extends StatelessWidget {
  const CallTile({super.key, required this.person, this.zoom = false});

  final CallParticipant person;

  /// A shared screen can be enlarged to read it on a phone.
  final bool zoom;

  @override
  Widget build(BuildContext context) {
    final accent = Theme.of(context).colorScheme.primary;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 200),
      decoration: BoxDecoration(
        color: const Color(UiTokens.darkSurface),
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        border: Border.all(
          color: person.speaking ? accent : const Color(UiTokens.darkBorder),
          width: person.speaking ? 2 : 1,
        ),
      ),
      clipBehavior: Clip.antiAlias,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (person.showsVideo) _picture() else _initial(accent),
          Positioned(left: 8, right: 8, bottom: 6, child: _caption(context)),
        ],
      ),
    );
  }

  Widget _picture() {
    // The whole picture, never cropped: a phone held upright is taller than
    // its tile, and the edges of a shared screen matter.
    final view = RTCVideoView(
      person.renderer!,
      objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
    );
    return zoom ? InteractiveViewer(maxScale: 5, child: view) : view;
  }

  Widget _initial(Color accent) => Center(
        child: CircleAvatar(
          radius: 32,
          backgroundColor: accent.withAlpha(35),
          child: Text(
            person.name.characters.firstOrNull?.toUpperCase() ?? '?',
            style: TextStyle(
                color: accent, fontSize: 24, fontWeight: FontWeight.w700),
          ),
        ),
      );

  Widget _caption(BuildContext context) => Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (person.muted)
            const Padding(
              padding: EdgeInsets.only(right: 4),
              child: Icon(Icons.mic_off_rounded,
                  size: 14, color: Color(0xFFFF5A6E)),
            ),
          if (person.weak)
            Padding(
              padding: const EdgeInsets.only(right: 4),
              child: Tooltip(
                message: context.l10n.callWeakConnection,
                child: const Icon(Icons.signal_cellular_alt_1_bar_rounded,
                    size: 14, color: Colors.amberAccent),
              ),
            ),
          Flexible(
            child: Text(
              person.connected
                  ? person.name
                  : '${person.name} · ${context.l10n.callConnecting}',
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: const TextStyle(
                fontSize: 12,
                color: Colors.white,
                shadows: [Shadow(blurRadius: 4)],
              ),
            ),
          ),
        ],
      );
}

/// Everybody in the call. A shared screen, or the person that the user taps,
/// takes most of the space.
class CallStage extends StatefulWidget {
  const CallStage({super.key, required this.people});

  final List<CallParticipant> people;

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
      return CallTile(person: people.first, zoom: people.first.screen);
    }
    if (large == null) return _grid(people);
    final others = people.where((p) => p != large).toList();
    return Column(
      children: [
        Expanded(child: _tile(large, zoom: true)),
        const SizedBox(height: _gap),
        SizedBox(
          height: 96,
          child: ListView.separated(
            scrollDirection: Axis.horizontal,
            itemCount: others.length,
            separatorBuilder: (_, __) => const SizedBox(width: _gap),
            itemBuilder: (_, index) =>
                SizedBox(width: 140, child: _tile(others[index])),
          ),
        ),
      ],
    );
  }

  Widget _tile(CallParticipant person, {bool zoom = false}) => GestureDetector(
        key: ValueKey(person.actor),
        onTap: () => setState(
            () => _pinned = _pinned == person.actor ? null : person.actor),
        child: CallTile(person: person, zoom: zoom),
      );

  Widget _grid(List<CallParticipant> people) => LayoutBuilder(
        builder: (context, box) {
          // The number of columns that gives the largest tiles.
          final wide = box.maxWidth > box.maxHeight;
          var columns = 1;
          while (columns * columns < people.length) {
            columns++;
          }
          if (!wide && people.length <= 3) columns = 1;
          final rows = (people.length / columns).ceil();
          final width = (box.maxWidth - _gap * (columns - 1)) / columns;
          final height = (box.maxHeight - _gap * (rows - 1)) / rows;
          // Many people on a small screen scroll rather than vanish.
          final tall = height < 110 ? 110.0 : height;
          return GridView.count(
            crossAxisCount: columns,
            mainAxisSpacing: _gap,
            crossAxisSpacing: _gap,
            childAspectRatio: width / tall,
            children: [for (final person in people) _tile(person)],
          );
        },
      );
}
