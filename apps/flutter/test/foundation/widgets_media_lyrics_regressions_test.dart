import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/theme/contrast_scrim.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/adaptive_contrast_scrim.dart';
import 'package:seaow_music/widgets/lyrics_panel.dart';
import 'package:seaow_music/widgets/seaow_artwork.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

Widget _host(
  Widget child, {
  bool dark = true,
  double textScale = 1.0,
  TargetPlatform? platform,
}) {
  final baseTheme = dark ? buildEspressoDarkTheme() : buildCremaLightTheme();
  return MaterialApp(
    theme: platform == null
        ? baseTheme
        : baseTheme.copyWith(platform: platform),
    builder: (BuildContext context, Widget? inner) {
      return MediaQuery(
        data: MediaQuery.of(context)
            .copyWith(textScaler: TextScaler.linear(textScale)),
        child: inner ?? const SizedBox.shrink(),
      );
    },
    home: Scaffold(body: child),
  );
}

void main() {
  group('LyricsPanel M2B Regression Coverage', () {
    testWidgets(
      'verifies live rendered WCAG AA contrast in Dark & Light and preserves explicit inactiveColor alpha',
      (WidgetTester tester) async {
        const data = LyricsData(
          synced: true,
          lines: <LyricLine>[
            LyricLine(text: 'Active first verse', startMs: 0),
            LyricLine(text: 'Inactive second verse', startMs: 5000),
          ],
        );

        AnimatedDefaultTextStyle lineTextStyle(String text) {
          return tester.widget<AnimatedDefaultTextStyle>(
            find.descendant(
              of: find.byType(LyricsPanel),
              matching: find.ancestor(
                of: find.text(text),
                matching: find.byType(AnimatedDefaultTextStyle),
              ),
            ),
          );
        }

        for (final isDark in const <bool>[true, false]) {
          await tester.pumpWidget(
            _host(
              SizedBox(
                height: 320.0,
                child: LyricsPanel(
                  lyrics: data,
                  positionSeconds: 1.0,
                  strings: SeaowStrings.of(SeaowLocale.en),
                ),
              ),
              dark: isDark,
            ),
          );
          await tester.pumpAndSettle();

          final color = lineTextStyle('Inactive second verse').style.color!;
          final surface = isDark
              ? SeaowDarkColors.surface
              : SeaowLightColors.surface;
          final surfaceContainer = isDark
              ? SeaowDarkColors.surfaceContainer
              : SeaowLightColors.surfaceContainer;

          expect(
            contrastRatio(compositeOver(color, color.a, surface), surface),
            greaterThanOrEqualTo(wcagAaBodyMin),
          );
          expect(
            contrastRatio(
              compositeOver(color, color.a, surfaceContainer),
              surfaceContainer,
            ),
            greaterThanOrEqualTo(wcagAaBodyMin),
          );
        }

        // Explicit caller inactiveColor keeps its exact alpha verbatim.
        final brightMetrics = AdaptiveContrastScrim.resolveMetrics(
          isDarkTheme: true,
          coverSampleColor: Colors.white,
        );
        final customMuted = brightMetrics.mutedInk.withValues(alpha: 0.91);
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 320.0,
              child: LyricsPanel(
                lyrics: data,
                positionSeconds: 1.0,
                strings: SeaowStrings.of(SeaowLocale.en),
                activeColor: brightMetrics.bodyInk,
                inactiveColor: customMuted,
              ),
            ),
            dark: true,
          ),
        );
        await tester.pumpAndSettle();
        final preserved = lineTextStyle('Inactive second verse').style.color!;
        expect(preserved.toARGB32(), customMuted.toARGB32());
      },
    );

    testWidgets(
      'handles ScrollController swap null->ext->null, preserves manual scroll pause across value-equal rebuilds, and supports unsynced lyrics',
      (WidgetTester tester) async {
        List<LyricLine> makeLines() => List<LyricLine>.generate(
          30,
          (int i) => LyricLine(text: 'Verse $i', startMs: i * 4000),
        );

        final ext1 = ScrollController();
        final ext2 = ScrollController();
        addTearDown(ext1.dispose);
        addTearDown(ext2.dispose);
        double? sought;

        // Start owned (null) -> swap to ext1 -> back to null -> ext2 -> dispose.
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 0.0,
                strings: SeaowStrings.of(SeaowLocale.fr),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();

        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 0.0,
                strings: SeaowStrings.of(SeaowLocale.fr),
                scrollController: ext1,
                onSeekLine: (double s) => sought = s,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        // User scrolls manually -> value-equal rebuild with new List preserves pause!
        await tester.drag(
          find.byKey(LyricsPanel.scrollViewKey),
          const Offset(0.0, -320.0),
        );
        await tester.pumpAndSettle();
        final manualOffset = ext1.offset;
        expect(manualOffset, greaterThan(100.0));

        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 4.5,
                strings: SeaowStrings.of(SeaowLocale.fr),
                scrollController: ext1,
                onSeekLine: (double s) => sought = s,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(ext1.offset, closeTo(manualOffset, 1.0));

        // Tapping a visible synced line clears manual pause & allows immediate auto-scroll.
        final viewportRect = tester.getRect(
          find.byKey(LyricsPanel.scrollViewKey),
        );
        int? visibleIndex;
        for (var i = 0; i < 30; i++) {
          final center = tester.getCenter(find.text('Verse $i'));
          if (center.dy > viewportRect.top + 30.0 &&
              center.dy < viewportRect.bottom - 30.0) {
            visibleIndex = i;
            break;
          }
        }
        expect(visibleIndex, isNotNull);
        await tester.tap(find.text('Verse $visibleIndex'));
        await tester.pump();
        expect(sought, visibleIndex! * 4.0);

        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 108.0,
                strings: SeaowStrings.of(SeaowLocale.fr),
                scrollController: ext1,
                onSeekLine: (double s) => sought = s,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(ext1.offset, greaterThan(manualOffset + 100.0));

        // Swap ext1 -> null -> ext2 AND verify hasTrack false -> true centers cached lyrics.
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 88.0,
                hasTrack: false,
                strings: SeaowStrings.of(SeaowLocale.fr),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: makeLines(), synced: true),
                positionSeconds: 88.0,
                hasTrack: true,
                strings: SeaowStrings.of(SeaowLocale.fr),
                scrollController: ext2,
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(ext2.offset, greaterThan(100.0));

        // Unsynced plain lyrics render active contrast & ignore taps.
        double? unsyncedSeek;
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: const LyricsData(
                  synced: false,
                  lines: <LyricLine>[
                    LyricLine(text: 'Plain verse one'),
                    LyricLine(text: 'Plain verse two'),
                  ],
                ),
                positionSeconds: 12.0,
                strings: SeaowStrings.of(SeaowLocale.en),
                onSeekLine: (double s) => unsyncedSeek = s,
              ),
            ),
            dark: true,
          ),
        );
        await tester.pumpAndSettle();
        final plainStyle = tester.widget<AnimatedDefaultTextStyle>(
          find.descendant(
            of: find.byType(LyricsPanel),
            matching: find.ancestor(
              of: find.text('Plain verse one'),
              matching: find.byType(AnimatedDefaultTextStyle),
            ),
          ),
        );
        expect(
          plainStyle.style.color?.toARGB32(),
          SeaowDarkColors.onSurface.toARGB32(),
        );
        await tester.tap(find.text('Plain verse one'));
        await tester.pump();
        expect(unsyncedSeek, isNull);
      },
    );

    testWidgets(
      'suppresses scrollbars standalone on Desktop Linux without SeaowNoScrollbarBehavior',
      (WidgetTester tester) async {
        final lines = List<LyricLine>.generate(
          24,
          (int i) => LyricLine(text: 'Line $i', startMs: i * 3000),
        );
        await tester.pumpWidget(
          _host(
            SizedBox(
              height: 280.0,
              child: LyricsPanel(
                lyrics: LyricsData(lines: lines, synced: true),
                positionSeconds: 0.0,
                desktop: true,
                strings: SeaowStrings.of(SeaowLocale.en),
              ),
            ),
            dark: true,
            platform: TargetPlatform.linux,
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byType(Scrollbar), findsNothing);
        expect(find.byType(RawScrollbar), findsNothing);
      },
    );
  });

  group('AdaptiveContrastScrim Bottom-Localized Mode', () {
    testWidgets(
      'supports bottomLocalizedOnly opt-in while preserving topVeil WCAG floor',
      (WidgetTester tester) async {
        final metrics = AdaptiveContrastScrim.resolveMetrics(
          isDarkTheme: true,
          coverSampleColor: Colors.white,
          foregroundTextColor: SeaowDarkColors.onSurface,
        );
        await tester.pumpWidget(
          _host(
            const SizedBox(
              width: 320.0,
              height: 200.0,
              child: AdaptiveContrastScrim(
                background: ColoredBox(color: Colors.white),
                coverSampleColor: Colors.white,
                foregroundTextColor: SeaowDarkColors.onSurface,
                bottomLocalizedOnly: true,
                includeTopVeil: true,
                child: SizedBox.shrink(),
              ),
            ),
          ),
        );
        final scrimGrad =
            ((tester
                            .widget<DecoratedBox>(
                              find.byKey(AdaptiveContrastScrim.scrimOverlayKey),
                            )
                            .decoration
                        as BoxDecoration)
                    .gradient!
                as LinearGradient);
        expect(scrimGrad.colors.first.a, lessThan(scrimGrad.colors.last.a));
        expect(
          contrastRatio(
            metrics.bodyInk,
            compositeOver(
              scrimGrad.colors.last,
              scrimGrad.colors.last.a,
              Colors.white,
            ),
          ),
          greaterThanOrEqualTo(wcagAaBodyMin),
        );
        final topColor =
            ((tester
                                .widget<DecoratedBox>(
                                  find.byKey(AdaptiveContrastScrim.topVeilKey),
                                )
                                .decoration
                            as BoxDecoration)
                        .gradient!
                    as LinearGradient)
                .colors
                .first;
        expect(
          contrastRatio(
            metrics.bodyInk,
            compositeOver(topColor, topColor.a, Colors.white),
          ),
          greaterThanOrEqualTo(wcagAaBodyMin),
        );
      },
    );
  });

  group('SeaowTrackRow Crema Contrast & Real 320dp + 1.3x Overflow Safety', () {
    const longTrack = TrackItem(
      id: 'trk_long',
      title:
          'A Very Long Track Title With\u{202F}Spaces For Narrow Layout Stress',
      artist: 'Extremely Long Artist Name',
      album: 'Very Long Album Title Edition',
      durationSeconds: 3661,
      isLiked: true,
      isOffline: true,
    );

    testWidgets(
      'uses high-contrast caramel equalizer on Crema Light thumbnail overlay and avoids 320dp + 1.3x overflow across all modes',
      (WidgetTester tester) async {
        tester.view.physicalSize = const Size(320.0, 600.0);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);

        // Crema Light mobile thumbnail equalizer uses SeaowDarkColors.primary (#F2B880).
        await tester.pumpWidget(
          _host(
            SeaowTrackRow(
              track: longTrack,
              mode: SeaowTrackRowMode.mobile,
              isCurrent: true,
              isPlaying: false,
              isOffline: true,
              rankNumber: 99,
              showDuration: true,
              showActions: true,
              strings: SeaowStrings.of(SeaowLocale.fr),
            ),
            dark: false,
            textScale: 1.3,
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        final eq = tester.widget<SeaowEqualizerBars>(
          find.byKey(SeaowTrackRow.equalizerKey),
        );
        expect(eq.color?.toARGB32(), SeaowDarkColors.primary.toARGB32());
        final scrimBox = tester.widget<ColoredBox>(
          find
              .ancestor(
                of: find.byKey(SeaowTrackRow.equalizerKey),
                matching: find.byType(ColoredBox),
              )
              .first,
        );
        expect(
          contrastRatio(
            eq.color!,
            compositeOver(scrimBox.color, scrimBox.color.a, Colors.white),
          ),
          greaterThanOrEqualTo(wcagAaMutedMin),
        );
        expect(
          contrastRatio(
            eq.color!,
            compositeOver(scrimBox.color, scrimBox.color.a, Colors.black),
          ),
          greaterThanOrEqualTo(wcagAaMutedMin),
        );

        // Stress all three modes at real 320dp + 1.3x with duration, rank, offline, actions.
        for (final mode in SeaowTrackRowMode.values) {
          await tester.pumpWidget(
            _host(
              SeaowTrackRow(
                track: longTrack,
                mode: mode,
                isCurrent: false,
                isOffline: true,
                rankNumber: 99,
                showAlbumColumn: true,
                showDuration: true,
                showActions: true,
                strings: SeaowStrings.of(SeaowLocale.en),
              ),
              dark: true,
              textScale: 1.3,
            ),
          );
          await tester.pumpAndSettle();
          expect(
            tester.takeException(),
            isNull,
            reason: 'Overflow detected at 320dp + 1.3x for $mode',
          );
        }
      },
    );
  });

  group('SeaowArtwork Non-Finite & Malformed HTTPS Guards', () {
    testWidgets(
      'handles NaN/Infinity hue & borderRadius and rejects malformed HTTPS',
      (WidgetTester tester) async {
        for (final badUrl in const <String>[
          'https://',
          'https://[bad',
          'https://user:pass@host.example/a.jpg',
          'http://cdn.example/a.jpg',
        ]) {
          expect(
            SeaowArtwork.resolveImageProvider(coverUrl: badUrl),
            isNull,
            reason: 'Expected null provider for $badUrl',
          );
        }
        expect(
          SeaowArtwork.resolveImageProvider(
            coverUrl: 'https://cdn.example/a.jpg',
          ),
          isA<NetworkImage>(),
        );
        expect(
          SeaowArtwork.resolveImageProvider(
            coverUrl: 'HTTPS://CDN.EXAMPLE/a.jpg',
          ),
          isA<NetworkImage>(),
        );

        for (final badHue in const <double>[
          double.nan,
          double.infinity,
          double.negativeInfinity,
        ]) {
          await tester.pumpWidget(
            _host(
              Center(
                child: SeaowArtwork(
                  size: 64.0,
                  hue: badHue,
                  borderRadius: double.infinity,
                ),
              ),
            ),
          );
          await tester.pump();
          expect(tester.takeException(), isNull);
          expect(find.byKey(SeaowArtwork.fallbackSwatchKey), findsOneWidget);
        }
      },
    );
  });
}
