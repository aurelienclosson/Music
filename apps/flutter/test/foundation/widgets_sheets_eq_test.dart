import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/eq_controls.dart';
import 'package:seaow_music/widgets/playlist_picker_sheet.dart';
import 'package:seaow_music/widgets/seaow_icons.dart';

void main() {
  group('PlaylistPickerSheet', () {
    testWidgets(
      'handles checklist, badges, inline creator, states, and 1.3x scale',
      (WidgetTester tester) async {
        final strings = SeaowStrings.of(SeaowLocale.fr);
        PlaylistChoice? toggled;
        String? created;
        var closed = false;

        Widget buildSheet({
          required List<PlaylistChoice> choices,
          bool loading = false,
          String? mutatingId,
          String? error,
          bool isDialog = false,
          Size size = const Size(412.0, 915.0),
        }) {
          return MediaQuery(
            data: MediaQueryData(
              size: size,
              textScaler: const TextScaler.linear(1.3),
            ),
            child: MaterialApp(
              theme: buildEspressoDarkTheme(),
              home: Scaffold(
                body: Center(
                  child: PlaylistPickerSheet(
                    strings: strings,
                    trackTitle: 'Night\u{202F}Drive',
                    trackArtist: 'Riyu',
                    choices: choices,
                    loading: loading,
                    mutatingPlaylistId: mutatingId,
                    errorMessage: error,
                    isDialog: isDialog,
                    onToggleChoice: (PlaylistChoice c) => toggled = c,
                    onCreatePlaylistAndAdd: (String t) => created = t,
                    onClose: () => closed = true,
                  ),
                ),
              ),
            ),
          );
        }

        // None selected -> menuAddPlaylist header.
        await tester.pumpWidget(
          buildSheet(
            choices: const <PlaylistChoice>[
              PlaylistChoice(id: 'p1', title: 'Chill', contains: false),
              PlaylistChoice(id: 'p2', title: 'Focus', contains: false),
            ],
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.text(strings.menuAddPlaylist), findsOneWidget);
        expect(find.text('Night Drive \u{00B7} Riyu'), findsOneWidget);

        await tester.tap(
          find.byKey(const ValueKey<String>('playlist_choice_p1')),
        );
        expect(toggled?.id, 'p1');

        // Inline creator rejects whitespace and submits trimmed title.
        await tester.tap(find.byKey(PlaylistPickerSheet.newToggleButtonKey));
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(PlaylistPickerSheet.newInputKey),
          '   ',
        );
        await tester.pump();
        expect(
          tester
              .widget<FilledButton>(
                find.byKey(PlaylistPickerSheet.createCtaKey),
              )
              .onPressed,
          isNull,
        );
        await tester.enterText(
          find.byKey(PlaylistPickerSheet.newInputKey),
          'Roadtrip',
        );
        await tester.pump();
        await tester.tap(find.byKey(PlaylistPickerSheet.createCtaKey));
        await tester.pumpAndSettle();
        expect(created, 'Roadtrip');

        // Membership present -> menuManagePlaylists + playlistDone icon, Dialog mode.
        await tester.pumpWidget(
          buildSheet(
            choices: const <PlaylistChoice>[
              PlaylistChoice(id: 'p1', title: 'Chill', contains: true),
              PlaylistChoice(id: 'p2', title: 'Focus', contains: false),
            ],
            mutatingId: 'p2',
            isDialog: true,
            size: const Size(1440.0, 900.0),
          ),
        );
        await tester.pump();
        expect(tester.takeException(), isNull);
        expect(find.text(strings.menuManagePlaylists), findsOneWidget);
        expect(
          find.byWidgetPredicate(
            (Widget w) => w is SeaowIcon && w.glyph == SeaowIcons.playlistDone,
          ),
          findsOneWidget,
        );
        await tester.tap(find.byKey(PlaylistPickerSheet.closeButtonKey));
        expect(closed, isTrue);

        // Loading, empty, and error states.
        await tester.pumpWidget(
          buildSheet(choices: const <PlaylistChoice>[], loading: true),
        );
        expect(find.text(strings.pickerLoading), findsOneWidget);
        await tester.pumpWidget(
          buildSheet(choices: const <PlaylistChoice>[], error: 'Network'),
        );
        expect(find.text('Network'), findsOneWidget);
        await tester.pumpWidget(buildSheet(choices: const <PlaylistChoice>[]));
        expect(find.text(strings.pickerEmpty), findsOneWidget);
      },
    );

    testWidgets(
      'suppresses scrollbars standalone on Desktop and disables Create CTA for invisible Unicode',
      (WidgetTester tester) async {
        tester.view.physicalSize = const Size(320.0, 600.0);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);

        final strings = SeaowStrings.of(SeaowLocale.en);
        await tester.pumpWidget(
          MaterialApp(
            theme: buildEspressoDarkTheme().copyWith(
              platform: TargetPlatform.linux,
            ),
            builder: (BuildContext context, Widget? inner) => MediaQuery(
              data: MediaQuery.of(context)
                  .copyWith(textScaler: const TextScaler.linear(1.3)),
              child: inner ?? const SizedBox.shrink(),
            ),
            home: Scaffold(
              body: PlaylistPickerSheet(
                strings: strings,
                trackTitle: 'Track',
                initiallyShowCreateInput: true,
                choices: const <PlaylistChoice>[
                  PlaylistChoice(id: 'p1', title: 'Chill', contains: false),
                ],
                onToggleChoice: (_) {},
                onCreatePlaylistAndAdd: (_) {},
                onClose: () {},
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byType(Scrollbar), findsNothing);
        expect(find.byType(RawScrollbar), findsNothing);

        await tester.enterText(
          find.byKey(PlaylistPickerSheet.newInputKey),
          '\u{202F}\u{200B}\u{FEFF}',
        );
        await tester.pump();
        expect(
          tester
              .widget<FilledButton>(
                find.byKey(PlaylistPickerSheet.createCtaKey),
              )
              .onPressed,
          isNull,
        );
      },
    );
  });

  group('EqControls', () {
    testWidgets(
      'drives quality, toggles, crossfade slider, presets, collapsible 10 bands, and 1.3x scale',
      (WidgetTester tester) async {
        final strings = SeaowStrings.of(SeaowLocale.fr);
        var audio = AudioSettings(
          crossfade: false,
          quality: StreamQuality.high,
        );
        var activePreset = EqPresetId.flat;
        var resetCount = 0;
        int? lastBandIdx;
        double? lastBandGain;

        Widget buildEq({required double width, bool collapsible = true}) {
          return MediaQuery(
            data: MediaQueryData(
              size: Size(width, 900.0),
              textScaler: const TextScaler.linear(1.3),
            ),
            child: MaterialApp(
              theme: buildEspressoDarkTheme(),
              home: Scaffold(
                body: SingleChildScrollView(
                  padding: const EdgeInsets.all(16.0),
                  child: EqControls(
                    strings: strings,
                    audio: audio,
                    activePreset: activePreset,
                    collapsible: collapsible,
                    initiallyExpanded: !collapsible,
                    onQualityChanged: (StreamQuality q) =>
                        audio = audio.copyWith(quality: q),
                    onNormalizeChanged: (bool v) =>
                        audio = audio.copyWith(normalize: v),
                    onCrossfadeChanged: (bool v) =>
                        audio = audio.copyWith(crossfade: v),
                    onCrossfadeSecondsChanged: (int s) =>
                        audio = audio.copyWith(crossfadeSeconds: s),
                    onPresetSelected: (EqPresetId p) => activePreset = p,
                    onBandChanged: (int idx, double gain) {
                      lastBandIdx = idx;
                      lastBandGain = gain;
                    },
                    onResetEq: () => resetCount++,
                  ),
                ),
              ),
            ),
          );
        }

        await tester.pumpWidget(buildEq(width: 360.0, collapsible: true));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byKey(EqControls.crossfadeSliderKey), findsNothing);
        expect(find.byKey(const ValueKey<String>('eq_band_0')), findsNothing);

        await tester.tap(find.text(strings.qualityLow));
        expect(audio.quality, StreamQuality.low);

        await tester.tap(find.byKey(EqControls.normalizeSwitchKey));
        expect(audio.normalize, isFalse);

        await tester.tap(find.byKey(EqControls.crossfadeSwitchKey));
        expect(audio.crossfade, isTrue);

        await tester.tap(find.byKey(const ValueKey<String>('eq_preset_bass')));
        expect(activePreset, EqPresetId.bass);

        await tester.tap(find.byKey(EqControls.resetButtonKey));
        expect(resetCount, 1);

        await tester.pumpWidget(buildEq(width: 360.0, collapsible: true));
        await tester.pumpAndSettle();
        expect(find.byKey(EqControls.crossfadeSliderKey), findsOneWidget);
        expect(find.text('4 s'), findsOneWidget);

        await tester.tap(find.byKey(EqControls.expandToggleKey));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        for (var i = 0; i < 10; i++) {
          expect(find.byKey(ValueKey<String>('eq_band_$i')), findsOneWidget);
        }
        expect(find.text('31'), findsOneWidget);
        expect(find.text('16k'), findsOneWidget);
        expect(find.text(strings.eqBass), findsOneWidget);
        expect(find.text(strings.eqMid), findsOneWidget);
        expect(find.text(strings.eqTreble), findsAtLeastNWidgets(1));

        await tester.drag(
          find.byKey(const ValueKey<String>('eq_band_0')),
          const Offset(40.0, 0.0),
        );
        expect(lastBandIdx, 0);
        expect(lastBandGain, isNotNull);

        // Wide Desktop layout at 1.3x text scale renders with zero overflow.
        await tester.pumpWidget(buildEq(width: 560.0, collapsible: false));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'renders vertical RotatedBox sliders at 560dp/1.0x and guards non-finite EQ gains',
      (WidgetTester tester) async {
        tester.view.physicalSize = const Size(560.0, 900.0);
        tester.view.devicePixelRatio = 1.0;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);

        final strings = SeaowStrings.of(SeaowLocale.en);
        int? changedIdx;
        double? changedGain;
        final hostileAudio = AudioSettings(
          bandsDb: const <double>[
            double.nan,
            double.infinity,
            double.negativeInfinity,
            3.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
          ],
        );

        await tester.pumpWidget(
          MaterialApp(
            theme: buildEspressoDarkTheme(),
            home: Scaffold(
              body: SingleChildScrollView(
                padding: const EdgeInsets.all(16.0),
                child: EqControls(
                  strings: strings,
                  audio: hostileAudio,
                  activePreset: EqPresetId.custom,
                  collapsible: false,
                  onQualityChanged: (_) {},
                  onNormalizeChanged: (_) {},
                  onCrossfadeChanged: (_) {},
                  onCrossfadeSecondsChanged: (_) {},
                  onPresetSelected: (_) {},
                  onBandChanged: (int i, double g) {
                    changedIdx = i;
                    changedGain = g;
                  },
                  onResetEq: () {},
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byType(RotatedBox), findsNWidgets(AudioSettings.bandCount));

        await tester.drag(
          find.byKey(const ValueKey<String>('eq_band_3')),
          const Offset(0.0, -30.0),
        );
        expect(changedIdx, 3);
        expect(changedGain, isNotNull);

        // Also guard non-finite bands in narrow horizontal layout.
        tester.view.physicalSize = const Size(320.0, 900.0);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expect(find.byType(RotatedBox), findsNothing);
      },
    );
  });
}
