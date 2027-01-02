/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';

import '../../../l10n/l10n_ext.dart';
import '../../../services/peertube/peertube_stream.dart';
import '../../theme/ui_tokens.dart';

/// One reading of the stream's health, shown by [MediaStatsPanel].
///
/// The same fields serve a recorded video (media_kit), a call and a live
/// (WebRTC), so every player in the app shows the same panel.
class MediaStatsSnapshot {
  const MediaStatsSnapshot({
    this.codec,
    this.width,
    this.height,
    this.fps,
    this.bitrateBps,
    this.jitterMs,
    this.lossPercent,
    this.rttMs,
    this.bufferSeconds,
    this.route,
    this.peers,
    this.peerPercent,
  });

  final String? codec;
  final int? width;
  final int? height;
  final double? fps;
  final double? bitrateBps;
  final double? jitterMs;
  final double? lossPercent;
  final double? rttMs;
  final double? bufferSeconds;

  /// How media travels: `direct`, `stun` (NAT traversal) or `relay` (TURN).
  final String? route;

  /// Connected peers (viewers for a broadcaster).
  final int? peers;

  /// How much of a shared video came from who is watching it.
  final double? peerPercent;

  bool get isEmpty =>
      codec == null &&
      width == null &&
      fps == null &&
      bitrateBps == null &&
      rttMs == null &&
      bufferSeconds == null;
}

/// "2.4 Mbps", "640 kbps", "900 bps".
String formatBitrate(double bps) {
  if (bps >= 1e6) return '${(bps / 1e6).toStringAsFixed(1)} Mbps';
  if (bps >= 1e3) return '${(bps / 1e3).round()} kbps';
  return '${bps.round()} bps';
}

/// Reads the selected video track of a media_kit player, and who sends it when
/// it plays [shared].
MediaStatsSnapshot playerStats(Player player, {PeerTubeStream? shared}) {
  final state = player.state;
  VideoTrack? track;
  for (final t in state.tracks.video) {
    if (t.id == state.track.video.id && t.id != 'auto' && t.id != 'no') {
      track = t;
    }
  }
  track ??= state.tracks.video
      .where((t) => t.id != 'auto' && t.id != 'no')
      .cast<VideoTrack?>()
      .firstWhere((_) => true, orElse: () => null);
  final buffered = state.buffer - state.position;
  final bitrate = track?.bitrate;
  return MediaStatsSnapshot(
    codec: track?.codec,
    width: state.width ?? track?.w,
    height: state.height ?? track?.h,
    fps: track?.fps,
    bitrateBps: bitrate == null || bitrate <= 0 ? null : bitrate.toDouble(),
    bufferSeconds: buffered.isNegative ? 0 : buffered.inMilliseconds / 1000.0,
    peers: shared?.peers,
    peerPercent: shared == null || shared.peerBytes == 0
        ? null
        : shared.peerBytes * 100 / (shared.peerBytes + shared.httpBytes),
  );
}

/// Turns WebRTC `getStats()` reports into a [MediaStatsSnapshot].
///
/// Bitrate needs two readings, so the collector keeps the previous byte
/// counter and its time.
class WebRtcStatsCollector {
  WebRtcStatsCollector({required this.sending});

  /// True for the broadcaster / own camera (outbound RTP), false to measure
  /// what this device receives.
  final bool sending;
  int _lastBytes = 0;
  DateTime? _lastAt;

  Future<MediaStatsSnapshot> collect(
      Iterable<RTCPeerConnection> connections) async {
    var bytes = 0;
    String? codec;
    int? width, height;
    double? fps, jitter, rtt;
    var lost = 0, packets = 0;
    String? route;
    var peers = 0;
    for (final pc in connections) {
      List<StatsReport> reports;
      try {
        reports = await pc.getStats();
      } catch (_) {
        continue;
      }
      if (pc.connectionState ==
          RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
        peers++;
      }
      final codecs = <String, String>{};
      final candidates = <String, String>{};
      for (final r in reports) {
        if (r.type == 'codec') {
          final mime = r.values['mimeType']?.toString() ?? '';
          if (mime.startsWith('video/')) codecs[r.id] = mime.substring(6);
        } else if (r.type == 'local-candidate' ||
            r.type == 'remote-candidate') {
          candidates[r.id] = r.values['candidateType']?.toString() ?? '';
        }
      }
      for (final r in reports) {
        final v = r.values;
        final kind = v['kind'] ?? v['mediaType'];
        if (r.type == (sending ? 'outbound-rtp' : 'inbound-rtp')) {
          bytes += ((sending ? v['bytesSent'] : v['bytesReceived']) as num?)
                  ?.toInt() ??
              0;
          if (kind != 'video') continue;
          codec ??= codecs[v['codecId']];
          width = _max(width, (v['frameWidth'] as num?)?.toInt());
          height = _max(height, (v['frameHeight'] as num?)?.toInt());
          final f = (v['framesPerSecond'] as num?)?.toDouble();
          if (f != null && (fps == null || f > fps)) fps = f;
          if (!sending) {
            lost += (v['packetsLost'] as num?)?.toInt() ?? 0;
            packets += (v['packetsReceived'] as num?)?.toInt() ?? 0;
            final j = (v['jitter'] as num?)?.toDouble();
            if (j != null) jitter = j * 1000;
          }
        } else if (r.type == 'candidate-pair' &&
            (v['nominated'] == true || v['selected'] == true) &&
            v['state'] == 'succeeded') {
          final t = (v['currentRoundTripTime'] as num?)?.toDouble();
          if (t != null) rtt = t * 1000;
          final local = candidates[v['localCandidateId']] ?? '';
          final remote = candidates[v['remoteCandidateId']] ?? '';
          route = local == 'relay' || remote == 'relay'
              ? 'relay'
              : (local == 'srflx' || remote == 'srflx' || local == 'prflx')
                  ? 'stun'
                  : 'direct';
        }
      }
    }
    final now = DateTime.now();
    double? bitrate;
    if (_lastAt != null && bytes >= _lastBytes) {
      final secs = now.difference(_lastAt!).inMilliseconds / 1000.0;
      if (secs > 0) bitrate = (bytes - _lastBytes) * 8 / secs;
    }
    _lastBytes = bytes;
    _lastAt = now;
    final total = lost + packets;
    return MediaStatsSnapshot(
      codec: codec,
      width: width,
      height: height,
      fps: fps,
      bitrateBps: bitrate,
      jitterMs: jitter,
      lossPercent: total > 0 ? lost * 100 / total : null,
      rttMs: rtt,
      route: route,
      peers: peers,
    );
  }

