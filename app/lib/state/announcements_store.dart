/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:path_provider/path_provider.dart';

class AnnouncementsStore {
  static Future<File> _file() async {
    final dir = await getApplicationSupportDirectory();
    return File('${dir.path}${Platform.pathSeparator}announcements.json');
  }

  static Future<Map<String, dynamic>> _read() async {
    try {
      final f = await _file();
      if (!await f.exists()) return <String, dynamic>{};
      final json = jsonDecode(await f.readAsString());
      return json is Map ? json.cast<String, dynamic>() : <String, dynamic>{};
    } catch (_) {
      return <String, dynamic>{};
    }
  }

  static Future<void> _write(Map<String, dynamic> data) async {
    final f = await _file();
    await f.parent.create(recursive: true);
    await f.writeAsString(jsonEncode(data));
  }

  static Future<String?> lastSeenId() async {
    final data = await _read();
    final id = data['last_seen_id'];
    return id is String && id.isNotEmpty ? id : null;
  }

  static Future<void> markSeen(String? id) async {
    if (id == null || id.isEmpty) return;
    final data = await _read();
    data['last_seen_id'] = id;
    await _write(data);
  }

  /// Whether the banner for the announcement [id] is still to be shown on
  /// this device, and notes that it now was. The banner comes once; until the
  /// announcements are read, their unread mark stays.
  static Future<bool> claimAlert(String? id) async {
    if (id == null || id.isEmpty) return false;
    final data = await _read();
    if (data['alerted_id'] == id) return false;
    data['alerted_id'] = id;
    await _write(data);
    return true;
  }

  static String _cacheKey(String languageCode) {
    final lang = languageCode.trim().toLowerCase();
    return lang.startsWith('it') ? 'cached_md_it' : 'cached_md';
  }

  static Future<String?> cached({String languageCode = 'en'}) async {
    final data = await _read();
    final raw = data[_cacheKey(languageCode)];
    return raw is String && raw.isNotEmpty ? raw : null;
  }

  static Future<void> cache(String raw, {String languageCode = 'en'}) async {
    final data = await _read();
    data[_cacheKey(languageCode)] = raw;
    data['cached_at_ms'] = DateTime.now().millisecondsSinceEpoch;
    await _write(data);
  }
}
