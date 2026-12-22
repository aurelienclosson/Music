import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/cover_disk_cache.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/widgets/media_card.dart';
import 'package:seaow_music/widgets/seaow_artwork.dart';

void main() {
  // Minimal valid 1x1 opaque PNG (67 bytes).
  final valid1x1Png = Uint8List.fromList(const <int>[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
    0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41,
    0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
    0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
  ]);

  group('Seaow v2.4.9 Imperceptible Cover & Image Pipeline', () {
    tearDown(() {
      SeaowCoverDiskCache.resetForTest();
      PaintingBinding.instance.imageCache.clear();
    });

    test(
      'canonical Google FIFE buckets use edge-cached -l90-rj while preserving =s256-c avatars',
      () {
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/track99=w60-h60-l90-rj',
            targetPx: SeaowArtwork.thumbBucketPx,
          ),
          'https://lh3.googleusercontent.com/track99=w226-h226-l90-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/track99=w60-h60-l90-rj',
            targetPx: SeaowArtwork.cardBucketPx,
          ),
          'https://lh3.googleusercontent.com/track99=w544-h544-l90-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/track99=w60-h60-l90-rj',
            targetPx: SeaowArtwork.heroBucketPx,
          ),
          'https://lh3.googleusercontent.com/track99=w1200-h1200-l90-rj',
        );
        expect(
          SeaowArtwork.upgradeCoverUrlHiRes(
            'https://lh3.googleusercontent.com/a/ACg8ocAvatar=s96-c',
            targetPx: 256,
          ),
          'https://lh3.googleusercontent.com/a/ACg8ocAvatar=s256-c',
        );
      },
    );

    test(
      'cross-resolution reuse and 0ms progressive preview avoid redundant HTTP fetches',
      () {
        final tmpDir = Directory.systemTemp.createTempSync('seaow_v249_reuse_');
        addTearDown(() {
          if (tmpDir.existsSync()) {
            tmpDir.deleteSync(recursive: true);
          }
        });
        const raw = 'https://lh3.googleusercontent.com/album42=w60-h60-l90-rj';
        const url544 =
            'https://lh3.googleusercontent.com/album42=w544-h544-l90-rj';
        const url1200 =
            'https://lh3.googleusercontent.com/album42=w1200-h1200-l90-rj';

        // Simulate a 544px card cover already stored on disk from Home.
        SeaowCoverDiskCache.configure(tmpDir.path);
        final file544 = SeaowCoverDiskCache.fileForUrl(url544)!;
        file544.writeAsBytesSync(valid1x1Png);
        // Re-configure so startup O(1) disk index picks it up cleanly.
        SeaowCoverDiskCache.resetForTest();
        SeaowCoverDiskCache.configure(tmpDir.path);

        expect(SeaowCoverDiskCache.hasCachedUrlSync(url544), isTrue);
        expect(SeaowCoverDiskCache.hasCachedUrlSync(url1200), isFalse);

        // 1. Small track row / mini-player requesting 226px reuses already-cached 544px!
        expect(
          SeaowArtwork.resolveOptimalCachedUrl(
            raw,
            targetPixels: SeaowArtwork.thumbBucketPx,
          ),
          url544,
        );

        // 2. Full-bleed Now Playing / Detail Hero (1200px) gets instant 544px preview!
        expect(
          SeaowArtwork.resolveInstantPreviewUrl(
            raw,
            targetPixels: SeaowArtwork.heroBucketPx,
          ),
          url544,
        );

        // 3. Palette extractor shares the already-cached 544px ImageCache bucket.
        final paletteProvider = SeaowArtwork.resolvePaletteImageProvider(
          coverUrl: raw,
        );
        expect(paletteProvider, isA<ResizeImage>());
        final resized = paletteProvider! as ResizeImage;
        expect(resized.width, SeaowArtwork.cardBucketPx);
        expect(
          (resized.imageProvider as SeaowCachedNetworkImageProvider).url,
          url544,
        );

        // 4. Once 1200px is cached on disk, progressive preview is no longer needed.
        SeaowCoverDiskCache.fileForUrl(url1200)!.writeAsBytesSync(valid1x1Png);
        SeaowCoverDiskCache.resetForTest();
        SeaowCoverDiskCache.configure(tmpDir.path);
        expect(
          SeaowArtwork.resolveInstantPreviewUrl(
            raw,
            targetPixels: SeaowArtwork.heroBucketPx,
          ),
          isNull,
        );
      },
    );

    test(
      'SeaowCachedNetworkImageProvider equality ignores priority so prefetch and visible mounts share ImageCache',
      () {
        const high = SeaowCachedNetworkImageProvider(
          'https://lh3.googleusercontent.com/shared=w544-h544-l90-rj',
          priority: CoverFetchPriority.high,
        );
        const low = SeaowCachedNetworkImageProvider(
          'https://lh3.googleusercontent.com/shared=w544-h544-l90-rj',
          priority: CoverFetchPriority.low,
        );
        expect(high, equals(low));
        expect(high.hashCode, equals(low.hashCode));
      },
    );

    testWidgets(
      'RAM LRU serves SynchronousFuture hits and transient HTTP 503 auto-retries on fresh socket',
      (WidgetTester tester) async {
        final tmpDir = Directory.systemTemp.createTempSync('seaow_v249_net_');
        addTearDown(() {
          if (tmpDir.existsSync()) {
            tmpDir.deleteSync(recursive: true);
          }
        });

        await tester.runAsync(() async {
          final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
          final prevOverrides = HttpOverrides.current;
          HttpOverrides.global = null;
          final HttpClient realClient;
          try {
            realClient = HttpClient()..autoUncompress = false;
          } finally {
            HttpOverrides.global = prevOverrides;
          }
          var attempts = 0;
          try {
            server.listen((HttpRequest req) {
              attempts++;
              if (attempts == 1) {
                req.response.statusCode = HttpStatus.serviceUnavailable;
                unawaited(req.response.close());
                return;
              }
              req.response
                ..statusCode = HttpStatus.ok
                ..headers.contentType = ContentType('image', 'png')
                ..add(valid1x1Png);
              unawaited(req.response.close());
            });

            SeaowCoverDiskCache.configure(tmpDir.path);
            final url = 'http://127.0.0.1:${server.port}/flaky_cover.png';

            // First call fails with 503 on attempt 1, automatically retries on attempt 2 and succeeds!
            final bytes1 = await SeaowCoverDiskCache.loadBytes(
              url,
              httpClient: realClient,
            );
            expect(bytes1, equals(valid1x1Png));
            expect(attempts, 2);
            expect(SeaowCoverDiskCache.hasMemoryBytesSync(url), isTrue);

            // Second call returns a SynchronousFuture directly from RAM with 0 extra HTTP hits!
            final secondFuture = SeaowCoverDiskCache.loadBytes(
              url,
              httpClient: realClient,
            );
            expect(secondFuture, isA<SynchronousFuture<Uint8List>>());
            expect(await secondFuture, equals(valid1x1Png));
            expect(attempts, 2);
          } finally {
            realClient.close(force: true);
            await server.close(force: true);
          }
        });
      },
    );

    testWidgets(
      'SeaowMediaShelf keeps visible head cards at high priority and defers offscreen tail cards to normal',
      (WidgetTester tester) async {
        final captured = <int, CoverFetchPriority>{};
        await tester.pumpWidget(
          MediaQuery(
            data: const MediaQueryData(size: Size(390.0, 844.0)),
            child: MaterialApp(
              theme: buildEspressoDarkTheme(),
              home: Scaffold(
                body: SeaowMediaShelf(
                  title: 'Test Shelf',
                  children: List<Widget>.generate(
                    10,
                    (int index) => Builder(
                      builder: (BuildContext ctx) {
                        captured[index] = SeaowCoverPriorityScope.maybeOf(ctx);
                        return const SizedBox(width: 156.0, height: 156.0);
                      },
                    ),
                  ),
                ),
              ),
            ),
          ),
        );
        await tester.pump();

        expect(captured[0], CoverFetchPriority.high);
        expect(captured[1], CoverFetchPriority.high);
        expect(captured[2], CoverFetchPriority.high);
        expect(captured[3], CoverFetchPriority.high);
        expect(captured[4], CoverFetchPriority.normal);
        expect(captured[9], CoverFetchPriority.normal);
      },
    );
  });
}
