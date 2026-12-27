/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:fedi3/core/core_http.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;

import 'fake_http.dart';

/// The core and the native WebRTC module as a call sees them.
class FakeCall {
  FakeCall() {
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    void mock(String name, Future<Object?> Function(MethodCall) handler) {
      final channel = MethodChannel(name);
      messenger.setMockMethodCallHandler(channel, handler);
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
    }

    mock('FlutterWebRTC.Event', (_) async => null);
    for (var i = 1; i < 9; i++) {
      mock('FlutterWebRTC/Texture$i', (_) async => null);
      mock('FlutterWebRTC/peerConnectionEventpc-$i', (_) async => null);
    }
    mock('FlutterWebRTC.Method', _native);
    client.handler = (request) {
      final response = _core(request);
      if (request.method != 'POST' || confirmsAfter == Duration.zero) {
        return response;
      }
      return Future.delayed(confirmsAfter, () => response);
    };
    CoreHttp.useTestClient(client);
    addTearDown(CoreHttp.reset);
  }

  static const bob = 'https://remote.test/users/bob';

  final client = FakeHttpClient();
  final List<String> native = [];

  /// Signals sent by the app: action, receiver and data.
  final List<({String action, String? to, Map<String, dynamic> data})> sent =
      [];
  final List<Map<String, Object?>> _signals = [];
  String callId = '';
  bool microphone = true;

  /// How long the core takes to confirm that a signal was delivered.
  Duration confirmsAfter = Duration.zero;
  int _textures = 0;
  int _peers = 0;

  Iterable<String> get actions => sent.map((signal) => signal.action);

  /// A signal of somebody else, of this call unless [call] names another one.
  void receive(String action,
          {String from = bob,
          Map<String, Object?> data = const {},
          String? call,
          String thread = 'thread',
          String kind = 'dm'}) =>
      _signals.add({
        'id': _signals.length + 1,
        'thread_id': thread,
        'thread_title': from.split('/').last,
        'thread_kind': kind,
        'from_actor': from,
        'call_id': call,
        'action': action,
        'data': data,
        'created_at_ms': DateTime.now().millisecondsSinceEpoch,
      });

  FakeHttpResponse _core(http.BaseRequest request) {
    final path = request.url.path;
    if (path == '/_fedi3/chat/call/signal') {
      final body = jsonDecode(client.lastBody) as Map<String, dynamic>;
      callId = body['call_id'] as String;
      sent.add((
        action: body['action'] as String,
        to: body['to'] as String?,
        data: (body['data'] as Map?)?.cast<String, dynamic>() ?? {},
      ));
      return FakeHttpResponse(body: '{"ok":true,"sent":1,"queued":0}');
    }
    if (path.contains('/call') && request.method == 'GET') {
      final after =
          int.tryParse(request.url.queryParameters['after_id'] ?? '') ?? 0;
      return FakeHttpResponse(
          body: jsonEncode({
        'items': [
          for (final signal in _signals)
            if ((signal['id'] as int) > after)
              {...signal, 'call_id': signal['call_id'] ?? callId}
        ]
      }));
    }
    return FakeHttpResponse(body: '{"items":[]}');
  }

  Future<Object?> _native(MethodCall call) async {
    native.add(call.method);
    final args = call.arguments is Map ? call.arguments as Map : const {};
    Map<String, Object> track(String id, String kind) =>
        {'id': id, 'label': id, 'kind': kind, 'enabled': true};
    switch (call.method) {
      case 'createVideoRenderer':
        return {'textureId': ++_textures};
      case 'getUserMedia':
        if (!microphone) {
          throw PlatformException(code: 'getUserMedia', message: 'denied');
        }
        final wants = args['constraints'] as Map;
        return {
          'streamId': 'local',
          'audioTracks': [
            if (wants['audio'] != false) track('mic', 'audio'),
          ],
          'videoTracks': [
            if (wants['video'] != false && wants['video'] != null)
              track('camera', 'video'),
          ],
        };
      case 'createPeerConnection':
        return {'peerConnectionId': 'pc-${++_peers}'};
      case 'createOffer':
        return {'sdp': 'offer-$_peers', 'type': 'offer'};
      case 'createAnswer':
        return {'sdp': 'answer-$_peers', 'type': 'answer'};
      case 'addTrack':
        return _sender(track(args['trackId'] as String,
            args['trackId'] == 'mic' ? 'audio' : 'video'));
      case 'addTransceiver':
        return _section(args['mediaType'] as String);
      case 'getTransceivers':
        // The offer of the others has a section for a camera or a screen.
        return {
          'transceivers': [
            if (native.contains('setRemoteDescription')) _section('video'),
          ]
        };
      default:
        return null;
    }
  }

  static const _parameters = {
    'transactionId': '1',
    'encodings': <Object>[],
    'headerExtensions': <Object>[],
    'codecs': <Object>[],
    'rtcp': {'cname': '', 'reducedSize': false},
  };
  int _senders = 0;

  Map<String, Object> _sender(Map<String, Object> track) => {
        'senderId': 'sender-${++_senders}',
        'track': track,
        'rtpParameters': _parameters,
        'ownsTrack': true,
      };

  Map<String, Object> _section(String kind) => {
        'transceiverId': 'section-${++_senders}',
        'mid': '',
        'direction': 'sendrecv',
        'sender': _sender({}),
        'receiver': {
          'receiverId': 'receiver-$_senders',
          'track': {'id': 'in', 'label': 'in', 'kind': kind, 'enabled': true},
          'rtpParameters': _parameters,
        },
      };
}
