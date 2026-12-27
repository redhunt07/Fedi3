import 'package:fedi3/model/live_layout.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('layouts round-trip and are clamped', () {
    final layout = LiveLayout.fromJson({
      'mode': 'screen',
      'pip': {'x': 2, 'y': -1, 'size': 0.9, 'shape': 'square'},
    });
    expect(layout.screen, isTrue);
    expect(layout.visible, isTrue);
    expect(layout.x, 1);
    expect(layout.y, 0);
    expect(layout.size, LiveLayout.maxSize);
    expect(layout.shape, LivePipShape.square);
    expect(LiveLayout.fromJson(layout.toJson()), layout);

    final camera = LiveLayout.fromJson(const {});
    expect(camera.screen, isFalse);
    expect(camera.showsPip, isFalse);
    expect(camera.copyWith(x: 5).x, 1);
  });

  test('the second video section of an answer is marked as the bubble', () {
    const sdp = 'v=0\r\n'
        'm=audio 9 UDP/TLS/RTP/SAVPF 111\r\n'
        'a=msid:mic-stream mic-track\r\n'
        'm=video 9 UDP/TLS/RTP/SAVPF 96\r\n'
        'a=msid:screen-stream screen-track\r\n'
        'm=video 9 UDP/TLS/RTP/SAVPF 96\r\n'
        'a=msid:cam-stream cam-track\r\n'
        'a=ssrc:42 msid:cam-stream cam-track\r\n';
    final marked = markPipSection(sdp);
    expect(marked, contains('a=msid:$livePipMarker cam-track'));
    expect(marked, contains('a=ssrc:42 msid:$livePipMarker cam-track'));
    expect(marked, contains('a=msid:screen-stream screen-track'));
    expect(marked, contains('a=msid:mic-stream mic-track'));
    // A camera-only answer has one video section and stays as it is.
    const single = 'v=0\r\nm=video 9 X 96\r\na=msid:s t\r\n';
    expect(markPipSection(single), single);
  });
}
