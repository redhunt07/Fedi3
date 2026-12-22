import 'package:fedi3/services/busy_activity.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';

class _Busy extends StatefulWidget {
  const _Busy();
  @override
  State<_Busy> createState() => _BusyState();
}

class _BusyState extends State<_Busy> with BusyScreen {
  @override
  Widget build(BuildContext context) => const SizedBox();
}

void main() {
  setUp(BusyActivity.reset);

  testWidgets('a busy screen counts while mounted, nested screens included',
      (tester) async {
    expect(BusyActivity.busy, isFalse);
    await tester.pumpWidget(const Column(children: [_Busy(), _Busy()]));
    expect(BusyActivity.depth.value, 2);
    await tester.pumpWidget(const Column(children: [_Busy()]));
    expect(BusyActivity.depth.value, 1);
    await tester.pumpWidget(const SizedBox());
    expect(BusyActivity.busy, isFalse);
  });

  test('leaving more often than entering never goes negative', () {
    BusyActivity.leave();
    expect(BusyActivity.depth.value, 0);
  });
}
