import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/seao_cover_image_provider.dart';
import 'package:seaow_music/core/wire_keys.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/catalog.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/theme/contrast_scrim.dart';
import 'package:seaow_music/theme/seaow_colors.dart';
import 'package:seaow_music/theme/seaow_shapes.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/adaptive_contrast_scrim.dart';
import 'package:seaow_music/widgets/lyrics_panel.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/seaow_artwork.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';
import 'package:seaow_music/widgets/seaow_track_row.dart';

// Valid 1x1 opaque PNG bytes for deterministic hermetic image tests.
final Uint8List _valid1x1Png = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+X2ZcAAAAASUVORK5CYII=',
);

Widget _host(
  Widget child, {
  bool dark = true,
  double textScale = 1.0,
  Size viewport = const Size(412.0, 915.0),
}) {
  return MediaQuery(
    data: MediaQueryData(
      size: viewport,
      textScaler: TextScaler.linear(textScale),
    ),
    child: MaterialApp(
      theme: dark ? buildEspressoDarkTheme() : buildCremaLightTheme(),
      home: Scaffold(body: child),
    ),
  );
}

void main() {
  group('SeaowArtwork (T1-F11-03, T2-F10-04)', () {
    testWidgets('uses GPU ClipRRect/ClipOval, MemoryImage, and safe fallbacks', (
      WidgetTester tester,
    ) async {
      await tester.pumpWidget(
        _host(
          Center(
            child: SeaowArtwork(
              imageProvider: MemoryImage(_valid1x1Png),
              size: 80.0,
              borderRadius: SeaowShapes.lg,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();

      final clipRRect = tester.widget<ClipRRect>(find.byType(ClipRRect));
      expect(clipRRect.borderRadius, BorderRadius.circular(SeaowShapes.lg));
      expect(clipRRect.clipBehavior, Clip.antiAlias);
      expect(find.byType(Image), findsOneWidget);

      await tester.pumpWidget(
        _host(
          const Center(
            child: SeaowArtwork(
              coverUrl: 'http://insecure.example/cover.jpg',
              size: 80.0,
              circular: true,
            ),
          ),
        ),
      );
      expect(find.byType(ClipOval), findsOneWidget);
      expect(find.byType(ClipRRect), findsNothing);
      expect(find.byType(Image), findsNothing);
      expect(find.byKey(SeaowArtwork.fallbackSwatchKey), findsOneWidget);

      // Corrupt offline base64 cover falls back cleanly to swatch with no error.
      await tester.pumpWidget(
        _host(
          Center(
            child: SeaowArtwork(
              coverUrl: '${WireKeys.seaoScheme}badcover1234',
              offlineCoverLoader: (String _) async => const OfflineCoverBytes(
                bytesBase64: '!!!corrupt_base64!!!',
                mimeType: 'image/png',
              ),
              size: 64.0,
            ),
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.byKey(SeaowArtwork.fallbackSwatchKey), findsOneWidget);
      expect(
        SeaowArtwork.resolveImageProvider(
          coverUrl: '${WireKeys.seaoScheme}abc12345',
          offlineCoverLoader: (String _) async =>
              const OfflineCoverBytes(bytesBase64: '', mimeType: 'image/png'),
        ),
        isA<SeaoCoverImageProvider>(),
      );
    });
  });

  group('SeaowTrackRow (T1-F11-04, T2-F08-05, T3-07)', () {
    const sampleTrack = TrackItem(
      id: 'trk_1',
      title: 'Midnight\u{202F}Coffee',
      artist: 'Riyu',
      album: '1\u{202F}506 Nights',
      durationSeconds: 225,
      isLiked: true,
      isOffline: true,
    );

    testWidgets('renders strictly ONE secondaryContainer highlight and uniform actions', (
      WidgetTester tester,
    ) async {
      var tapped = 0;
      var liked = 0;
      var playlist = 0;
      var overflow = 0;

      await tester.pumpWidget(
        _host(
          Padding(
            padding: const EdgeInsets.all(8.0),
            child: SeaowTrackRow(
              track: sampleTrack,
              mode: SeaowTrackRowMode.mobile,
              isCurrent: true,
              isPlaying: false,
              isInPlaylist: true,
              strings: SeaowStrings.of(SeaowLocale.fr),
              onTap: () => tapped++,
              onToggleLike: () => liked++,
              onAddToPlaylist: () => playlist++,
              onOpenOverflow: () => overflow++,
            ),
          ),
          dark: true,
          textScale: 1.3,
          viewport: const Size(360.0, 640.0),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      // Strictly ONE Material carries secondaryContainer highlight!
      final highlightedMaterials = tester
          .widgetList<Material>(find.byType(Material))
          .where(
            (Material m) =>
                m.color?.toARGB32() ==
                SeaowDarkColors.secondaryContainer.toARGB32(),
          )
          .toList();
      expect(highlightedMaterials.length, 1);
      expect(highlightedMaterials.first.borderRadius, SeaowShapes.lgRadius);

      expect(find.byKey(SeaowTrackRow.equalizerKey), findsOneWidget);
      expect(find.byKey(SeaowTrackRow.offlineBadgeKey), findsOneWidget);
      expect(find.text('Midnight Coffee'), findsOneWidget);
      expect(find.text('Riyu \u{00B7} 1 506 Nights'), findsOneWidget);

      for (final btnKey in const <Key>[
        SeaowTrackRow.likeButtonKey,
        SeaowTrackRow.playlistButtonKey,
        SeaowTrackRow.overflowButtonKey,
      ]) {
        final sz = tester.getSize(find.byKey(btnKey));
        expect(sz.width, greaterThanOrEqualTo(40.0));
        expect(sz.height, greaterThanOrEqualTo(40.0));
      }

      await tester.tap(find.byKey(SeaowTrackRow.likeButtonKey));
      await tester.tap(find.byKey(SeaowTrackRow.playlistButtonKey));
      await tester.tap(find.byKey(SeaowTrackRow.overflowButtonKey));
      await tester.tap(find.text('Midnight Coffee'));
      expect(liked, 1);
      expect(playlist, 1);
      expect(overflow, 1);
      expect(tapped, 1);

      // Desktop table mode + Crema Light theme verification.
      await tester.pumpWidget(
        _host(
          Padding(
            padding: const EdgeInsets.all(8.0),
            child: SeaowTrackRow(
              track: sampleTrack,
              mode: SeaowTrackRowMode.desktopTable,
              isCurrent: true,
              isPlaying: true,
              rankNumber: 1,
              showAlbumColumn: true,
              showDuration: true,
              strings: SeaowStrings.of(SeaowLocale.en),
            ),
          ),
          dark: false,
          viewport: const Size(900.0, 400.0),
        ),
      );
      await tester.pump(const Duration(milliseconds: 260));
      final lightHighlights = tester
          .widgetList<Material>(find.byType(Material))
          .where(
            (Material m) =>
                m.color?.toARGB32() ==
                SeaowLightColors.secondaryContainer.toARGB32(),
          )
          .toList();
      expect(lightHighlights.length, 1);
      expect(lightHighlights.first.borderRadius, SeaowShapes.mdRadius);
      expect(find.text('3:45'), findsOneWidget);
      await tester.pumpWidget(_host(const SizedBox.shrink()));
    });
  });

  group('SeaowMediaCard & SeaowMediaShelf (T1-F11-03, T2-F11-05)', () {
    testWidgets('hides quick play at rest, reveals frosted button on hover/press', (
      WidgetTester tester,
    ) async {
      var cardTaps = 0;
      var quickPlays = 0;

      await tester.pumpWidget(
        _host(
          Center(
            child: SeaowMediaCard(
              title: 'Riyu\u{202F}Mix',
              subtitle: '1\u{202F}506 titres',
              width: 168.0,
              isOffline: true,
              onTap: () => cardTaps++,
              onQuickPlay: () => quickPlays++,
            ),
          ),
        ),
      );

      // Resting state: ZERO Play circle in widget tree!
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);
      expect(
        find.byWidgetPredicate(
          (Widget w) => w is SeaowIcon && w.glyph == SeaowIcons.play,
        ),
        findsNothing,
      );
      expect(find.byKey(SeaowMediaCard.offlineBadgeKey), findsOneWidget);
      expect(find.text('Riyu Mix'), findsOneWidget);
      expect(find.text('1 506 titres'), findsOneWidget);

      // Desktop hover reveals discreet frosted circular Play button.
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      addTearDown(mouse.removePointer);
      await mouse.addPointer(location: Offset.zero);
      await tester.pump();
      await mouse.moveTo(tester.getCenter(find.byType(SeaowMediaCard)));
      await tester.pump();
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsOneWidget);

      // Verify frosted dark styling (NOT solid orange #F2B880!).
      final frostedBox = tester.widget<DecoratedBox>(
        find.descendant(
          of: find.byKey(SeaowMediaCard.quickPlayButtonKey),
          matching: find.byType(DecoratedBox),
        ),
      );
      final deco = frostedBox.decoration as BoxDecoration;
      expect(deco.shape, BoxShape.circle);
      expect(
        deco.color?.toARGB32(),
        isNot(SeaowDarkColors.primary.toARGB32()),
      );

      // Clicking quick-play fires onQuickPlay without triggering card onTap.
      await tester.tap(find.byKey(SeaowMediaCard.quickPlayButtonKey));
      await tester.pump();
      expect(quickPlays, 1);
      expect(cardTaps, 0);

      // Exiting hover hides button back to findsNothing.
      await mouse.moveTo(const Offset(5.0, 5.0));
      await tester.pump();
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);

      // Touch press reveals during press and hides on release.
      final touch = await tester.startGesture(
        tester.getCenter(find.byType(SeaowMediaCard)),
      );
      await tester.pump();
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsOneWidget);
      await touch.up();
      await tester.pump();
      expect(find.byKey(SeaowMediaCard.quickPlayButtonKey), findsNothing);
    });

    testWidgets('SeaowMediaShelf omits horizontal scrollbars and avoids 1.3x overflow', (
      WidgetTester tester,
    ) async {
      await tester.pumpWidget(
        _host(
          SeaowMediaShelf(
            title: 'Pour vous',
            children: List<Widget>.generate(
              6,
              (int i) => SeaowMediaCard(
                title: 'Album $i with a moderately long title',
                subtitle: 'Artist $i',
                width: 156.0,
                isArtist: i == 1,
                onTap: () {},
                onQuickPlay: () {},
              ),
            ),
          ),
          textScale: 1.3,
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.byType(Scrollbar), findsNothing);
      expect(find.byType(RawScrollbar), findsNothing);
      expect(find.byType(ClipOval), findsOneWidget);
    });
  });

  group('LyricsPanel (T1-F11-05, T2-F11-03, T3-07, T3-08)', () {
    test('normalizeLyricDisplayLine maps empty and instrumental tokens to dots', () {
      for (final token in const <String>[
        '',
        '   ',
        '\u{202F}\u{00A0}',
        '♪',
        '♫',
        '♪ ♫',
        '...',
        '…',
        '*',
        '***',
      ]) {
        expect(isInstrumentalLyricLine(token), isTrue);
        expect(normalizeLyricDisplayLine(token), '\u{2022} \u{2022} \u{2022}');
      }
      expect(normalizeLyricDisplayLine('Break\u{202F}free'), 'Break free');
      expect(normalizeLyricDisplayLine('Wait...'), 'Wait...');
    });

    testWidgets('renders centered edge-faded lyrics, WCAG contrast, tap seek, and auto-scroll', (
      WidgetTester tester,
    ) async {
      final lines = List<LyricLine>.generate(
        26,
        (int i) => LyricLine(
          text: i == 1 ? '♪' : 'Lyric line number $i',
          startMs: i * 5000,
        ),
      );
      final data = LyricsData(lines: lines, synced: true);
      final controller = ScrollController();
      addTearDown(controller.dispose);
      double? soughtTo;

      await tester.pumpWidget(
        _host(
          SizedBox(
            height: 360.0,
            child: LyricsPanel(
              lyrics: data,
              positionSeconds: 0.0,
              strings: SeaowStrings.of(SeaowLocale.fr),
              scrollController: controller,
              onSeekLine: (double s) => soughtTo = s,
            ),
          ),
          dark: true,
        ),
      );
      await tester.pumpAndSettle();

      expect(find.byKey(LyricsPanel.shaderMaskKey), findsOneWidget);
      final mask = tester.widget<ShaderMask>(
        find.byKey(LyricsPanel.shaderMaskKey),
      );
      expect(mask.blendMode, BlendMode.dstIn);
      expect(find.byType(Scrollbar), findsNothing);
      expect(find.byType(RawScrollbar), findsNothing);
      expect(find.text('\u{2022} \u{2022} \u{2022}'), findsOneWidget);

      // Verify centered text alignment and live rendered WCAG AA contrast.
      final firstText = tester.widget<Text>(find.text('Lyric line number 0'));
      expect(firstText.textAlign, TextAlign.center);
      final inactiveStyle = tester.widget<AnimatedDefaultTextStyle>(
        find.descendant(
          of: find.byType(LyricsPanel),
          matching: find.ancestor(
            of: find.text('Lyric line number 2'),
            matching: find.byType(AnimatedDefaultTextStyle),
          ),
        ),
      );
      final renderedDarkInactive = inactiveStyle.style.color!;
      expect(
        contrastRatio(
          compositeOver(
            renderedDarkInactive,
            renderedDarkInactive.a,
            SeaowDarkColors.surface,
          ),
          SeaowDarkColors.surface,
        ),
        greaterThanOrEqualTo(wcagAaBodyMin),
      );

      // Tap synced line seeks to exact startMs / 1000.
      await tester.tap(find.text('Lyric line number 2'));
      expect(soughtTo, 10.0);

      // Advance position -> auto-scrolls deeper into lyrics cleanly.
      await tester.pumpWidget(
        _host(
          SizedBox(
            height: 360.0,
            child: LyricsPanel(
              lyrics: data,
              positionSeconds: 95.0,
              strings: SeaowStrings.of(SeaowLocale.fr),
              scrollController: controller,
              onSeekLine: (double s) => soughtTo = s,
            ),
          ),
          dark: true,
        ),
      );
      await tester.pumpAndSettle();
      expect(controller.offset, greaterThan(0.0));

      // Verify graceful loading, noTrack, empty, and unsynced states.
      final stringsEn = SeaowStrings.of(SeaowLocale.en);
      await tester.pumpWidget(
        _host(
          LyricsPanel(
            lyrics: const LyricsData(),
            positionSeconds: 0.0,
            strings: stringsEn,
            loading: true,
          ),
        ),
      );
      expect(find.text(stringsEn.lyricsLoading), findsOneWidget);

      await tester.pumpWidget(
        _host(
          LyricsPanel(
            lyrics: const LyricsData(),
            positionSeconds: 0.0,
            strings: stringsEn,
            hasTrack: false,
          ),
        ),
      );
      expect(find.text(stringsEn.lyricsEmptyPrompt), findsOneWidget);

      await tester.pumpWidget(
        _host(
          LyricsPanel(
            lyrics: const LyricsData(),
            positionSeconds: 0.0,
            strings: stringsEn,
          ),
        ),
      );
      expect(find.text(stringsEn.lyricsNone), findsOneWidget);
    });
  });

  group('AdaptiveContrastScrim (T2-F08-04)', () {
    testWidgets('guarantees >= 4.5:1 contrast over pure #FFFFFF in Dark & Light', (
      WidgetTester tester,
    ) async {
      final darkAuto = AdaptiveContrastScrim.resolveMetrics(
        isDarkTheme: true,
        coverSampleColor: Colors.white,
      );
      final darkLightInk = AdaptiveContrastScrim.resolveMetrics(
        isDarkTheme: true,
        coverSampleColor: Colors.white,
        foregroundTextColor: SeaowDarkColors.onSurface,
      );
      final lightAuto = AdaptiveContrastScrim.resolveMetrics(
        isDarkTheme: false,
        coverSampleColor: Colors.white,
      );

      expect(darkAuto.effectiveContrast, greaterThanOrEqualTo(wcagAaBodyMin));
      expect(
        darkLightInk.effectiveContrast,
        greaterThanOrEqualTo(wcagAaBodyMin),
      );
      expect(lightAuto.effectiveContrast, greaterThanOrEqualTo(wcagAaBodyMin));

      await tester.pumpWidget(
        _host(
          SizedBox(
            width: 360.0,
            height: 240.0,
            child: AdaptiveContrastScrim(
              background: const ColoredBox(color: Colors.white),
              coverSampleColor: Colors.white,
              foregroundTextColor: SeaowDarkColors.onSurface,
              dissolve: ScrimDissolveDirection.bottomAndRight,
              includeTopVeil: true,
              borderRadius: SeaowShapes.xlRadius,
              builder: (BuildContext _, AdaptiveScrimMetrics metrics) {
                return Center(
                  child: Text('Readable', style: TextStyle(color: metrics.bodyInk)),
                );
              },
            ),
          ),
        ),
      );
      expect(find.byKey(AdaptiveContrastScrim.dissolveMaskKey), findsOneWidget);
      expect(find.byKey(AdaptiveContrastScrim.scrimOverlayKey), findsOneWidget);
      expect(find.byKey(AdaptiveContrastScrim.topVeilKey), findsOneWidget);
      expect(find.text('Readable'), findsOneWidget);

      final scrimDeco =
          tester
                  .widget<DecoratedBox>(
                    find.byKey(AdaptiveContrastScrim.scrimOverlayKey),
                  )
                  .decoration
              as BoxDecoration;
      final scrimGrad = scrimDeco.gradient! as LinearGradient;
      for (final stopColor in scrimGrad.colors) {
        final effectiveBg = compositeOver(stopColor, stopColor.a, Colors.white);
        expect(
          contrastRatio(darkLightInk.bodyInk, effectiveBg),
          greaterThanOrEqualTo(wcagAaBodyMin),
        );
      }

      final topVeilDeco =
          tester
                  .widget<DecoratedBox>(
                    find.byKey(AdaptiveContrastScrim.topVeilKey),
                  )
                  .decoration
              as BoxDecoration;
      final topVeilColor = (topVeilDeco.gradient! as LinearGradient).colors.first;
      expect(
        contrastRatio(
          darkLightInk.bodyInk,
          compositeOver(topVeilColor, topVeilColor.a, Colors.white),
        ),
        greaterThanOrEqualTo(wcagAaBodyMin),
      );
    });
  });
}
