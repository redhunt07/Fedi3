import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;

import '../core/core_http.dart';
import '../model/core_config.dart';

/// Why a relay would not create an account.
enum RegistrationRefusal { closed, usernameTaken }

/// What a relay answered when asked to take an account.
enum AccountClaim { accepted, refused, unreachable }

/// Authenticated provisioning on the selected relay, never on directory URLs.
class RelayCapabilities {
  RelayCapabilities._();

  /// Asks the relay whether [username] can be created there. The tunnel only
  /// reports a refusal after the account exists on the device. Null when it
  /// can be created or the relay gives no clear answer.
  static Future<RegistrationRefusal?> registrationRefusal(
      String relayBase, String username) async {
    final base = Uri.tryParse(relayBase);
    if (base == null || base.scheme != 'https' || base.host.isEmpty) {
      return null;
    }
    Future<http.Response?> get(Uri uri) async {
      try {
        return await _sendBounded(http.Request('GET', uri));
      } catch (_) {
        return null;
      }
    }

    final answers = await Future.wait([
      get(base.replace(path: '/nodeinfo/2.0')),
      get(base.replace(
        path: '/.well-known/webfinger',
        queryParameters: {'resource': 'acct:$username@${base.host}'},
      )),
    ]);
    // Only a 200 with a matching document proves that the name is in use.
    Object? json(http.Response? response) {
      if (response?.statusCode != 200) return null;
      try {
        return jsonDecode(response!.body);
      } on FormatException {
        return null;
      }
    }

    final info = json(answers[0]);
    if (info is Map && info['openRegistrations'] == false) {
      return RegistrationRefusal.closed;
    }
    final account = json(answers[1]);
    return account is Map && account['subject'] is String
        ? RegistrationRefusal.usernameTaken
        : null;
  }

  /// Asks the relay at [relayBase] to take [username] with [token], before
  /// anything is changed on the device. The core starts even on a relay that
  /// refuses the account, so a move decided only by "the core started" would
  /// leave the account on a relay it cannot use.
  ///
  /// A relay that already knows the name accepts only its own token; an open
  /// relay registers a name it does not know; a closed one refuses it.
  static Future<AccountClaim> claimAccount(
      String relayBase, String username, String token) async {
    final base = Uri.tryParse(relayBase);
    if (base == null || base.host.isEmpty) return AccountClaim.unreachable;
    try {
      final me = await _sendBounded(http.Request(
          'GET',
          base.replace(
              path: '/_fedi3/relay/me',
              queryParameters: {'username': username}))
        ..followRedirects = false
        ..headers['Authorization'] = 'Bearer $token');
      if (me.statusCode == 200) {
        final answer = jsonDecode(me.body);
        if (answer is Map && answer['known'] == true) {
          return answer['token_ok'] == true && answer['enabled'] != false
              ? AccountClaim.accepted
              : AccountClaim.refused;
        }
      }
      final created = await _sendBounded(
          http.Request('POST', base.replace(path: '/register'))
            ..followRedirects = false
            ..headers['Content-Type'] = 'application/json'
            ..body = jsonEncode({'username': username, 'token': token}));
      return switch (created.statusCode) {
        200 || 201 => AccountClaim.accepted,
        400 || 401 || 403 => AccountClaim.refused,
        _ => AccountClaim.unreachable,
      };
    } catch (_) {
      return AccountClaim.unreachable;
    }
  }

  static Uri _endpoint(CoreConfig config, String capability) {
    final relay = Uri.parse(config.relayWs);
    if (relay.scheme != 'wss' ||
        relay.host.isEmpty ||
        relay.userInfo.isNotEmpty) {
      throw StateError('Relay provisioning requires WSS/HTTPS');
    }
    return relay.replace(
      scheme: 'https',
      path: '/_fedi3/relay/$capability/${Uri.encodeComponent(config.username)}',
      query: '',
      fragment: '',
    );
  }

  static const _timeout = Duration(seconds: 4);

  static Future<http.Response> _request(
    CoreConfig config,
    String capability,
    String method, {
    Object? body,
    String? installationId,
    Duration timeout = _timeout,
  }) async {
    final request = http.Request(method, _endpoint(config, capability))
      ..followRedirects = false
      ..headers['Authorization'] = 'Bearer ${config.relayToken}';
    if (installationId != null) {
      request.headers['X-Fedi3-Push-Installation'] = installationId;
    }
    if (body != null) {
      request.headers['Content-Type'] = 'application/json';
      request.body = jsonEncode(body);
    }
    return _sendBounded(request, timeout: timeout);
  }

  static Future<http.Response> _sendBounded(http.Request request,
      {int limit = 65536, Duration timeout = _timeout}) async {
    // Streaming limit also applies when Content-Length is absent or dishonest.
    return (() async {
      final response = await CoreHttp.client.send(request);
      final bytes = <int>[];
      await for (final chunk in response.stream) {
        if (bytes.length + chunk.length > limit) {
          throw StateError('Relay provisioning response too large');
        }
        bytes.addAll(chunk);
      }
      return http.Response.bytes(bytes, response.statusCode);
    })()
        .timeout(timeout);
  }

