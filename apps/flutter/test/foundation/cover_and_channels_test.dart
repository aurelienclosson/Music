import 'dart:async';
import 'dart:convert';

import 'package:flutter/painting.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/core/protocol_constants.dart';
import 'package:seaow_music/core/seao_cover_image_provider.dart';
import 'package:seaow_music/core/seaow_core_exception.dart';
import 'package:seaow_music/models/catalog.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';

// Valid 1x1 opaque Espresso-tinted PNG encoded as base64.
const String _validOneByOnePngBase64 =
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('SeaoCoverImageProvider in-RAM base64 decoding and resilience', () {
    tearDown(() {
      PaintingBinding.instance.imageCache.clear();
    });

    test('Decodes valid seao:// PNG cover in RAM and strips scheme prefix', () async {
      String? requestedRef;
      final provider = SeaoCoverImageProvider(
        coverRef: 'seao://abcdef1234567890abcdef12',
        loader: (String coverUrl) async {
          requestedRef = coverUrl;
          return const OfflineCoverBytes(
            bytesBase64: _validOneByOnePngBase64,
            mimeType: 'image/png',
          );
        },
      );

      final completer = Completer<ImageInfo>();
      final stream = provider.resolve(ImageConfiguration.empty);
      late ImageStreamListener listener;
      listener = ImageStreamListener(
        (ImageInfo info, bool _) {
          if (!completer.isCompleted) {
            completer.complete(info);
          }
        },
        onError: (Object error, StackTrace? stack) {
          if (!completer.isCompleted) {
            completer.completeError(error, stack);
          }
        },
      );
      stream.addListener(listener);
      addTearDown(() => stream.removeListener(listener));

      final info = await completer.future;
      expect(requestedRef, 'abcdef1234567890abcdef12');
      expect(info.image.width, 1);
      expect(info.image.height, 1);
      info.dispose();
    });

    test('Handles corrupt base64, empty base64, and loader failure cleanly', () async {
      final failureCases = <Future<OfflineCoverBytes> Function(String)>[
        (_) async => const OfflineCoverBytes(
          bytesBase64: 'not!!valid!!base64',
          mimeType: 'image/png',
        ),
        (_) async => const OfflineCoverBytes(
          bytesBase64: '',
          mimeType: 'image/png',
        ),
        (_) async => throw const SeaowCoreException(
          kind: SeaowCoreErrorKind.crypto,
          message: 'unavailable',
        ),
      ];

      for (var i = 0; i < failureCases.length; i++) {
        final provider = SeaoCoverImageProvider(
          coverRef: 'seao://bad_case_$i',
          loader: failureCases[i],
        );
        final errorCompleter = Completer<Object>();
        final stream = provider.resolve(ImageConfiguration.empty);
        final listener = ImageStreamListener(
          (ImageInfo _, bool _) {
            if (!errorCompleter.isCompleted) {
              errorCompleter.completeError('Expected error for case $i');
            }
          },
          onError: (Object err, StackTrace? _) {
            if (!errorCompleter.isCompleted) {
              errorCompleter.complete(err);
            }
          },
        );
        stream.addListener(listener);

        final captured = await errorCompleter.future;
        stream.removeListener(listener);
        expect(captured, isA<SeaoCoverLoadException>());
        expect(
          PaintingBinding.instance.imageCache.containsKey(provider),
          isFalse,
        );
      }
    });

    test('Evicts ImageCache cleanly on synchronous coverRef/loader failures', () async {
      final syncCases = <SeaoCoverImageProvider>[
        SeaoCoverImageProvider(
          coverRef: '',
          loader: (_) async => const OfflineCoverBytes(
            bytesBase64: _validOneByOnePngBase64,
            mimeType: 'image/png',
          ),
        ),
        SeaoCoverImageProvider(
          coverRef: '   ',
          loader: (_) async => const OfflineCoverBytes(
            bytesBase64: _validOneByOnePngBase64,
            mimeType: 'image/png',
          ),
        ),
        SeaoCoverImageProvider(
          coverRef: 'seao://   ',
          loader: (_) async => const OfflineCoverBytes(
            bytesBase64: _validOneByOnePngBase64,
            mimeType: 'image/png',
          ),
        ),
        SeaoCoverImageProvider(
          coverRef: 'seao://sync_throw',
          loader: (_) => throw StateError('transport disposed'),
        ),
      ];

      for (final provider in syncCases) {
        final errorCompleter = Completer<Object>();
        final stream = provider.resolve(ImageConfiguration.empty);
        final listener = ImageStreamListener(
          (ImageInfo _, bool _) {
            if (!errorCompleter.isCompleted) {
              errorCompleter.completeError('Expected sync failure');
            }
          },
          onError: (Object err, StackTrace? _) {
            if (!errorCompleter.isCompleted) {
              errorCompleter.complete(err);
            }
          },
        );
        stream.addListener(listener);
        final captured = await errorCompleter.future;
        stream.removeListener(listener);
        await Future<void>.delayed(Duration.zero);
        expect(captured, isA<SeaoCoverLoadException>());
        expect(
          PaintingBinding.instance.imageCache.containsKey(provider),
          isFalse,
          reason: 'Cache should evict ${provider.coverRef}',
        );
      }
    });
  });

  group('MethodChannel platform gateways', () {
    const mobileChannel = MethodChannel(ProtocolConstants.androidPlatformChannel);
    const desktopChannel = MethodChannel(ProtocolConstants.desktopWindowChannel);

    tearDown(() {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(mobileChannel, null);
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(desktopChannel, null);
    });

    test('MethodChannelMobilePlatform marshals requests and sorts outputs', () async {
      final recorded = <MethodCall>[];
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(mobileChannel, (MethodCall call) async {
            recorded.add(call);
            switch (call.method) {
              case 'getStoragePaths':
                return <String, dynamic>{
                  'localDir': '/data/local',
                  'configDir': '/data/config',
                  'cacheDir': '/data/cache',
                };
              case 'getAudioOutputs':
                return <Map<String, dynamic>>[
                  <String, dynamic>{
                    'id': 'spk',
                    'name': 'Speaker',
                    'kind': 'speaker',
                    'active': false,
                  },
                  <String, dynamic>{
                    'id': 'bt',
                    'name': 'Pixel Buds',
                    'kind': 'bluetooth',
                    'active': true,
                  },
                  <String, dynamic>{
                    'id': 'wire',
                    'name': 'USB-C DAC',
                    'kind': 'wired',
                    'active': false,
                  },
                ];
              case 'startGoogleSignIn':
                return <String, dynamic>{'ok': true, 'cancelled': false};
              default:
                return null;
            }
          });

      final mobile = MethodChannelMobilePlatform();
      final paths = await mobile.getStoragePaths();
      expect(paths.localDir, '/data/local');

      final outputs = await mobile.getAudioOutputs();
      expect(outputs.map((o) => o.kind).toList(), <AudioOutputKind>[
        AudioOutputKind.bluetooth,
        AudioOutputKind.wired,
        AudioOutputKind.speaker,
      ]);

      await mobile.playerLoadQueue(
        tracks: const <TrackItem>[
          TrackItem(id: 'trk1', title: 'Track 1', artist: 'Artist'),
        ],
        startIndex: 0,
      );
      await mobile.playerApplyAudioSettings(AudioSettings(crossfade: true));
      final signIn = await mobile.startGoogleSignIn(
        darkTheme: true,
        lang: 'fr',
      );
      expect(signIn.ok, isTrue);
      expect(
        recorded.map((c) => c.method),
        containsAll(<String>[
          'getStoragePaths',
          'getAudioOutputs',
          'playerLoadQueue',
          'playerApplyAudioSettings',
          'startGoogleSignIn',
        ]),
      );
    });

    test('MethodChannelDesktopWindow handles calls and native callbacks', () async {
      final recorded = <MethodCall>[];
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(desktopChannel, (MethodCall call) async {
            recorded.add(call);
            if (call.method == 'getNativeHandle') {
              return 424242;
            }
            if (call.method == 'setTrayEnabled') {
              return true;
            }
            return null;
          });

      final window = MethodChannelDesktopWindow();
      addTearDown(window.dispose);

      var closeCount = 0;
      var trayOpenCount = 0;
      var trayQuitCount = 0;
      bool? lastMaximized;
      window.onCloseRequested = () => closeCount++;
      window.onTrayOpen = () => trayOpenCount++;
      window.onTrayQuit = () => trayQuitCount++;
      window.onMaximizeChanged = (bool value) => lastMaximized = value;

      expect(await window.getNativeHandle(), 424242);
      await window.setMiniMode(enabled: true, alwaysOnTop: true);
      final trayOk = await window.setTrayEnabled(
        enabled: true,
        openLabel: 'Ouvrir',
        quitLabel: 'Quitter',
      );
      expect(trayOk, isTrue);

      // Simulate native -> Dart callbacks over binary messenger
      final codec = desktopChannel.codec;
      for (final call in <MethodCall>[
        const MethodCall('onCloseRequested'),
        const MethodCall('onTrayOpen'),
        const MethodCall('onTrayQuit'),
        MethodCall('onMaximizeChanged', jsonEncode(<String, bool>{'maximized': true})),
      ]) {
        await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .handlePlatformMessage(
              desktopChannel.name,
              codec.encodeMethodCall(call),
              (_) {},
            );
      }

      expect(closeCount, 1);
      expect(trayOpenCount, 1);
      expect(trayQuitCount, 1);
      expect(lastMaximized, isTrue);
      expect(
        recorded.map((c) => c.method),
        containsAll(<String>['getNativeHandle', 'setMiniMode', 'setTrayEnabled']),
      );
    });

    test('shareTrack returns false on MissingPluginException and true on native null/true; MobileAppInfo survives hostile versionCode', () async {
      final mobile = MethodChannelMobilePlatform();

      // No mock handler registered -> MissingPluginException -> false
      final missingResult = await mobile.shareTrack(
        videoId: 'v1',
        title: 'Title',
        artist: 'Artist',
      );
      expect(missingResult, isFalse);

      // Native handler returning null (Kotlin result.success(null)) -> true
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(mobileChannel, (MethodCall call) async {
            if (call.method == 'shareTrack') {
              return null;
            }
            return null;
          });
      expect(
        await mobile.shareTrack(videoId: 'v1', title: 'Title', artist: 'Artist'),
        isTrue,
      );

      // Native handler explicitly returning false -> false
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(mobileChannel, (MethodCall call) async {
            if (call.method == 'shareTrack') {
              return false;
            }
            return null;
          });
      expect(
        await mobile.shareTrack(videoId: 'v1', title: 'Title', artist: 'Artist'),
        isFalse,
      );

      // Hostile MobileAppInfo versionCode payloads never throw
      for (final bad in <Object?>['bad', double.nan, double.infinity, <int>[]]) {
        final info = MobileAppInfo.fromJson(<String, dynamic>{
          'version': '2.4.2',
          'versionCode': bad,
        });
        expect(info.versionCode, const MobileAppInfo().versionCode);
      }
    });
  });
}
