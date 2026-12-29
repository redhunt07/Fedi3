import 'dart:convert';

import 'package:fedi3/services/call/media_seal.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('a missing or malformed media key leaves the call as it was', () async {
    expect(await MediaSeal.accept(null), isNull);
    expect(await MediaSeal.accept(42), isNull);
    expect(await MediaSeal.accept('not base64 !'), isNull);
    expect(await MediaSeal.accept(base64Encode(List.filled(16, 1))), isNull);
  });

  test('a platform that cannot encrypt frames offers no key', () async {
    // The test host has no WebRTC: the call must go on without the extra layer.
    expect(await MediaSeal.offer(), isNull);
    expect(await MediaSeal.accept(base64Encode(List.filled(32, 1))), isNull);
  });
}
