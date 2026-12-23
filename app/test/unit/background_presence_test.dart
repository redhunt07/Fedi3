import 'package:fedi3/services/background_presence.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  tearDown(BackgroundPresence.close);

  test('the service learns the status only while the interface is open',
      () async {
    const wait = Duration(milliseconds: 200);
    expect(await BackgroundPresence.ask(timeout: wait), isNull);

    String? status = 'away';
    BackgroundPresence.answer(() => status);
    expect(await BackgroundPresence.ask(timeout: wait), 'away');
    status = null;
    expect(await BackgroundPresence.ask(timeout: wait), isNull);

    BackgroundPresence.close();
    expect(await BackgroundPresence.ask(timeout: wait), isNull);
  });
}
