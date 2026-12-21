import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/desktop/desktop_detail_banner.dart';
import 'package:seaow_music/desktop/desktop_nav_models.dart';
import 'package:seaow_music/desktop/desktop_qa_harness.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/state/player_controller.dart';

import 'desktop_golden_fixtures.dart';

const String _longStressTitle =
    'Symphonie Nocturne pour Piano et Cordes en Re Mineur Op. 48 Mouvement Allegro Vivace Ma Non Troppo Remaster Edition 2026';

void _registerOpaqueCovers(
  FakeCoreTransport transport, {
  required String whitePng,
  String? blackPng,
}) {
  transport.registerHandler('read_offline_cover', (args) {
    final key = (args['coverUrl']?.toString() ?? '').replaceFirst('seao://', '');
    return <String, dynamic>{
      'bytesBase64': key == 'opaque_cover_a' ? whitePng : (blackPng ?? whitePng),
      'mimeType': 'image/png',
    };
  });
}

void main() {
  setUpAll(() async {
    await ensureDesktopGoldenFontsLoaded();
  });

  group('Desktop Real-Pixel Contrast, Zero-Seam & Responsive Stress Matrix', () {
    testWidgets(
      'Real-pixel Sanctuary contrast (>= 4.5:1) & zero vertical seam over opaque #FFFFFF Dark and #000000 Light covers',
      (WidgetTester tester) async {
        final whitePng = encodeSolidCoverPngBase64(255, 255, 255);
        final blackPng = encodeSolidCoverPngBase64(0, 0, 0);

        for (final (
              SeaowThemePreference theme,
              String coverUrl,
              bool isWhite,
            )
            in const <(SeaowThemePreference, String, bool)>[
              (SeaowThemePreference.espresso, 'seao://opaque_cover_a', true),
              (SeaowThemePreference.crema, 'seao://opaque_cover_b', false),
            ]) {
          final harness = await createDesktopTestHarness(
            theme: theme,
            autoLoadQueue: false,
            configureTransport: (transport) {
              _registerOpaqueCovers(transport, whitePng: whitePng, blackPng: blackPng);
              // Empty lyrics so x = 805..808 samples pure Sanctuary backdrop
              // pixels without intersecting centered lyrics glyphs.
              transport.registerHandler('lyrics', (_) => const <String, dynamic>{'synced': false, 'lines': <Object>[]});
            },
          );
          addTearDown(harness.dispose);

          final hostileTrack = qaSeedTracks().first.copyWith(cover: coverUrl);
          await harness.controller.player.loadQueue(
            <TrackItem>[hostileTrack],
            startIndex: 0,
            autoPlay: true,
          );
          await harness.controller.player.pollDesktopOnce();
          harness.controller.player.setDesktopTab(DesktopPlayerTab.lyrics);
          harness.controller.player.setExpandedSanctuary(true);

          await pumpDesktopShell(tester, harness: harness);
          final frame = await captureDesktopFrame(tester);

          // Anti-fallback proof: upper-left focal pixel decoded the hostile cover
          final focal = frame.pixelAt(280, 240);
          if (isWhite) {
            expect(focal.r, greaterThanOrEqualTo(0.85));
          } else {
            expect(focal.r, lessThanOrEqualTo(0.15));
          }

          // Real-pixel contrast checks on rendered Title, Artist & Scrubber timestamps
          for (final label in const <String>[
            'Origami Master',
            'Brandon Fiechter',
            '1:42',
            '3:54',
          ]) {
            final finder = find.text(label);
            expect(finder, findsOneWidget);
            final textWidget = tester.widget<Text>(finder);
            final ink = textWidget.style!.color!;
            final rect = tester.getRect(finder);
            expect(
              frame.minContrastAroundRect(rect, ink),
              greaterThanOrEqualTo(4.5),
              reason: 'Contrast failed for "$label" in ${theme.name}',
            );
          }

          // Zero vertical seam across x = leftStageWidth (806px)
          final seamDelta = frame.maxVerticalSeamDelta(
            805,
            808,
            const <int>[100, 150, 250, 400, 550, 700, 760],
          );
          expect(
            seamDelta,
            lessThan(4.0),
            reason: 'Vertical seam delta too high in ${theme.name}: $seamDelta',
          );
        }
      },
    );

    testWidgets(
      'Real-pixel Detail Banner contrast (>= 4.5:1) & zero ClipRRect over opaque #FFFFFF Dark and #000000 Light covers',
      (WidgetTester tester) async {
        final whitePng = encodeSolidCoverPngBase64(255, 255, 255);
        final blackPng = encodeSolidCoverPngBase64(0, 0, 0);

        for (final (SeaowThemePreference theme, String coverUrl)
            in const <(SeaowThemePreference, String)>[
              (SeaowThemePreference.espresso, 'seao://opaque_cover_a'),
              (SeaowThemePreference.crema, 'seao://opaque_cover_b'),
            ]) {
          final harness = await createDesktopTestHarness(
            theme: theme,
            configureTransport: (transport) {
              _registerOpaqueCovers(transport, whitePng: whitePng, blackPng: blackPng);
              transport.registerHandler('page', (_) {
                return <String, dynamic>{
                  'header': <String, dynamic>{
                    'title': 'Nuit calme',
                    'subtitle': 'Par Aurélien Closson · 24 titres · 1 h 18',
                    'cover': coverUrl,
                    'inLibrary': true,
                  },
                  'tracks': qaSeedTracks()
                      .map((t) => t.toJson())
                      .toList(growable: false),
                  'shelves': const <Object>[],
                };
              });
            },
          );
          addTearDown(harness.dispose);

          await harness.controller.catalog.openCollection(
            id: 'PLqa9x8y7z6w5v',
            kind: 'playlist',
            seedTitle: 'Nuit calme',
            seedSubtitle: 'Par Aurélien Closson · 24 titres · 1 h 18',
            seedCover: coverUrl,
          );
          await pumpDesktopShell(
            tester,
            harness: harness,
            initialEntry: DesktopNavEntry(
              section: DesktopSection.collection,
              targetId: 'PLqa9x8y7z6w5v',
              targetKind: 'playlist',
              seedTitle: 'Nuit calme',
              seedCover: coverUrl,
            ),
          );
          final frame = await captureDesktopFrame(tester);

          final banner = find.byKey(
            const ValueKey<String>('desktop_detail_banner'),
          );
          expect(
            find.descendant(of: banner, matching: find.byType(ClipRRect)),
            findsNothing,
          );

          for (final finder in <Finder>[
            find.descendant(of: banner, matching: find.text('PLAYLIST')),
            find.byKey(const ValueKey<String>('desktop_detail_title')),
            find.descendant(
              of: banner,
              matching: find.text('Par Aurélien Closson · 24 titres · 1 h 18'),
            ),
          ]) {
            expect(finder, findsOneWidget);
            final textWidget = tester.widget<Text>(finder);
            final ink = textWidget.style!.color!;
            final rect = tester.getRect(finder);
            expect(
              frame.minContrastAroundRect(rect, ink),
              greaterThanOrEqualTo(4.5),
              reason:
                  'Detail contrast failed for ${textWidget.data} in ${theme.name}',
            );
          }
        }
      },
    );

    testWidgets(
      'Zero RenderFlex overflow at 860x540 (+ Right Dock overlay + updateReady) and 1.3x text scale with 120-char stress strings across all screens',
      (WidgetTester tester) async {
        final capturedErrors = <FlutterErrorDetails>[];
        final prevOnError = FlutterError.onError;
        FlutterError.onError = (FlutterErrorDetails details) {
          capturedErrors.add(details);
        };
        addTearDown(() => FlutterError.onError = prevOnError);

        final harness = await createDesktopTestHarness(
          configureTransport: (transport) {
            final stressTracks = qaSeedTracks()
                .map(
                  (t) => <String, dynamic>{
                    ...t.toJson(),
                    'title': _longStressTitle,
                    'artist': 'Orchestre Philharmonique International de Lyon',
                    'album': _longStressTitle,
                  },
                )
                .toList(growable: false);
            final stressCol = <String, dynamic>{
              'kind': 'playlist',
              'id': 'PL_stress_01',
              'title': _longStressTitle,
              'subtitle': 'Par Aurélien Closson · 1 506 titres · 48 h 12',
              'cover': 'seao://qa_cover_wave',
            };
            transport.registerHandler('desktop_update_status', (_) {
              return <String, dynamic>{
                'stage': 'ready',
                'availableVersion': '2.4.1',
              };
            });
            transport.registerHandler('home', (_) {
              return <String, dynamic>{
                'tracks': stressTracks,
                'shelves': <Map<String, dynamic>>[
                  <String, dynamic>{
                    'title': 'Sélection longue pour soirée calme',
                    'entries': <Map<String, dynamic>>[
                      stressCol,
                      stressCol,
                      stressCol,
                    ],
                  },
                ],
              };
            });
            transport.registerHandler('browse', (_) {
              return <String, dynamic>{
                'tracks': stressTracks,
                'shelves': <Map<String, dynamic>>[
                  <String, dynamic>{
                    'title': 'Sorties remarquées',
                    'entries': <Map<String, dynamic>>[
                      stressCol,
                      stressCol,
                      stressCol,
                    ],
                  },
                  <String, dynamic>{
                    'title': 'Podcasts du moment',
                    'entries': <Map<String, dynamic>>[
                      <String, dynamic>{
                        'kind': 'podcast',
                        'id': 'POD_stress',
                        'title': _longStressTitle,
                        'subtitle': 'Ép. 99 · Architecture sonore longue · 58 min',
                        'cover': 'seao://qa_cover_mist',
                      },
                      <String, dynamic>{
                        'kind': 'podcast',
                        'id': 'POD_stress_2',
                        'title': _longStressTitle,
                        'subtitle': 'Ép. 100 · Synthèses analogiques · 51 min',
                        'cover': 'seao://qa_cover_rain',
                      },
                    ],
                  },
                ],
              };
            });
            transport.registerHandler('library', (_) {
              return <Map<String, dynamic>>[
                stressCol,
                <String, dynamic>{
                  'kind': 'album',
                  'id': 'MPREb_stress',
                  'title': _longStressTitle,
                  'subtitle': 'Album longue durée',
                  'cover': 'seao://qa_cover_dunes',
                },
                <String, dynamic>{
                  'kind': 'artist',
                  'id': 'UC_stress_artist',
                  'title': _longStressTitle,
                  'subtitle': '2,4 M abonnés',
                  'cover': 'seao://qa_cover_moon',
                },
              ];
            });
            transport.registerHandler('search', (_) {
              return <String, dynamic>{
                'entries': <Map<String, dynamic>>[
                  stressTracks.first,
                  stressCol,
                ],
              };
            });
            transport.registerHandler('page', (args) {
              if (args['kind'] == 'artist') {
                return <String, dynamic>{
                  'header': <String, dynamic>{
                    'title': _longStressTitle,
                    'subtitle': '2,4 M abonnés · Tournée mondiale 2026',
                    'cover': 'seao://qa_cover_moon',
                    'subscribed': false,
                  },
                  'tracks': stressTracks,
                  'shelves': const <Object>[],
                };
              }
              return <String, dynamic>{
                'header': <String, dynamic>{
                  'title': _longStressTitle,
                  'subtitle': 'Par Aurélien Closson · 1 506 titres · 48 h 12',
                  'description': _longStressTitle,
                  'cover': 'seao://qa_cover_wave',
                  'inLibrary': true,
                },
                'tracks': stressTracks,
                'shelves': const <Object>[],
              };
            });
          },
        );
        addTearDown(harness.dispose);

        await harness.controller.updates.refreshStatus();
        await harness.controller.catalog.loadExplore(ExploreSection.featured);
        await harness.controller.catalog.submitSearch('symphonie');
        await harness.controller.catalog.openCollection(
          id: 'PL_stress_01',
          kind: 'playlist',
          seedTitle: _longStressTitle,
        );
        await harness.controller.catalog.openArtist(
          id: 'UC_stress_artist',
          seedName: _longStressTitle,
        );

        final entries = <DesktopNavEntry>[
          const DesktopNavEntry(section: DesktopSection.home),
          const DesktopNavEntry(section: DesktopSection.explore),
          const DesktopNavEntry(
            section: DesktopSection.search,
            searchQuery: 'symphonie',
          ),
          const DesktopNavEntry(section: DesktopSection.library),
          const DesktopNavEntry(
            section: DesktopSection.collection,
            targetId: 'PL_stress_01',
            targetKind: 'playlist',
            seedTitle: _longStressTitle,
          ),
          const DesktopNavEntry(section: DesktopSection.liked),
          const DesktopNavEntry(section: DesktopSection.downloads),
          const DesktopNavEntry(
            section: DesktopSection.artist,
            targetId: 'UC_stress_artist',
            targetKind: 'artist',
            seedTitle: _longStressTitle,
          ),
        ];

        for (final entry in entries) {
          harness.controller.player.setRightDockOpen(
            entry.section == DesktopSection.home ||
                entry.section == DesktopSection.library,
          );
          await pumpDesktopShell(
            tester,
            harness: harness,
            viewport: const Size(860.0, 540.0),
            initialEntry: entry,
            textScaler: const TextScaler.linear(1.3),
          );
          if (entry.section == DesktopSection.home) {
            expect(
              find.byKey(const ValueKey<String>('desktop_right_dock_scrim')),
              findsOneWidget,
            );
          }
          if (entry.section == DesktopSection.library) {
            harness.controller.player.setRightDockOpen(false);
            await pumpBoundedFrames(tester, ticks: 1);
            for (final tab in LibraryTab.values) {
              harness.controller.library.setActiveTab(tab);
              await pumpBoundedFrames(tester, ticks: 1);
            }
          }
        }

        await harness.controller.settings.setLocale(SeaowLocale.en);
        harness.controller.player.setExpandedSanctuary(true);
        await pumpDesktopShell(
          tester,
          harness: harness,
          viewport: const Size(860.0, 540.0),
          textScaler: const TextScaler.linear(1.3),
        );
        harness.controller.player.setExpandedSanctuary(false);
        await pumpDesktopShell(
          tester,
          harness: harness,
          viewport: const Size(1440.0, 900.0),
          initialEntry: const DesktopNavEntry(section: DesktopSection.library),
          textScaler: const TextScaler.linear(1.3),
        );

        expect(
          capturedErrors,
          isEmpty,
          reason: capturedErrors.map((e) => e.exceptionAsString()).join('\n'),
        );
      },
    );

    testWidgets(
      '1440x900 Golden geometry parity: exact PlayerBar rect, 288px detail banner, and side-by-side Right Dock',
      (WidgetTester tester) async {
        final harness = await createDesktopTestHarness();
        addTearDown(harness.dispose);
        await harness.controller.catalog.openCollection(
          id: 'PLqa9x8y7z6w5v',
          kind: 'playlist',
          seedTitle: 'Nuit calme',
          seedSubtitle: 'Par Aurélien Closson · 24 titres · 1 h 18',
          seedCover: 'seao://qa_cover_wave',
        );

        await pumpDesktopShell(
          tester,
          harness: harness,
          viewport: const Size(1440.0, 900.0),
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.collection,
            targetId: 'PLqa9x8y7z6w5v',
            targetKind: 'playlist',
            seedTitle: 'Nuit calme',
            seedCover: 'seao://qa_cover_wave',
          ),
        );

        expect(
          tester.getRect(
            find.byKey(const ValueKey<String>('desktop_player_bar')),
          ),
          const Rect.fromLTRB(12.0, 804.0, 1428.0, 888.0),
        );
        expect(
          tester
              .getSize(
                find.byKey(const ValueKey<String>('desktop_detail_banner')),
              )
              .height,
          288.0,
        );

        harness.controller.player.setRightDockOpen(true);
        await pumpBoundedFrames(tester, ticks: 2);
        expect(
          find.byKey(const ValueKey<String>('desktop_right_dock')),
          findsOneWidget,
        );
        expect(
          find.byKey(const ValueKey<String>('desktop_right_dock_scrim')),
          findsNothing,
        );
      },
    );

    testWidgets(
      'Sanctuary TopBar active remote pill handles 64-char wide-glyph and 120-char device names with zero RenderFlex overflow at 860x540 (1.0x and 1.3x)',
      (WidgetTester tester) async {
        final capturedErrors = <FlutterErrorDetails>[];
        final prevOnError = FlutterError.onError;
        FlutterError.onError = capturedErrors.add;
        addTearDown(() => FlutterError.onError = prevOnError);

        final stressNames = <String>[
          'W' * 64,
          'WORKSTATION-AUDIO-STUDIO-PRINCIPAL-SALON-BUREAU-CHAMBRE-2026-'
                  'WORKSTATION-AUDIO-STUDIO-PRINCIPAL-SALON-BUREAU-CHAMBRE-2026'
              .substring(0, 120),
        ];

        for (final remoteName in stressNames) {
          final remoteDevices = <Map<String, dynamic>>[
            <String, dynamic>{
              'deviceId': 'dev_remote_stress',
              'deviceName': remoteName,
              'platform': 'android',
              'online': true,
            },
          ];
          final harness = await createDesktopTestHarness(
            configureTransport: (transport) {
              transport.registerHandler(
                'connect_devices',
                (_) => <String, dynamic>{'activeDeviceId': 'dev_remote_stress', 'devices': remoteDevices},
              );
              transport.registerHandler('connect_pair_create', (args) {
                return <String, dynamic>{
                  'groupId': 'grp_stress_01',
                  'deviceId': args['deviceId']?.toString() ?? 'dev_local_qa',
                  'deviceToken': 'tok_stress_01',
                  'code': 'K7M4P9',
                  'qrUri': 'seaow://connect/pair?code=K7M4P9&group=grp_stress',
                  'expiresAt': 1900000000,
                  'activeDeviceId': 'dev_remote_stress',
                  'devices': remoteDevices,
                };
              });
            },
          );
          addTearDown(harness.dispose);

          await harness.controller.social.createPairingCode();
          harness.controller.social.stopAllPolling();
          harness.controller.player.setExpandedSanctuary(true);

          for (final scaler in const <TextScaler>[TextScaler.noScaling, TextScaler.linear(1.3)]) {
            await pumpDesktopShell(
              tester,
              harness: harness,
              viewport: const Size(860.0, 540.0),
              textScaler: scaler,
            );
            final pill = find.byKey(const ValueKey<String>('desktop_sanctuary_output_pill'));
            expect(pill, findsOneWidget);
            expect(tester.getSize(pill).width, lessThanOrEqualTo(220.0));
          }
        }
        expect(capturedErrors, isEmpty, reason: capturedErrors.map((e) => e.exceptionAsString()).join('\n'));
      },
    );

    testWidgets(
      'Real-pixel Sanctuary 1.3x 2-line title contrast (>= 4.5:1) & zero vertical seam over opaque #FFFFFF cover at 860x540 and 1440x900',
      (WidgetTester tester) async {
        final whitePng = encodeSolidCoverPngBase64(255, 255, 255);
        final harness = await createDesktopTestHarness(
          theme: SeaowThemePreference.espresso,
          autoLoadQueue: false,
          configureTransport: (transport) {
            _registerOpaqueCovers(transport, whitePng: whitePng);
            transport.registerHandler('lyrics', (_) => const <String, dynamic>{'synced': false, 'lines': <Object>[]});
          },
        );
        addTearDown(harness.dispose);

        final twoLineTrack = qaSeedTracks().first.copyWith(title: _longStressTitle, cover: 'seao://opaque_cover_a');
        await harness.controller.player.loadQueue(<TrackItem>[twoLineTrack], startIndex: 0, autoPlay: true);
        await harness.controller.player.pollDesktopOnce();
        harness.controller.player.setDesktopTab(DesktopPlayerTab.lyrics);
        harness.controller.player.setExpandedSanctuary(true);

        for (final viewport in const <Size>[Size(860.0, 540.0), Size(1440.0, 900.0)]) {
          await pumpDesktopShell(tester, harness: harness, viewport: viewport, textScaler: const TextScaler.linear(1.3));
          final frame = await captureDesktopFrame(tester);

          final focal = viewport.width < 1000.0 ? frame.pixelAt(138, 42) : frame.pixelAt(230, 198);
          expect(focal.r, greaterThanOrEqualTo(0.55), reason: 'Expected decoded bright cover focal pixel at $viewport');

          final titleFinder = find.text(_longStressTitle);
          expect(titleFinder, findsOneWidget);
          final titleRect = tester.getRect(titleFinder);
          expect(titleRect.height, greaterThan(55.0), reason: 'Expected 2-line wrapped title at $viewport 1.3x');
          for (final label in const <String>[_longStressTitle, 'Brandon Fiechter', '1:42', '3:54']) {
            final finder = find.text(label);
            expect(finder, findsOneWidget);
            final ink = tester.widget<Text>(finder).style!.color!;
            expect(
              frame.minContrastAroundRect(tester.getRect(finder), ink),
              greaterThanOrEqualTo(4.5),
              reason: 'Sanctuary 1.3x contrast failed for "$label" at $viewport',
            );
          }

          final seamX = (viewport.width * 0.56).floor();
          final scanYs = viewport.height < 600.0 ? const <int>[100, 260, 460] : const <int>[150, 400, 760];
          expect(
            frame.maxVerticalSeamDelta(seamX - 1, seamX + 2, scanYs),
            lessThan(4.0),
            reason: 'Sanctuary vertical seam too high at $viewport 1.3x',
          );
        }
      },
    );

    testWidgets(
      'Real-pixel Artist Detail overline contrast (>= 4.5:1) at 860x540 1.3x over opaque #FFFFFF cover',
      (WidgetTester tester) async {
        final whitePng = encodeSolidCoverPngBase64(255, 255, 255);
        final harness = await createDesktopTestHarness(
          theme: SeaowThemePreference.espresso,
          configureTransport: (transport) {
            _registerOpaqueCovers(transport, whitePng: whitePng);
            transport.registerHandler('page', (_) {
              return <String, dynamic>{
                'header': <String, dynamic>{
                  'title': 'Brandon Fiechter',
                  'subtitle': '420 k abonnés',
                  'cover': 'seao://opaque_cover_a',
                  'subscribed': true,
                },
                'tracks': qaSeedTracks().map((t) => t.toJson()).toList(growable: false),
                'shelves': const <Object>[],
              };
            });
          },
        );
        addTearDown(harness.dispose);

        await harness.controller.catalog.openArtist(
          id: 'UC_contrast_test',
          seedName: 'Brandon Fiechter',
          seedCover: 'seao://opaque_cover_a',
        );
        await pumpDesktopShell(
          tester,
          harness: harness,
          viewport: const Size(860.0, 540.0),
          initialEntry: const DesktopNavEntry(
            section: DesktopSection.artist,
            targetId: 'UC_contrast_test',
            targetKind: 'artist',
            seedTitle: 'Brandon Fiechter',
            seedCover: 'seao://opaque_cover_a',
          ),
          textScaler: const TextScaler.linear(1.3),
        );
        final frame = await captureDesktopFrame(tester);
        final banner = find.byType(DesktopDetailBanner);
        expect(banner, findsOneWidget);

        for (final label in const <String>['ARTISTE', 'Brandon Fiechter', '420 k abonnés']) {
          final finder = find.descendant(of: banner, matching: find.text(label));
          expect(finder, findsOneWidget);
          final ink = tester.widget<Text>(finder).style!.color!;
          expect(
            frame.minContrastAroundRect(tester.getRect(finder), ink),
            greaterThanOrEqualTo(4.5),
            reason: 'Artist Detail contrast failed for "$label" at 860x540 1.3x',
          );
        }
      },
    );
  });
}
