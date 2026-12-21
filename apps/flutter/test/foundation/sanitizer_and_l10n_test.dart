import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/protocol_constants.dart';
import 'package:seaow_music/core/seaow_core_exception.dart';
import 'package:seaow_music/core/text_sanitizer.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/l10n/strings_en.dart';
import 'package:seaow_music/l10n/strings_fr.dart';

void main() {
  group('Unicode whitespace sanitizer and raw collection ID guard', () {
    test('Replaces NNBSP, NBSP, thin/hair/figure spaces and strips ZWSP/BOM', () {
      expect(
        sanitizeDisplayText('Riyu \u{2022} 1\u{202F}506 titres'),
        'Riyu \u{2022} 1 506 titres',
      );
      expect(
        sanitizeDisplayText('100\u{00A0}titres \u{00B7} 6\u{00A0}heures'),
        '100 titres \u{00B7} 6 heures',
      );
      expect(
        sanitizeDisplayText(
          'A\u{2002}B\u{2003}C\u{2004}D\u{2005}E\u{2006}F\u{2007}G\u{2008}H\u{2009}I\u{200A}J',
        ),
        'A B C D E F G H I J',
      );
      expect(
        sanitizeDisplayText('\u{FEFF}Zero\u{200B}Width\u{200C}Join\u{200D}Test'),
        'ZeroWidthJoinTest',
      );
    });

    test('Handles empty/whitespace-only and preserves accents, emoji, CJK, Arabic', () {
      expect(sanitizeDisplayText(''), '');
      expect(sanitizeDisplayText('\u{202F}\u{00A0}\u{200B}'), '  ');
      const multilingual =
          'Été à Paris \u{2019} \u{1F3B5} 東京ナイト 서울밤 أغنية جميلة';
      expect(sanitizeDisplayText(multilingual), multilingual);
      expect(sanitizeNullableDisplayText(null), isNull);
    });

    test('isRawCollectionId detects raw IDs without false positives on real titles', () {
      expect(stripVlPrefix('VLVLPLCsHQTaZQCjA'), 'PLCsHQTaZQCjA');

      // Positive raw ID detections
      for (final rawId in <String>[
        '',
        '   ',
        'PLCsHQTaZQCjA',
        'VLPLCsHQTaZQCjA',
        'VLVLPLCsHQTaZQCjA',
        'OLAK5uy_1234567890abcdef',
        'RDAMVMdQw4w9WgXcQ',
        'MPREb_1234567890',
        'MPSP1234567890',
      ]) {
        expect(isRawCollectionId(rawId), isTrue, reason: 'Expected raw: $rawId');
      }
      expect(isRawCollectionId('LM', targetId: 'VLLM'), isTrue);

      // Legitimate human titles MUST NOT be misclassified as raw IDs
      for (final humanTitle in <String>[
        'PLANET HER',
        'PLASTIC BEACH',
        'PLayer One',
        'PLAYLIST 2026',
        'RDV au soleil',
        'LL Cool J Hits',
        'OLAK Summer Vibes',
        'MPSP Fan Show',
        'Liked Songs',
      ]) {
        expect(
          isRawCollectionId(humanTitle),
          isFalse,
          reason: 'False positive on human title: $humanTitle',
        );
      }

      expect(
        resolveSafeCollectionTitle(
          headerTitle: 'PLCsHQTaZQCjA',
          knownTitle: 'Mes favoris 2026',
          kind: 'playlist',
          targetId: 'PLCsHQTaZQCjA',
          fallbackPlaylist: 'Playlist',
          fallbackAlbum: 'Album',
          fallbackPodcast: 'Podcast',
        ),
        'Mes favoris 2026',
      );
      expect(
        resolveSafeCollectionTitle(
          headerTitle: 'PLCsHQTaZQCjA',
          knownTitle: null,
          kind: 'playlist',
          targetId: 'PLCsHQTaZQCjA',
          fallbackPlaylist: 'Playlist',
          fallbackAlbum: 'Album',
          fallbackPodcast: 'Podcast',
        ),
        'Playlist',
      );
    });
  });

  group('Zero-jargon FR/EN localization catalog and brand restraint', () {
    test('FR and EN have 100% key parity and zero empty values', () {
      final frMap = seaowStringsFr.toMap();
      final enMap = seaowStringsEn.toMap();

      expect(frMap.keys.toSet(), equals(enMap.keys.toSet()));
      expect(frMap.length, greaterThan(150));

      for (final entry in frMap.entries) {
        expect(entry.value.trim(), isNotEmpty, reason: 'Empty FR: ${entry.key}');
      }
      for (final entry in enMap.entries) {
        expect(entry.value.trim(), isNotEmpty, reason: 'Empty EN: ${entry.key}');
      }

      // Verify English key spots are genuinely translated (not French remnants)
      expect(seaowStringsEn.navHome, 'Home');
      expect(seaowStringsEn.navLibrary, 'Library');
      expect(seaowStringsEn.tabLyrics, 'Lyrics');
      expect(seaowStringsEn.tabQueue, 'Queue');
      expect(seaowStringsEn.sleepTimerTitle, 'Sleep Timer');
      expect(seaowStringsEn.settingsTitle, 'Settings');
    });

    test('Unsupported locale codes default cleanly to French', () {
      expect(SeaowLocale.parse(null), SeaowLocale.fr);
      expect(SeaowLocale.parse(''), SeaowLocale.fr);
      expect(SeaowLocale.parse('de'), SeaowLocale.fr);
      expect(SeaowLocale.parse('es-ES'), SeaowLocale.fr);
      expect(SeaowLocale.parse('fr-FR'), SeaowLocale.fr);
      expect(SeaowLocale.parse('en'), SeaowLocale.en);
      expect(SeaowLocale.parse('en-US'), SeaowLocale.en);
      expect(SeaowStrings.forCode('de').locale, SeaowLocale.fr);
      expect(SeaowStrings.forCode('en_GB').locale, SeaowLocale.en);
    });

    test('Brand restraint, zero banned jargon, zero tofu spaces, zero PC regressions', () {
      final brandRe = RegExp(r'\bSeaow\b', caseSensitive: false);
      final tofuRe = RegExp(r'[\u202F\u00A0\u2009\u200A\u2007\u2008\u200B\uFEFF]');
      final ctrlKParensRe = RegExp(r'\(\s*Ctrl\s*\+?\s*K\s*\)', caseSensitive: false);
      final playOnRe = RegExp(
        r'(?:[ÉéEe]couter\s+sur|Play\s+on|Cet\s+ordinateur|This\s+computer)',
        caseSensitive: false,
      );
      final carModeRe = RegExp(r'(?:Mode\s*Voiture|Car\s*Mode)', caseSensitive: false);
      final jargonRe = RegExp(
        r'(?:\.seao|ChaCha20|Poly1305|AES-?256|Minisign|LUFS|lavfi|libmpv|ExoPlayer|Media3|WebView2|InnerTube|Smart\s*Flow|TasteEngine|Nocturne|Daylight|Audio\s*Hi-?Fi|authuser|NO_BROWSER_FOUND)',
        caseSensitive: false,
      );

      for (final map in <Map<String, String>>[
        seaowStringsFr.toMap(),
        seaowStringsEn.toMap(),
      ]) {
        for (final entry in map.entries) {
          final isAboutKey = entry.key.toLowerCase().startsWith('about');
          if (!isAboutKey) {
            expect(
              brandRe.hasMatch(entry.value),
              isFalse,
              reason: 'Brand leak in ${entry.key}: ${entry.value}',
            );
          }
          expect(
            tofuRe.hasMatch(entry.value),
            isFalse,
            reason: 'Tofu space in ${entry.key}',
          );
          expect(
            ctrlKParensRe.hasMatch(entry.value),
            isFalse,
            reason: '(Ctrl K) found in ${entry.key}',
          );
          expect(
            playOnRe.hasMatch(entry.value),
            isFalse,
            reason: 'Forbidden play-on phrase in ${entry.key}: ${entry.value}',
          );
          expect(
            carModeRe.hasMatch(entry.value),
            isFalse,
            reason: 'Car Mode leak in ${entry.key}',
          );
          expect(
            jargonRe.hasMatch(entry.value),
            isFalse,
            reason: 'Jargon leak in ${entry.key}: ${entry.value}',
          );
        }
      }

      // Brand MUST appear in aboutAppName and aboutLegalDisclaimer
      expect(seaowStringsFr.aboutAppName, 'Seaow Music');
      expect(seaowStringsEn.aboutAppName, 'Seaow Music');
      expect(seaowStringsFr.aboutCopyright, contains('Seaow'));
    });

    test('Consumer error translator produces clean FR and EN copy', () {
      for (final strings in <SeaowStrings>[seaowStringsFr, seaowStringsEn]) {
        expect(
          ProtocolConstants.mapRawSentinel('NO_BROWSER_FOUND', strings),
          strings.errorAuthNoBrowser,
        );
        expect(
          ProtocolConstants.mapRawSentinel('awaiting_result', strings),
          strings.errorAuthTimeout,
        );
        expect(
          ProtocolConstants.mapErrorToConsumerMessage(
            const SeaowCoreException(
              kind: SeaowCoreErrorKind.network,
              message: 'socket closed',
            ),
            strings,
          ),
          strings.errorNetwork,
        );
        expect(
          ProtocolConstants.mapErrorToConsumerMessage(
            const SeaowCoreException(
              kind: SeaowCoreErrorKind.authRejected,
              message: 'bad credentials',
            ),
            strings,
            isLastFm: true,
          ),
          strings.errorLastFmInvalid,
        );
      }
    });
  });
}
