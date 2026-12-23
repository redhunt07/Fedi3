/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:fedi3/core/core_http.dart';
import 'package:fedi3/services/voice/note_file.dart';
import 'package:fedi3/services/voice/video_capture.dart';
import 'package:fedi3/services/voice/voice_player.dart';
import 'package:fedi3/ui/screens/chat_thread_screen.dart';
import 'package:fedi3/ui/widgets/voice/video_note_tile.dart';
import 'package:fedi3/ui/widgets/voice/video_recorder.dart';
import 'package:fedi3/ui/widgets/voice/voice_recorder.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:record/record.dart';

import '../support/fake_core.dart';
import '../support/fake_http.dart';
import '../support/fake_voice.dart';
import '../support/pump_app.dart';
import '../support/test_config.dart';

Map<String, dynamic> _message(int at, Map<String, dynamic> attachment) => {
      'message_id': 'm$at',
      'thread_id': 't1',
      'sender_actor': 'https://fedi3.test/users/bob',
      'sender_device': 'dev',
      'created_at_ms': at,
      'deleted': false,
      'body_json': jsonEncode({
        'op': 'message',
        'text': '',
        'attachments': [attachment],
      }),
    };

FakeHttpClient _client(List<Map<String, dynamic>> messages) {
  final client = FakeHttpClient(defaultResponse: FakeHttpResponse())
    ..json('GET', '/_fedi3/chat/threads/t1', {'items': messages, 'next': null})
    ..json('POST', '/_fedi3/chat/status', {'statuses': <String, dynamic>{}})
    ..json('POST', '/_fedi3/chat/reactions', {'items': <dynamic>[]})
    ..json('POST', '/_fedi3/chat/media', {
      'id': 'x',
      'url': 'https://fedi3.test/media/x',
      'mediaType': 'audio/mp4',
    })
    ..route(
      'GET',
      '/_fedi3/stream',
      FakeHttpResponse(
          headers: const {'content-type': 'text/event-stream'}, body: ''),
    );
  CoreHttp.useTestClient(client);
  addTearDown(CoreHttp.reset);
  return client;
}

Future<void> _openChat(WidgetTester tester) async {
  final app =
      buildTestAppState(config: buildTestConfig(), core: FakeCoreRuntime());
  await app.startCore();
  await pumpScreen(
      tester, ChatThreadScreen(appState: app, threadId: 't1', title: 'Thread'));
  await tester.pumpAndSettle();
}

FakeRecorder _useMicrophone(FakeRecorder recorder) {
  VoiceRecorder.microphone = () => recorder;
  addTearDown(() => VoiceRecorder.microphone = AudioRecorder.new);
  return recorder;
}

/// Opens [show] and gives back where its result will be.
Future<List<RecordedNote?>> _open(WidgetTester tester,
    Future<RecordedNote?> Function(BuildContext context) show) async {
  final results = <RecordedNote?>[];
  await pumpScreen(
    tester,
    Builder(
      builder: (context) => GestureDetector(
        onTap: () async => results.add(await show(context)),
        child: const Text('open'),
      ),
    ),
  );
  await tester.tap(find.text('open'));
  await settleWithIo(tester);
  return results;
}

