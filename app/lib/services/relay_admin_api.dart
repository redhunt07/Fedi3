/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:http/http.dart' as http;

import '../core/core_http.dart';

class RelayAdminApi {
  RelayAdminApi({required this.relayWs, required this.adminToken});

  final String relayWs;
  final String adminToken;

  Uri _baseUri() {
    final ws = relayWs.trim();
    if (ws.startsWith('wss://')) {
      return Uri.parse('https://${ws.substring('wss://'.length)}');
    }
    if (ws.startsWith('ws://')) {
      return Uri.parse('http://${ws.substring('ws://'.length)}');
    }
    return Uri.parse(ws);
  }

  Map<String, String> get _headers => {
        'Authorization': 'Bearer ${adminToken.trim()}',
      };

  Future<List<Map<String, dynamic>>> listUsers(
      {int limit = 200, int offset = 0}) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users', queryParameters: {
      'limit': limit.toString(),
      'offset': offset.toString(),
    });
    final resp = await CoreHttp.client
        .get(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin list users failed: ${resp.statusCode} ${resp.body}');
    }
    final data = jsonDecode(resp.body);
    if (data is List) {
      return data.map((e) => Map<String, dynamic>.from(e as Map)).toList();
    }
    return const [];
  }

  Future<Map<String, dynamic>> getUser(String username) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users/$username');
    final resp = await CoreHttp.client
        .get(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin get user failed: ${resp.statusCode} ${resp.body}');
    }
    return Map<String, dynamic>.from(jsonDecode(resp.body) as Map);
  }

  Future<void> disableUser(String username) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users/$username/disable');
    final resp = await CoreHttp.client
        .post(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin disable user failed: ${resp.statusCode} ${resp.body}');
    }
  }

  Future<void> enableUser(String username) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users/$username/enable');
    final resp = await CoreHttp.client
        .post(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin enable user failed: ${resp.statusCode} ${resp.body}');
    }
  }

  Future<String> rotateToken(String username) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users/$username/rotate_token');
    final resp = await CoreHttp.client
        .post(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin rotate token failed: ${resp.statusCode} ${resp.body}');
    }
    final data = jsonDecode(resp.body) as Map;
    return data['token']?.toString() ?? '';
  }

  Future<void> deleteUser(String username) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/users/$username');
    final resp = await CoreHttp.client
        .delete(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin delete user failed: ${resp.statusCode} ${resp.body}');
    }
  }

  Future<String> registerUser(String username, String token) async {
    final base = _baseUri();
    final uri = base.replace(path: '/register');
    final resp = await CoreHttp.client
        .post(
          uri,
          headers: {
            ..._headers,
            'Content-Type': 'application/json',
          },
          body: jsonEncode({'username': username, 'token': token}),
        )
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError(
          'admin register failed: ${resp.statusCode} ${resp.body}');
    }
    return resp.body.toString();
  }

  Future<List<Map<String, dynamic>>> listAudit(
      {int limit = 200, int offset = 0}) async {
    final base = _baseUri();
    final uri = base.replace(path: '/admin/audit', queryParameters: {
      'limit': limit.toString(),
      'offset': offset.toString(),
    });
    final resp = await CoreHttp.client
        .get(uri, headers: _headers)
        .timeout(CoreHttp.totalTimeout);
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError('admin audit failed: ${resp.statusCode} ${resp.body}');
    }
    final data = jsonDecode(resp.body);
    if (data is List) {
      return data.map((e) => Map<String, dynamic>.from(e as Map)).toList();
    }
    return const [];
  }

  Future<http.Response> _send(
    String method,
    String path, {
    Map<String, String>? query,
    Object? body,
  }) async {
    final request = http.Request(
        method, _baseUri().replace(path: path, queryParameters: query))
      ..headers.addAll(_headers);
    if (body != null) {
      request.headers['Content-Type'] = 'application/json';
      request.body = jsonEncode(body);
    }
    final resp = await http.Response.fromStream(
        await CoreHttp.client.send(request).timeout(CoreHttp.totalTimeout));
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError('$path: ${resp.statusCode} ${resp.body}');
    }
    return resp;
  }

  static List<Map<String, dynamic>> _items(http.Response resp, String key) {
    final data = jsonDecode(resp.body);
    final items = data is Map ? data[key] : null;
    return items is List
        ? [
            for (final item in items.whereType<Map>())
              item.cast<String, dynamic>()
          ]
        : const [];
  }

  /// Reports sent by the users of the relay, open or already handled.
  Future<List<Map<String, dynamic>>> listReports(
          {bool resolved = false}) async =>
      _items(
          await _send('GET', '/admin/reports',
              query: {if (resolved) 'resolved': 'true'}),
          'reports');

  Future<void> resolveReport(String id) =>
      _send('POST', '/admin/reports/${Uri.encodeComponent(id)}/resolve');

  Future<List<Map<String, dynamic>>> listBlocks() async =>
      _items(await _send('GET', '/admin/blocks'), 'blocks');

  /// [kind] is `actor` or `domain`.
  Future<void> addBlock(
          {required String kind, required String value, String? reason}) =>
      _send('POST', '/admin/blocks', body: {
        'kind': kind,
        'value': value,
        if (reason != null && reason.isNotEmpty) 'reason': reason,
      });

  Future<void> removeBlock({required String kind, required String value}) =>
      _send('DELETE', '/admin/blocks', query: {'kind': kind, 'value': value});
}