  static int? _max(int? a, int? b) =>
      b == null ? a : (a == null || b > a ? b : a);
}

/// Translucent "stats for nerds" panel shared by every player.
///
/// [read] is polled every [interval] while the panel is on screen.
class MediaStatsPanel extends StatefulWidget {
  const MediaStatsPanel({
    super.key,
    required this.read,
    this.interval = const Duration(seconds: 1),
    this.peersLabel,
  });

  final Future<MediaStatsSnapshot> Function() read;
  final Duration interval;

  /// Label for [MediaStatsSnapshot.peers] (for example "Viewers").
  final String? peersLabel;

  @override
  State<MediaStatsPanel> createState() => _MediaStatsPanelState();
}

class _MediaStatsPanelState extends State<MediaStatsPanel> {
  MediaStatsSnapshot _stats = const MediaStatsSnapshot();
  Timer? _timer;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    _tick();
    _timer = Timer.periodic(widget.interval, (_) => _tick());
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _tick() async {
    if (_busy) return;
    _busy = true;
    try {
      final next = await widget.read();
      if (mounted) setState(() => _stats = next);
    } catch (_) {
      // A closing connection may fail its last reading.
    } finally {
      _busy = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final s = _stats;
    final rows = <(String, String)>[
      if (s.codec != null) (l.statsCodec, s.codec!.toUpperCase()),
      if (s.width != null && s.height != null)
        (l.statsResolution, '${s.width}×${s.height}'),
      if (s.fps != null) (l.statsFps, s.fps!.toStringAsFixed(0)),
      if (s.bitrateBps != null) (l.statsBitrate, formatBitrate(s.bitrateBps!)),
      if (s.bufferSeconds != null)
        (l.statsBuffer, '${s.bufferSeconds!.toStringAsFixed(1)} s'),
      if (s.rttMs != null) (l.statsLatency, '${s.rttMs!.round()} ms'),
      if (s.jitterMs != null) (l.statsJitter, '${s.jitterMs!.round()} ms'),
      if (s.lossPercent != null)
        (l.statsLoss, '${s.lossPercent!.toStringAsFixed(1)} %'),
      if (s.route != null) (l.statsRoute, _route(context, s.route!)),
      if (s.peers != null) (widget.peersLabel ?? l.statsPeers, '${s.peers}'),
      if (s.peerPercent != null)
        (l.statsFromPeers, '${s.peerPercent!.round()} %'),
    ];
    // The label column and the box grow with the text scale so enlarged
    // system fonts still fit, and a long value (a wide resolution, another
    // language) wraps inside the box instead of spilling past its edge.
    final scale = MediaQuery.textScalerOf(context).scale(1).clamp(1.0, 2.0);
    return ConstrainedBox(
      constraints: BoxConstraints(maxWidth: 230.0 * scale),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          color: Colors.black.withAlpha(170),
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
        ),
        child: DefaultTextStyle(
          style: const TextStyle(
            color: Colors.white,
            fontSize: UiTokens.textCaption,
            height: 1.45,
            fontFeatures: [FontFeature.tabularFigures()],
          ),
          child: rows.isEmpty
              ? Text(l.statsWaiting)
              // IntrinsicWidth keeps the box tight to the widest row while
              // the ConstrainedBox above caps it; the value then wraps.
              : IntrinsicWidth(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      for (final (label, value) in rows)
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            SizedBox(
                              width: 84.0 * scale,
                              child: Text(label,
                                  style:
                                      const TextStyle(color: Colors.white70)),
                            ),
                            Expanded(
                              child: Text(value,
                                  style: const TextStyle(
                                      fontWeight: FontWeight.w600)),
                            ),
                          ],
                        ),
                    ],
                  ),
                ),
        ),
      ),
    );
  }

  String _route(BuildContext context, String route) {
    final l = context.l10n;
    switch (route) {
      case 'relay':
        return l.statsRouteRelay;
      case 'stun':
        return l.statsRouteNat;
      default:
        return l.statsRouteDirect;
    }
  }
}
