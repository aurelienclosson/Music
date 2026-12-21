import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/theme/contrast_scrim.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/theme/seaow_typography.dart';
import 'package:seaow_music/widgets/pixel_wave_scrubber.dart';
import 'package:seaow_music/widgets/play_fab.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

Widget _wrapTheme(Widget child, {bool dark = true}) {
  return MaterialApp(
    theme: dark ? buildEspressoDarkTheme() : buildCremaLightTheme(),
    home: Scaffold(body: Center(child: child)),
  );
}

void main() {
  group('SeaowIcons, SeaowEmblem, and SeaowEqualizerBars', () {
    test('T2-F11-04: SeaowIcons.lyrics renders a 4-contour Microphone path', () {
      expect(SeaowIcons.lyrics, SeaowIconGlyph.lyrics);
      expect(SeaowIconGeometry.isMicrophoneGlyph(SeaowIcons.lyrics), isTrue);

      final path = SeaowIconGeometry.buildLyricsMicrophonePath(24.0);
      final metrics = path.computeMetrics().toList();
      expect(metrics.length, 4);
      // Contour 1: closed pill capsule head.
      expect(metrics[0].isClosed, isTrue);
      // Contour 2: curved U-cradle arc (length strictly exceeds chord distance).
      final cradleStart = metrics[1].getTangentForOffset(0.0)!.position;
      final cradleEnd = metrics[1]
          .getTangentForOffset(metrics[1].length)!
          .position;
      final chord = (cradleEnd - cradleStart).distance;
      expect(metrics[1].length, greaterThan(chord * 1.4));
      // Contour 3: vertical stem.
      final stemStart = metrics[2].getTangentForOffset(0.0)!.position;
      final stemEnd = metrics[2]
          .getTangentForOffset(metrics[2].length)!
          .position;
      expect((stemEnd.dx - stemStart.dx).abs(), lessThan(0.01));
      expect((stemEnd.dy - stemStart.dy).abs(), greaterThan(3.0));
      // Contour 4: horizontal base.
      final baseStart = metrics[3].getTangentForOffset(0.0)!.position;
      final baseEnd = metrics[3]
          .getTangentForOffset(metrics[3].length)!
          .position;
      expect((baseEnd.dy - baseStart.dy).abs(), lessThan(0.01));
      expect((baseEnd.dx - baseStart.dx).abs(), greaterThan(6.0));

      final bounds = path.getBounds();
      expect(bounds.height, greaterThan(bounds.width));
    });

    test('All SeaowIconGlyph enum values paint cleanly onto Canvas', () {
      for (final glyph in SeaowIconGlyph.values) {
        final recorder = ui.PictureRecorder();
        final canvas = Canvas(recorder);
        final painter = SeaowIconPainter(
          glyph: glyph,
          color: SeaowDarkColors.onSurface,
          badgeColor: SeaowDarkColors.success,
          badgeCheckColor: SeaowDarkColors.successBadgeCheckInk,
        );
        painter.paint(canvas, const Size.square(24.0));
        final picture = recorder.endRecording();
        picture.dispose();
      }
      expect(SeaowIconGlyph.values.length, greaterThanOrEqualTo(49));
    });

    testWidgets(
      'T1-F11-01 & T3-07: Play optical shift, success badge tokens, emblem, and equalizer',
      (WidgetTester tester) async {
        expect(SeaowIconGeometry.playTriangleGridPoints, const <Offset>[
          Offset(6.2, 4.4),
          Offset(19.6, 12.0),
          Offset(6.2, 19.6),
        ]);

        await tester.pumpWidget(
          _wrapTheme(
            const Row(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                SeaowIcon(SeaowIcons.play, size: 24.0),
                SeaowIcon(SeaowIcons.downloadDone, size: 20.0),
                SeaowIcon(SeaowIcons.playlistDone, size: 20.0),
                SeaowIcon(SeaowIcons.listenTogether, size: 20.0),
                SeaowEmblem(size: 38.0, bars: SeaowEmblemBars.five),
                SeaowEmblem(
                  size: 38.0,
                  bars: SeaowEmblemBars.seven,
                  monochrome: true,
                ),
              ],
            ),
            dark: true,
          ),
        );

        final playTransform = tester.widget<Transform>(
          find.descendant(
            of: find.byWidgetPredicate(
              (Widget w) => w is SeaowIcon && w.glyph == SeaowIcons.play,
            ),
            matching: find.byType(Transform),
          ),
        );
        expect(
          playTransform.transform.storage[12],
          closeTo(24.0 * SeaowTypography.opticalPlayGlyphOffsetFactor, 1e-4),
        );

        final dlPainterDark =
            tester
                    .widget<CustomPaint>(
                      find.descendant(
                        of: find.byWidgetPredicate(
                          (Widget w) =>
                              w is SeaowIcon &&
                              w.glyph == SeaowIcons.downloadDone,
                        ),
                        matching: find.byType(CustomPaint),
                      ),
                    )
                    .painter!
                as SeaowIconPainter;
        expect(
          dlPainterDark.badgeColor?.toARGB32(),
          SeaowDarkColors.success.toARGB32(),
        );
        expect(
          dlPainterDark.badgeCheckColor?.toARGB32(),
          SeaowDarkColors.successBadgeCheckInk.toARGB32(),
        );

        // Zero text inside emblem or listenTogether icon.
        expect(
          find.descendant(
            of: find.byType(SeaowEmblem),
            matching: find.byType(Text),
          ),
          findsNothing,
        );
        expect(
          find.descendant(
            of: find.byWidgetPredicate(
              (Widget w) =>
                  w is SeaowIcon && w.glyph == SeaowIcons.listenTogether,
            ),
            matching: find.byType(Text),
          ),
          findsNothing,
        );

        // Switch to Crema Light and verify live success badge color update.
        await tester.pumpWidget(
          _wrapTheme(
            const SeaowIcon(SeaowIcons.playlistDone, size: 20.0),
            dark: false,
          ),
        );
        await tester.pumpAndSettle();
        final plPainterLight =
            tester
                    .widget<CustomPaint>(
                      find.descendant(
                        of: find.byType(SeaowIcon),
                        matching: find.byType(CustomPaint),
                      ),
                    )
                    .painter!
                as SeaowIconPainter;
        expect(
          plPainterLight.badgeColor?.toARGB32(),
          SeaowLightColors.success.toARGB32(),
        );
        expect(
          plPainterLight.badgeCheckColor?.toARGB32(),
          SeaowLightColors.successBadgeCheckInk.toARGB32(),
        );
      },
    );

    testWidgets('SeaowEqualizerBars animates when playing and settles paused', (
      WidgetTester tester,
    ) async {
      await tester.pumpWidget(
        _wrapTheme(const SeaowEqualizerBars(playing: true, size: 16.0)),
      );
      final painter =
          tester
                  .widget<CustomPaint>(find.byKey(SeaowEqualizerBars.canvasKey))
                  .painter!
              as SeaowEqualizerBarsPainter;
      final before = painter.currentFractions;
      await tester.pump(const Duration(milliseconds: 220));
      final after = painter.currentFractions;
      expect(after, isNot(equals(before)));

      // Pause stops repeating controller cleanly so pumpAndSettle completes.
      await tester.pumpWidget(
        _wrapTheme(const SeaowEqualizerBars(playing: false, size: 16.0)),
      );
      await tester.pumpAndSettle();

      // Re-enable playing and unmount immediately -> zero ticker leak errors.
      await tester.pumpWidget(
        _wrapTheme(const SeaowEqualizerBars(playing: true, size: 16.0)),
      );
      await tester.pump(const Duration(milliseconds: 80));
      await tester.pumpWidget(_wrapTheme(const SizedBox.shrink()));
    });
  });

  group('SeaowPlayFab / PlayFab (T1-F11-01, T2-F11-01, T3-07)', () {
    testWidgets('stays 100% circular across paused, playing, and buffering', (
      WidgetTester tester,
    ) async {
      expect(SeaowPlayFab.computeGlyphSize(10.0), 28.0);
      expect(SeaowPlayFab.computeGlyphSize(double.nan), 28.0);
      var taps = 0;
      for (final diameter in const <double>[32.0, 40.0, 56.0, 64.0]) {
        await tester.pumpWidget(
          _wrapTheme(
            PlayFab(
              playing: false,
              size: diameter,
              onPressed: () => taps++,
            ),
            dark: true,
          ),
        );
        expect(find.byType(ClipOval), findsOneWidget);
        final matPaused = tester.widget<Material>(
          find.byKey(SeaowPlayFab.materialKey),
        );
        expect(matPaused.shape, isA<CircleBorder>());
        expect(tester.getSize(find.byType(PlayFab)), Size.square(diameter));
        final playIcon = tester.widget<SeaowIcon>(
          find.byKey(SeaowPlayFab.playGlyphKey),
        );
        final ratio = playIcon.size / diameter;
        expect(ratio, inInclusiveRange(0.48, 0.52));
        expect(
          contrastRatio(
            SeaowDarkColors.onPrimary,
            matPaused.color!,
          ),
          greaterThanOrEqualTo(wcagAaBodyMin),
        );

        await tester.tap(find.byType(PlayFab));
      }
      expect(taps, 4);

      // Playing state: still CircleBorder, Pause glyph shown.
      await tester.pumpWidget(
        _wrapTheme(
          PlayFab(
            playing: true,
            size: 56.0,
            useContainerWhenPaused: true,
            onPressed: () {},
          ),
          dark: false,
        ),
      );
      await tester.pumpAndSettle();
      final matPlaying = tester.widget<Material>(
        find.byKey(SeaowPlayFab.materialKey),
      );
      expect(matPlaying.shape, isA<CircleBorder>());
      expect(matPlaying.color?.toARGB32(), SeaowLightColors.primary.toARGB32());
      expect(find.byKey(SeaowPlayFab.pauseGlyphKey), findsOneWidget);

      // Paused with useContainerWhenPaused switches to primaryContainer.
      await tester.pumpWidget(
        _wrapTheme(
          PlayFab(
            playing: false,
            size: 56.0,
            useContainerWhenPaused: true,
            onPressed: () {},
          ),
          dark: false,
        ),
      );
      await tester.pumpAndSettle();
      final matContainerPaused = tester.widget<Material>(
        find.byKey(SeaowPlayFab.materialKey),
      );
      expect(
        matContainerPaused.color?.toARGB32(),
        SeaowLightColors.primaryContainer.toARGB32(),
      );

      // T2-F11-01: Buffering renders centered spinner inside unchanged circle.
      await tester.pumpWidget(
        _wrapTheme(
          PlayFab(playing: true, buffering: true, size: 56.0, onPressed: () {}),
          dark: true,
        ),
      );
      expect(find.byKey(SeaowPlayFab.bufferingSpinnerKey), findsOneWidget);
      expect(find.byKey(SeaowPlayFab.playGlyphKey), findsNothing);
      expect(find.byKey(SeaowPlayFab.pauseGlyphKey), findsNothing);
      expect(
        tester.widget<Material>(find.byKey(SeaowPlayFab.materialKey)).shape,
        isA<CircleBorder>(),
      );
    });
  });

  group('PixelWaveScrubber (T1-F11-02, T2-F11-02)', () {
    test('pure progress, seek, and flat-line waveform helpers guard boundaries', () {
      expect(computeWaveScrubberProgress(0.0, 0.0), 0.0);
      expect(computeWaveScrubberProgress(50.0, 0.0), 0.0);
      expect(computeWaveScrubberProgress(50.0, -10.0), 0.0);
      expect(computeWaveScrubberProgress(double.nan, 120.0), 0.0);
      expect(computeWaveScrubberProgress(10.0, double.infinity), 0.0);
      expect(computeWaveScrubberProgress(-5.0, 120.0), 0.0);
      expect(computeWaveScrubberProgress(240.0, 120.0), 1.0);
      expect(computeWaveScrubberProgress(60.0, 120.0), 0.5);

      expect(computeSeekSecondsFromRatio(double.nan, 100.0), 0.0);
      expect(computeSeekSecondsFromRatio(1.5, 100.0), 100.0);
      expect(computeSeekSecondsFromRatio(-0.2, 100.0), 0.0);
      expect(computeSeekSecondsFromRatio(0.25, 200.0), 50.0);

      final flat = buildPixelWaveSinusoidalPath(
        width: 200.0,
        centerY: 22.0,
        period: 24.0,
        amplitude: 0.0,
        phaseOffset: 5.0,
      );
      expect(flat.getBounds().height, 0.0);
      expect(
        buildPixelWaveSinusoidalPath(
          width: 0.0,
          centerY: 22.0,
          period: 24.0,
          amplitude: 4.8,
          phaseOffset: 0.0,
        ).getBounds(),
        Rect.zero,
      );
      final wavy = buildPixelWaveSinusoidalPath(
        width: 200.0,
        centerY: 22.0,
        period: 24.0,
        amplitude: 4.8,
        phaseOffset: 4.0,
      );
      expect(wavy.getBounds().height, greaterThan(4.0));
    });

    testWidgets('full mode seeks via tap/drag, drifts while playing, settles paused', (
      WidgetTester tester,
    ) async {
      double? lastPreview;
      double? lastSeek;

      await tester.pumpWidget(
        _wrapTheme(
          SizedBox(
            width: 300.0,
            child: PixelWaveScrubber(
              positionSeconds: 60.0,
              durationSeconds: 200.0,
              playing: true,
              showTimestamps: true,
              onSeekPreview: (double s) => lastPreview = s,
              onSeek: (double s) => lastSeek = s,
            ),
          ),
          dark: true,
        ),
      );

      final canvasFinder = find.byKey(PixelWaveScrubber.canvasKey);
      expect(tester.getSize(canvasFinder).height, 44.0);
      final painter =
          tester.widget<CustomPaint>(canvasFinder).painter!
              as PixelWaveScrubberPainter;
      expect(painter.activeColor.toARGB32(), SeaowDarkColors.primary.toARGB32());
      expect(painter.currentThumbSize, PixelWaveScrubber.restingThumbSize);
      expect(find.text('1:00'), findsOneWidget);
      expect(find.text('3:20'), findsOneWidget);

      final phase0 = painter.currentPhaseFraction;
      await tester.pump(const Duration(milliseconds: 400));
      expect(painter.currentPhaseFraction, greaterThan(phase0));

      // Tap at horizontal center -> seeks ~100s.
      await tester.tapAt(tester.getCenter(canvasFinder));
      await tester.pump();
      expect(lastSeek, closeTo(100.0, 4.0));

      // Horizontal drag expands thumb to 5x20 and commits seek on release.
      final boxRect = tester.getRect(canvasFinder);
      final gesture = await tester.startGesture(
        Offset(boxRect.left + boxRect.width * 0.2, boxRect.center.dy),
      );
      await gesture.moveTo(
        Offset(boxRect.left + boxRect.width * 0.8, boxRect.center.dy),
      );
      await tester.pump();
      final draggingPainter =
          tester.widget<CustomPaint>(canvasFinder).painter!
              as PixelWaveScrubberPainter;
      expect(draggingPainter.currentThumbSize, PixelWaveScrubber.draggingThumbSize);
      expect(lastPreview, closeTo(160.0, 5.0));
      await gesture.up();
      await tester.pump();
      expect(lastSeek, closeTo(160.0, 5.0));

      // Transition to paused settles wave amplitude to 0.0 cleanly.
      await tester.pumpWidget(
        _wrapTheme(
          SizedBox(
            width: 300.0,
            child: PixelWaveScrubber(
              positionSeconds: 999.0,
              durationSeconds: 0.0,
              playing: false,
              onSeek: (_) {},
            ),
          ),
          dark: true,
        ),
      );
      await tester.pumpAndSettle();
      final pausedPainter =
          tester.widget<CustomPaint>(canvasFinder).painter!
              as PixelWaveScrubberPainter;
      expect(pausedPainter.progress, 0.0);
      expect(pausedPainter.currentAmplitudeFactor, 0.0);
    });

    testWidgets('mini mode omits thumb, uses 10dp height, and ignores tap by default', (
      WidgetTester tester,
    ) async {
      var sought = false;
      await tester.pumpWidget(
        _wrapTheme(
          SizedBox(
            width: 260.0,
            child: PixelWaveScrubber(
              positionSeconds: 45.0,
              durationSeconds: 90.0,
              playing: true,
              mini: true,
              onSeek: (_) => sought = true,
            ),
          ),
          dark: false,
        ),
      );
      final canvasFinder = find.byKey(PixelWaveScrubber.canvasKey);
      expect(tester.getSize(canvasFinder).height, 10.0);
      final painter =
          tester.widget<CustomPaint>(canvasFinder).painter!
              as PixelWaveScrubberPainter;
      expect(painter.currentThumbSize, isNull);
      expect(painter.currentAmplitudePx, closeTo(2.5, 0.1));
      expect(painter.activeColor.toARGB32(), SeaowLightColors.primary.toARGB32());

      await tester.tapAt(tester.getCenter(canvasFinder));
      await tester.pump();
      expect(sought, isFalse);

      // Unmount while playing -> zero ticker leak exceptions.
      await tester.pumpWidget(_wrapTheme(const SizedBox.shrink()));
    });

    testWidgets(
      'holds frozen phase on pause/buffer, resolves tap vs drag/scroll cleanly, resets drag on disable, and exposes mini slider semantics',
      (WidgetTester tester) async {
        final canvasFinder = find.byKey(PixelWaveScrubber.canvasKey);
        PixelWaveScrubberPainter currentPainter() =>
            tester.widget<CustomPaint>(canvasFinder).painter!
                as PixelWaveScrubberPainter;
        Widget buildBar({
          required bool playing,
          bool buffering = false,
          double pos = 80.0,
          bool mini = false,
          bool interactiveInMini = false,
          ValueChanged<double>? onSeek,
          ValueChanged<double>? onSeekPreview,
          String? label,
        }) {
          return _wrapTheme(
            SizedBox(
              width: 300.0,
              child: PixelWaveScrubber(
                positionSeconds: pos,
                durationSeconds: 200.0,
                playing: playing,
                buffering: buffering,
                mini: mini,
                interactiveInMini: interactiveInMini,
                semanticLabel: label,
                onSeek: onSeek,
                onSeekPreview: onSeekPreview,
              ),
            ),
          );
        }

        // 1. Pause & buffering phase continuity (zero snap to 0.0 while settling).
        await tester.pumpWidget(buildBar(playing: true));
        await tester.pump(const Duration(milliseconds: 520));
        final frozenPhase = currentPainter().currentPhaseFraction;
        expect(frozenPhase, greaterThan(0.15));

        await tester.pumpWidget(buildBar(playing: true, buffering: true));
        await tester.pump(const Duration(milliseconds: 32));
        expect(currentPainter().currentPhaseFraction, closeTo(frozenPhase, 1e-4));
        expect(currentPainter().currentAmplitudeFactor, greaterThan(0.5));
        await tester.pumpAndSettle();
        expect(currentPainter().currentAmplitudeFactor, 0.0);

        await tester.pumpWidget(buildBar(playing: true));
        await tester.pump(const Duration(milliseconds: 320));
        final pausePhase = currentPainter().currentPhaseFraction;
        await tester.pumpWidget(buildBar(playing: false));
        await tester.pump(const Duration(milliseconds: 32));
        expect(currentPainter().currentPhaseFraction, closeTo(pausePhase, 1e-4));
        await tester.pumpAndSettle();
        expect(currentPainter().currentAmplitudeFactor, 0.0);

        // 2. Press-hold 150ms + horizontal drag -> strictly ONE committed onSeek.
        final seeks = <double>[];
        final previews = <double>[];
        await tester.pumpWidget(
          _wrapTheme(
            SingleChildScrollView(
              child: SizedBox(
                height: 1200.0,
                width: 300.0,
                child: Align(
                  alignment: Alignment.topCenter,
                  child: Padding(
                    padding: const EdgeInsets.only(top: 40.0),
                    child: PixelWaveScrubber(
                      positionSeconds: 100.0,
                      durationSeconds: 200.0,
                      playing: false,
                      onSeekPreview: previews.add,
                      onSeek: seeks.add,
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        final rect = tester.getRect(canvasFinder);
        final drag = await tester.startGesture(
          Offset(rect.left + rect.width * 0.2, rect.center.dy),
        );
        await tester.pump(const Duration(milliseconds: 150));
        expect(seeks, isEmpty);
        await drag.moveTo(Offset(rect.left + rect.width * 0.8, rect.center.dy));
        await tester.pump();
        await drag.up();
        await tester.pumpAndSettle();
        expect(previews, isNotEmpty);
        expect(seeks.length, 1);
        expect(seeks.single, closeTo(160.0, 5.0));

        // 3. Press-hold 150ms + vertical scroll -> ZERO seeks.
        seeks.clear();
        final scroll = await tester.startGesture(
          Offset(rect.left + rect.width * 0.2, rect.center.dy),
        );
        await tester.pump(const Duration(milliseconds: 150));
        await scroll.moveBy(const Offset(0.0, -120.0));
        await tester.pump();
        await scroll.up();
        await tester.pumpAndSettle();
        expect(seeks, isEmpty);

        // 4. Disabling interaction mid-drag resets _isDragging cleanly.
        await tester.pumpWidget(
          buildBar(playing: false, pos: 40.0, onSeek: (_) {}, onSeekPreview: (_) {}),
        );
        final dragRect = tester.getRect(canvasFinder);
        final midDrag = await tester.startGesture(
          Offset(dragRect.left + dragRect.width * 0.2, dragRect.center.dy),
        );
        await midDrag.moveTo(
          Offset(dragRect.left + dragRect.width * 0.85, dragRect.center.dy),
        );
        await tester.pump();
        expect(currentPainter().isDragging, isTrue);
        await tester.pumpWidget(buildBar(playing: false, pos: 40.0));
        expect(currentPainter().isDragging, isFalse);
        expect(currentPainter().progress, closeTo(0.20, 1e-4));
        await midDrag.up();

        // 5. Interactive mini scrubber exposes slider Semantics.
        final semHandle = tester.ensureSemantics();
        try {
          await tester.pumpWidget(
            buildBar(
              playing: false,
              pos: 100.0,
              mini: true,
              interactiveInMini: true,
              label: 'Mini progress',
              onSeek: (_) {},
            ),
          );
          final data = tester
              .getSemantics(find.byType(PixelWaveScrubber))
              .getSemanticsData();
          expect(data.label, contains('Mini progress'));
          expect(data.value, '50%');
          expect(data.flagsCollection.isSlider, isTrue);
        } finally {
          semHandle.dispose();
        }
      },
    );
  });
}