void main() {
  testWidgets('a received voice message plays, pauses and can be retried',
      (tester) async {
    await setUpPumpEnv(tester);
    final engine = useFakeVoicePlayer()..failures = 1;
    // No media type: older clients and other servers leave it out.
    _client([
      _message(1, {
        'id': 'a',
        'url': 'https://fedi3.test/media/voice',
        'mediaType': '',
        'name': 'voice.m4a',
      })
    ]);
    await _openChat(tester);

    expect(find.byIcon(Icons.insert_drive_file), findsNothing);
    // Nothing is downloaded before it is asked for.
    expect(engine.calls, isEmpty);
    await tester.tap(find.byIcon(Icons.play_arrow_rounded));
    await tester.pump();
    await tester.tap(find.byIcon(Icons.refresh_rounded));
    await tester.pump();
    expect(find.byIcon(Icons.pause_rounded), findsOneWidget);
    expect(find.text('1×'), findsOneWidget);
    await tester.tap(find.byIcon(Icons.pause_rounded));
    await tester.pump();
    expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
    expect(engine.calls.last, 'dispose');
  });

  testWidgets('voice messages in a row play one after the other',
      (tester) async {
    await setUpPumpEnv(tester);
    final engine = useFakeVoicePlayer();
    Map<String, dynamic> voice(String id) => {
          'id': id,
          'url': 'https://fedi3.test/media/$id',
          'mediaType': 'audio/mp4',
          'note': true,
          'durationMs': 65000,
          'waveform': '0123456789abcdef',
        };
    _client([_message(2, voice('second')), _message(1, voice('first'))]);
    await _openChat(tester);

    expect(find.text('01:05'), findsNWidgets(2));
    await VoicePlayer.instance.toggle('https://fedi3.test/media/first');
    engine.complete();
    await tester.pump();
    expect(VoicePlayer.instance.url, 'https://fedi3.test/media/second');
    engine.complete();
    await tester.pump();
    expect(VoicePlayer.instance.url, isNull);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 30));
  });

  testWidgets('a recorded message is sent alone and the draft stays',
      (tester) async {
    await setUpPumpEnv(tester);
    useFakeVoicePlayer();
    final microphone = _useMicrophone(FakeRecorder());
    final client = _client(const []);
    client.json('POST', '/_fedi3/chat/send', {'error': 'x'}, statusCode: 500);
    await _openChat(tester);

    await tester.tap(find.byIcon(Icons.mic_rounded));
    await settleWithIo(tester);
    microphone.speak();
    await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 400)));
    await tester.tap(find.byIcon(Icons.send_rounded).last);
    await settleWithIo(tester);
    expect(File(microphone.path!).existsSync(), isFalse);

    // The first try fails and the recording is not lost.
    expect(find.text('Retry'), findsOneWidget);
    client.json('POST', '/_fedi3/chat/send', {'message_id': 'new'});
    await tester.tap(find.text('Retry'));
    await settleWithIo(tester);

    final bodies = [
      for (final (index, request) in client.requests.indexed)
        if (request.url.path == '/_fedi3/chat/send')
          jsonDecode(client.requestBodies[index]) as Map<String, dynamic>,
    ];
    expect(bodies, hasLength(2));
    expect(bodies[0]['client_message_id'], bodies[1]['client_message_id']);
    expect(client.requestsFor('POST', '/_fedi3/chat/media'), hasLength(1));
    final attachment = (bodies[1]['attachments'] as List).single as Map;
    expect(attachment['note'], isTrue);
    expect(attachment['durationMs'], greaterThanOrEqualTo(300));
    expect(attachment['waveform'], hasLength(48));
  });

  testWidgets('a voice recording is paused, heard and thrown away',
      (tester) async {
    await setUpPumpEnv(tester);
    useFakeVoicePlayer();
    final microphone = _useMicrophone(FakeRecorder());
    final results = await _open(tester, VoiceRecorder.show);

    microphone.speak();
    await tester.pump();
    await tester.tap(find.byTooltip('Pause'));
    await tester.pump();
    await tester.tap(find.byTooltip('Continue recording'));
    await tester.pump();
    await tester.tap(find.byTooltip('Stop and listen'));
    await settleWithIo(tester);
    expect(microphone.calls, ['start', 'pause', 'resume', 'stop']);
    expect(find.byIcon(Icons.play_arrow_rounded), findsOneWidget);
    await tester.tap(find.byTooltip('Discard'));
    await settleWithIo(tester);
    expect(results, [null]);
    expect(File(microphone.path!).existsSync(), isFalse);
    expect(microphone.calls.last, 'dispose');
  });

  testWidgets('without the permission nothing is recorded', (tester) async {
    await setUpPumpEnv(tester);
    useFakeVoicePlayer();
    final microphone = _useMicrophone(FakeRecorder(allowed: false));
    await _open(tester, VoiceRecorder.show);
    expect(find.text('Microphone permission denied'), findsOneWidget);
    expect(microphone.calls, isEmpty);
  });

  Future<RecordedNote?> Function(BuildContext) recordWith(
          FakeCapture capture) =>
      (context) => VideoRecorder.show(context, capture);

  testWidgets('a video message is recorded and sent', (tester) async {
    useFakeVoicePlayer();
    final capture = FakeCapture();
    final results = await _open(tester, recordWith(capture));
    expect(find.byKey(const Key('camera')), findsOneWidget);
    await tester.tap(find.byTooltip('Switch camera'));
    await tester.pump();
    await tester.tap(find.byIcon(Icons.send_rounded));
    await tester.pumpAndSettle();
    expect(capture.calls, ['start', 'flip', 'stop', 'dispose']);
    expect(results.single?.name, 'video.webm');
    expect(results.single?.details['note'], isTrue);
  });

  testWidgets('the keyboard closing does not interrupt a video message',
      (tester) async {
    useFakeVoicePlayer();
    tester.view.viewInsets = const FakeViewPadding(bottom: 300);
    addTearDown(tester.view.resetViewInsets);
    final capture = FakeCapture();
    final results = await _open(tester, recordWith(capture));
    tester.view.resetViewInsets();
    await tester.pump(const Duration(seconds: 1));
    await tester.tap(find.byIcon(Icons.send_rounded));
    await tester.pumpAndSettle();
    expect(capture.calls, ['start', 'stop', 'dispose']);
    expect(results.single?.bytes, isNotEmpty);
  });

  testWidgets('a video message can be thrown away', (tester) async {
    useFakeVoicePlayer();
    final capture = FakeCapture();
    final results = await _open(tester, recordWith(capture));
    await tester.tap(find.byTooltip('Discard'));
    await tester.pumpAndSettle();
    expect(results, [null]);
    expect(capture.calls, ['start', 'dispose']);
  });

  testWidgets('a camera that is missing or refused says so', (tester) async {
    useFakeVoicePlayer();
    await _open(
        tester, recordWith(FakeCapture(problem: CaptureProblem.denied)));
    expect(find.textContaining('system settings'), findsOneWidget);
    await tester.tap(find.byTooltip('Discard'));
    await tester.pumpAndSettle();
    await _open(
        tester, recordWith(FakeCapture(problem: CaptureProblem.noCamera)));
    expect(find.textContaining('Check the camera'), findsOneWidget);
  });

  testWidgets('a video message is a circle and a video file is not',
      (tester) async {
    await setUpPumpEnv(tester);
    useFakeVoicePlayer();
    Map<String, dynamic> video(bool note) => {
          'id': '$note',
          'url': 'https://fedi3.test/media/$note',
          'mediaType': 'video/mp4',
          if (note) 'note': true,
          if (note) 'durationMs': 9000,
        };
    _client([_message(2, video(true)), _message(1, video(false))]);
    await _openChat(tester);
    expect(find.byType(VideoNoteTile), findsOneWidget);
    expect(find.text('00:09'), findsOneWidget);
  });
}
