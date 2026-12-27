/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter_webrtc/flutter_webrtc.dart';

/// How one connection does at the moment.
class CallReading {
  const CallReading({this.loud = const {}, this.weak = false});

  /// Names of the tracks with a voice in them.
  final Set<String> loud;

  /// Enough loss or delay to be heard.
  final bool weak;
}

/// Reads who speaks and which connection is weak from the WebRTC statistics.
class CallQuality {
  static const _speechLevel = 0.02;
  static const _weakLoss = 0.08;
  static const _weakRoundTrip = 0.6;

  final Map<RTCPeerConnection, ({int received, int lost})> _last = {};
  bool _reading = false;

  /// The readings of all [connections], or null while an earlier one runs.
  Future<Map<RTCPeerConnection, CallReading>?> read(
      Iterable<RTCPeerConnection> connections) async {
    if (_reading) return null;
    _reading = true;
    try {
      final all = connections.toList();
      _last.removeWhere((pc, _) => !all.contains(pc));
      return {for (final pc in all) pc: await _readOne(pc)};
    } finally {
      _reading = false;
    }
  }

  Future<CallReading> _readOne(RTCPeerConnection pc) async {
    List<StatsReport> reports;
    try {
      reports = await pc.getStats();
    } catch (_) {
      // The connection closed in the meantime.
      return const CallReading();
    }
    var received = 0, lost = 0;
    var roundTrip = 0.0;
    final loud = <String>{};
    for (final report in reports) {
      final values = report.values;
      if (report.type == 'inbound-rtp') {
        received += _number(values['packetsReceived']).toInt();
        lost += _number(values['packetsLost']).toInt();
        if (_number(values['audioLevel']) > _speechLevel) {
          loud.add('${values['trackIdentifier']}');
        }
      } else if (report.type == 'candidate-pair' &&
          '${values['nominated']}' == 'true' &&
          values['state'] == 'succeeded') {
        roundTrip = _number(values['currentRoundTripTime']).toDouble();
      }
    }
    final before = _last[pc];
    _last[pc] = (received: received, lost: lost);
    var loss = 0.0;
    if (before != null) {
      final newLost = lost - before.lost;
      final total = received - before.received + newLost;
      if (total > 20 && newLost > 0) loss = newLost / total;
    }
    return CallReading(
      loud: loud,
      weak: loss > _weakLoss || roundTrip > _weakRoundTrip,
    );
  }

  /// Some platforms report the numbers as text.
  static num _number(Object? value) =>
      value is num ? value : num.tryParse('$value') ?? 0;
}
