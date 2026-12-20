import 'package:ciphershare/main.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  for (final width in [390.0, 1100.0]) {
    testWidgets('Unavailable engine at width $width', (tester) async {
      tester.view.physicalSize = Size(width, 850);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(const CipherShare(failure: 'Engine unavailable'));
      expect(find.text('Engine unavailable'), findsOneWidget);
      await tester.tap(find.text('Receive'));
      await tester.pumpAndSettle();
      expect(find.text('Choose destination'), findsOneWidget);
      await tester.ensureVisible(find.text('Local network').first);
      await tester.tap(find.text('Local network').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Direct with relay fallback').last);
      await tester.pumpAndSettle();
      expect(find.text('Relay IPv4 address and port'), findsOneWidget);
      await tester.tap(find.text('Settings'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Dark mode'));
      await tester.pumpAndSettle();
      expect(
        Theme.of(tester.element(find.text('Dark mode'))).brightness,
        Brightness.light,
      );
    });
  }
}
