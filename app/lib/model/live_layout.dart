/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

/// Shape of the camera bubble in a screen live.
enum LivePipShape { circle, square }

/// What a live shows: the camera, or a screen with the camera as a small
/// bubble the broadcaster can drag anywhere and make round or square.
///
/// [x] and [y] place the bubble as fractions of the free space (0 is the
/// left/top edge, 1 the right/bottom edge), so the same layout fits every
/// viewer's screen. [size] is the bubble's width as a fraction of the video.
class LiveLayout {
  const LiveLayout({
    this.screen = false,
    this.x = 0.96,
    this.y = 0.04,
    this.size = 0.28,
    this.shape = LivePipShape.circle,
    this.visible = false,
  });

  /// Default layout of a new live.
  factory LiveLayout.start({required bool screen}) =>
      LiveLayout(screen: screen, visible: screen);

  factory LiveLayout.fromJson(Map<String, dynamic> json) {
    final pip = json['pip'];
    final p = pip is Map ? pip : const {};
    double pick(Object? v, double fallback, double lo, double hi) {
      final d = v is num ? v.toDouble() : fallback;
      return (d.isFinite ? d : fallback).clamp(lo, hi).toDouble();
    }

    final screen = json['mode'] == 'screen';
    return LiveLayout(
      screen: screen,
      x: pick(p['x'], 0.96, 0, 1),
      y: pick(p['y'], 0.04, 0, 1),
      size: pick(p['size'], 0.28, minSize, maxSize),
      shape: p['shape'] == 'square' ? LivePipShape.square : LivePipShape.circle,
      visible: p['visible'] is bool ? p['visible'] as bool : screen,
    );
  }

  static const double minSize = 0.12;
  static const double maxSize = 0.5;

  final bool screen;
  final double x;
  final double y;
  final double size;
  final LivePipShape shape;
  final bool visible;

  /// True when the camera bubble is drawn over the main video.
  bool get showsPip => screen && visible;

  LiveLayout copyWith({
    double? x,
    double? y,
    double? size,
    LivePipShape? shape,
    bool? visible,
  }) =>
      LiveLayout(
        screen: screen,
        x: (x ?? this.x).clamp(0.0, 1.0).toDouble(),
        y: (y ?? this.y).clamp(0.0, 1.0).toDouble(),
        size: (size ?? this.size).clamp(minSize, maxSize).toDouble(),
        shape: shape ?? this.shape,
        visible: visible ?? this.visible,
      );

  Map<String, dynamic> toJson() => {
        'mode': screen ? 'screen' : 'camera',
        'pip': {
          'x': x,
          'y': y,
          'size': size,
          'shape': shape.name,
          'visible': visible,
        },
      };

  @override
  bool operator ==(Object other) =>
      other is LiveLayout &&
      other.screen == screen &&
      other.x == x &&
      other.y == y &&
      other.size == size &&
      other.shape == shape &&
      other.visible == visible;

  @override
  int get hashCode => Object.hash(screen, x, y, size, shape, visible);
}

/// Marker the core uses to tell the camera bubble track from the main video
/// (`crate::sfu::PIP_MARKER`).
const livePipMarker = 'fedi3-pip';

/// Marks the second video section of an answer as the camera bubble.
///
/// flutter_webrtc ignores the label of a local stream and gives it a random
/// id, so the broadcaster rewrites the stream id of that section in the SDP
/// it sends to its own core (the local description is left untouched). The
/// core forwards that track in its picture-in-picture slot.
String markPipSection(String sdp) {
  final lines = sdp.split(RegExp(r'\r?\n'));
  var videoSections = 0;
  var inPip = false;
  String? pipStream;
  final msid = RegExp(r'^a=msid:(\S+)');
  for (final line in lines) {
    if (line.startsWith('m=')) {
      inPip = false;
      if (line.startsWith('m=video')) {
        videoSections++;
        inPip = videoSections == 2;
      }
      continue;
    }
    if (inPip && pipStream == null) {
      final match = msid.firstMatch(line);
      if (match != null) pipStream = match.group(1);
    }
  }
  final original = pipStream;
  if (original == null || original == '-' || original == livePipMarker) {
    return sdp;
  }
  videoSections = 0;
  inPip = false;
  final out = <String>[];
  for (final line in lines) {
    if (line.startsWith('m=')) {
      inPip = false;
      if (line.startsWith('m=video')) {
        videoSections++;
        inPip = videoSections == 2;
      }
    }
    out.add(inPip ? line.replaceAll(original, livePipMarker) : line);
  }
  return out.join('\r\n');
}