  /// Platform connectors call this after obtaining an endpoint/device token.
  /// Delivery remains disabled until the relay operator configures a gateway.
  static Future<void> registerPush(
      CoreConfig config, String provider, String token,
      {Map<String, String>? webpushKeys, String? installationId}) async {
    if (!['unifiedpush', 'apns'].contains(provider)) {
      throw ArgumentError.value(provider, 'provider');
    }
    // The relay looks up the host of the address first, which alone takes seconds
    // where a name server does not answer.
    final response = await _request(config, 'push', 'PUT',
        timeout: const Duration(seconds: 20),
        body: {
          if (installationId != null) 'installation_id': installationId,
          'provider': provider,
          'token': token,
          if (webpushKeys != null) 'webpush_keys': webpushKeys,
        });
    if (response.statusCode != 200) {
      throw StateError('Push registration failed (${response.statusCode})');
    }
  }

  static Future<Map<String, dynamic>> pushConfig(CoreConfig config) async {
    final request = http.Request('GET',
        _endpoint(config, 'push').replace(path: '/_fedi3/relay/push-config'))
      ..followRedirects = false;
    final body = await _sendBounded(request, limit: 8192);
    if (body.statusCode != 200) {
      throw StateError('Push configuration unavailable');
    }
    return jsonDecode(body.body) as Map<String, dynamic>;
  }

  static Future<int> pendingPushItems(CoreConfig config) async {
    final response = await _request(config, 'push', 'GET');
    if (response.statusCode != 200) throw StateError('Push queue unavailable');
    return (jsonDecode(response.body) as Map<String, dynamic>)['pending_items']
        as int;
  }

  static Future<void> unregisterPush(CoreConfig config,
      {String? installationId}) async {
    final response = await _request(config, 'push', 'DELETE',
        installationId: installationId);
    if (response.statusCode != 204) {
      throw StateError('Push removal failed (${response.statusCode})');
    }
  }

  /// Last successful pool, keyed by relay and account. The relay may issue
  /// time-limited credentials, so a cached pool is reused for a short window
  /// only and refreshed on every new call after that.
  static List<Map<String, dynamic>>? _cachedTurnPool;
  static String? _cachedTurnPoolKey;
  static DateTime? _cachedTurnPoolAt;
  static const Duration _turnPoolCacheTtl = Duration(minutes: 5);

  static Future<List<Map<String, dynamic>>> turnPool(CoreConfig config) async {
    final key = '${config.relayWs}|${config.username}|${config.relayToken}';
    final cachedAt = _cachedTurnPoolAt;
    if (_cachedTurnPool != null &&
        _cachedTurnPoolKey == key &&
        cachedAt != null &&
        DateTime.now().difference(cachedAt) < _turnPoolCacheTtl &&
        _credentialsRemainValid(_cachedTurnPool!, DateTime.now())) {
      return _cachedTurnPool!;
    }
    for (var attempt = 0; attempt < 3; attempt++) {
      try {
        final response = await _request(config, 'turn', 'GET');
        if (response.statusCode == 200) {
          final pool = parseTurnPool(jsonDecode(response.body));
          if (pool.isNotEmpty) {
            _cachedTurnPool = pool;
            _cachedTurnPoolKey = key;
            _cachedTurnPoolAt = DateTime.now();
            return pool;
          }
          debugPrint('Fedi3 TURN pool empty (attempt ${attempt + 1})');
        } else {
          debugPrint(
              'Fedi3 TURN pool HTTP ${response.statusCode} (attempt ${attempt + 1})');
          // A redirect or a client error will not improve by retrying.
          if (response.statusCode != 429 && response.statusCode < 500) {
            return const [];
          }
        }
      } catch (e) {
        debugPrint('Fedi3 TURN pool error (attempt ${attempt + 1}): $e');
      }
      if (attempt < 2) {
        await Future<void>.delayed(const Duration(milliseconds: 400));
      }
    }
    // ICE still tries explicit operator configuration and the STUN defaults.
    return const [];
  }

  // TURN REST usernames are `<expiry>:<account>`. A relay can issue credentials
  // with a shorter lifetime than our five-minute cache; refresh before expiry.
  // Usernames without that prefix belong to the legacy static-credential pool.
  static bool _credentialsRemainValid(
      List<Map<String, dynamic>> pool, DateTime now) {
    final deadline =
        now.add(const Duration(seconds: 15)).millisecondsSinceEpoch ~/ 1000;
    return pool.every((entry) {
      final username = entry['username'] as String? ?? '';
      final separator = username.indexOf(':');
      if (separator <= 0) return true;
      final expiry = int.tryParse(username.substring(0, separator));
      return expiry == null || expiry > deadline;
    });
  }

  /// Drops the cached pool (tests and account switches).
  @visibleForTesting
  static void resetTurnPoolCache() {
    _cachedTurnPool = null;
    _cachedTurnPoolKey = null;
    _cachedTurnPoolAt = null;
  }

  static List<Map<String, dynamic>> parseTurnPool(Object? raw) {
    if (raw is! List || raw.length > 8) return [];
    final result = <Map<String, dynamic>>[];
    for (final item in raw) {
      if (item is! Map || item['urls'] is! List) return [];
      final urls = item['urls'] as List;
      final username = item['username'];
      final credential = item['credential'];
      if (urls.isEmpty ||
          urls.length > 4 ||
          username is! String ||
          username.isEmpty ||
          username.length > 256 ||
          credential is! String ||
          credential.isEmpty ||
          credential.length > 1024) {
        return [];
      }
      for (final url in urls) {
        if (url is! String ||
            url.length > 512 ||
            !(url.startsWith('turn:') || url.startsWith('turns:')) ||
            url.contains('@') ||
            RegExp(r'\s').hasMatch(url)) {
          return [];
        }
        // One URL per entry: Linux's native bridge does not retain URL lists.
        result
            .add({'urls': url, 'username': username, 'credential': credential});
      }
    }
    return result;
  }
}
