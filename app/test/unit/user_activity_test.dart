import 'package:fedi3/services/user_activity.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  setUp(UserActivity.reset);
  tearDown(UserActivity.reset);

  test('without actions the user is away after five minutes', () {
    UserActivity.check(const Duration(minutes: 4, seconds: 59));
    expect(UserActivity.idle.value, isFalse);
    UserActivity.check(const Duration(minutes: 5));
    expect(UserActivity.idle.value, isTrue);
    UserActivity.touch();
    expect(UserActivity.idle.value, isFalse);
  });

  test('a playing video counts as use until the last one stops', () {
    final first = Object();
    final second = Object();
    UserActivity.setPlaying(first, true);
    UserActivity.setPlaying(second, true);
    UserActivity.setPlaying(first, false);
    UserActivity.check(const Duration(hours: 1));
    expect(UserActivity.idle.value, isFalse);
    UserActivity.setPlaying(second, false);
    UserActivity.check(const Duration(minutes: 5));
    expect(UserActivity.idle.value, isTrue);
  });
}
