import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

void main() {
  test('parseSeaowAppChannel resolves release, beta, nightly and legacy aliases', () {
    expect(parseSeaowAppChannel('release'), SeaowAppChannel.release);
    expect(parseSeaowAppChannel(''), SeaowAppChannel.release);
    expect(parseSeaowAppChannel('beta'), SeaowAppChannel.beta);
    expect(parseSeaowAppChannel('ptb'), SeaowAppChannel.beta);
    expect(parseSeaowAppChannel('nightly'), SeaowAppChannel.nightly);
    expect(parseSeaowAppChannel('canary'), SeaowAppChannel.nightly);
  });

  testWidgets('SeaowEmblem renders channel-specific brand palettes for Beta and Nightly', (
    WidgetTester tester,
  ) async {
    Future<SeaowEmblemPainter> pumpFor(SeaowAppChannel channel) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: buildEspressoDarkTheme(),
          home: Scaffold(
            body: Center(
              child: SeaowEmblem(size: 48, channelOverride: channel),
            ),
          ),
        ),
      );
      final paint = tester.widget<CustomPaint>(
        find.descendant(
          of: find.byType(SeaowEmblem),
          matching: find.byType(CustomPaint),
        ),
      );
      return paint.painter! as SeaowEmblemPainter;
    }

    final rel = await pumpFor(SeaowAppChannel.release);
    expect(rel.primaryBarColor, SeaowDarkColors.primary);
    expect(rel.backdropColor, SeaowDarkColors.surfaceContainerHigh);

    final beta = await pumpFor(SeaowAppChannel.beta);
    expect(beta.backdropColor, SeaowLightColors.background);
    expect(beta.primaryBarColor, SeaowLightColors.primary);

    final nightly = await pumpFor(SeaowAppChannel.nightly);
    expect(nightly.backdropColor, const Color(0xFF12141E));
    expect(nightly.primaryBarColor, const Color(0xFF9DB4FF));
  });
}
