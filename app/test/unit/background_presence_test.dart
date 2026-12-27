import 'package:fedi3/services/background_presence.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  tearDown(BackgroundPresence.close);

  test('the service learns the status only while the interface is open',
      () async {
    const wait = Duration(milliseconds: 200);
    expect(await BackgroundPresence.ask(timeout: wait), isNull);

    String? status = 'away';
    bool foreground = false;
    BackgroundPresence.answer(
        () => UiPresence(foreground: foreground, status: status));
    expect(await BackgroundPresence.ask(timeout: wait), 'away');
    status = null;
    expect(await BackgroundPresence.ask(timeout: wait), isNull);

    BackgroundPresence.close();
    expect(await BackgroundPresence.ask(timeout: wait), isNull);
  });

  test('the service learns whether the interface is in the foreground',
      () async {
    const wait = Duration(milliseconds: 200);
    // Closed app: no interface isolate, so the service owns the core.
    expect(await BackgroundPresence.probe(timeout: wait), isNull);

    bool foreground = true;
    String? status = 'away';
    BackgroundPresence.answer(
        () => UiPresence(foreground: foreground, status: status));

    var probe = await BackgroundPresence.probe(timeout: wait);
    expect(probe, isNotNull);
    expect(probe!.foreground, isTrue);
    expect(probe.status, 'away');

    // Backgrounded (but still open): the interface hands the core over.
    foreground = false;
    probe = await BackgroundPresence.probe(timeout: wait);
    expect(probe!.foreground, isFalse);
    expect(probe.status, 'away');

    BackgroundPresence.close();
    expect(await BackgroundPresence.probe(timeout: wait), isNull);
  });
}
