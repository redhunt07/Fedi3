/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

const _localSuffixes = [
  'localhost',
  'local',
  'lan',
  'internal',
  'intranet',
  'home.arpa',
];

/// Whether [uri] is a web page of the internet, as far as its text says: not
/// this device, not the home network. Names are not resolved.
bool isPublicWebAddress(Uri uri) {
  if (uri.scheme != 'http' && uri.scheme != 'https') return false;
  var host = uri.host.toLowerCase();
  if (host.endsWith('.')) host = host.substring(0, host.length - 1);
  if (host.isEmpty) return false;

  final address = InternetAddress.tryParse(host);
  if (address != null) return _isPublicAddress(address);

  // A name on the internet has a dot. If the last part is a number, this is
  // another way to write an IP address.
  if (!host.contains('.') || host.contains(':')) return false;
  final last = host.substring(host.lastIndexOf('.') + 1);
  if (RegExp(r'^(\d+|0x[0-9a-f]*)$').hasMatch(last)) return false;
  return !_localSuffixes.any((s) => host == s || host.endsWith('.$s'));
}

bool _isPublicAddress(InternetAddress address) {
  final b = address.rawAddress;
  if (address.type == InternetAddressType.IPv4) {
    if (b[0] == 0 || b[0] == 10 || b[0] == 127 || b[0] >= 224) return false;
    if (b[0] == 100 && b[1] >= 64 && b[1] < 128) return false;
    if (b[0] == 169 && b[1] == 254) return false;
    if (b[0] == 172 && b[1] >= 16 && b[1] < 32) return false;
    if (b[0] == 192 && b[1] == 168) return false;
    if (b[0] == 192 && b[1] == 0 && b[2] == 0) return false;
    if (b[0] == 198 && (b[1] == 18 || b[1] == 19)) return false;
    return true;
  }
  // Only global unicast, without the ranges that carry an IPv4 address inside.
  if (b[0] & 0xe0 != 0x20) return false;
  if (b[0] == 0x20 && b[1] == 0x02) return false;
  if (b[0] == 0x20 && b[1] == 0x01 && b[2] == 0 && b[3] == 0) return false;
  return true;
}
