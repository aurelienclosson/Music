import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/ffi_core_transport.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/settings.dart';

void main() {
  group('SeaowCoreBridge with FakeCoreTransport', () {
    test('Injects active language on every call and throws StateError after dispose', () async {
      final transport = FakeCoreTransport();
      final bridge = SeaowCoreBridge(
        transport: transport,
        initialLocale: SeaowLocale.fr,
      );

      await bridge.authSnapshot();
      expect(transport.calls.last.op, 'auth_snapshot');
      expect(transport.calls.last.args['lang'], 'fr');

      bridge.setLocale(SeaowLocale.en);
      await bridge.home();
      expect(transport.calls.last.op, 'home');
      expect(transport.calls.last.args['lang'], 'en');

      final presets = await bridge.eqPresets();
      expect(presets.length, 4);
      expect(presets.first.id, EqPresetId.flat);

      await bridge.dispose();
      expect(bridge.isDisposed, isTrue);
      await expectLater(bridge.authSnapshot(), throwsStateError);
      await expectLater(bridge.version(), throwsStateError);
    });
  });

  group('FfiCoreTransport real background worker Isolate over libseaowcore.so', () {
    test('Discovers release libseaowcore.so, handles 20 concurrent calls, maps FR/EN errors, survives errors, and disposes cleanly', () async {
      final discovered = FfiCoreTransport.discoverLibraryPath();
      expect(
        discovered,
        isNotNull,
        reason: 'Expected pre-built target/release/libseaowcore.so with C-ABI symbols',
      );

      final tempRoot = await Directory.systemTemp.createTemp('seaow_ffi_test_');
      final localDir = Directory('${tempRoot.path}/local')..createSync();
      final configDir = Directory('${tempRoot.path}/config')..createSync();

      final transport = FfiCoreTransport(libraryPath: discovered);
      final bridge = SeaowCoreBridge(
        transport: transport,
        initialLocale: SeaowLocale.fr,
      );

      addTearDown(() async {
        await bridge.dispose();
        if (tempRoot.existsSync()) {
          tempRoot.deleteSync(recursive: true);
        }
      });

      final version = await bridge.version();
      expect(version, matches(RegExp(r'^\d+\.\d+\.\d+')));

      final handle = await bridge.open(
        localDir: localDir.path,
        configDir: configDir.path,
      );
      expect(handle, greaterThan(0));
      expect(transport.isOpen, isTrue);

      // 20 concurrent overlapping calls verifying strict request-ID correlation
      final futures = List<Future<Object>>.generate(20, (int index) {
        if (index.isEven) {
          final url =
              'https://lh3.googleusercontent.com/cover_$index=w120-h120';
          return bridge.normalizeCoverUrl(url).then((res) => (index, res.hash));
        }
        return bridge.eqPresetGains(EqPresetId.bass).then(
          (gains) => (index, gains.first),
        );
      });

      final results = await Future.wait<Object>(futures);
      expect(results.length, 20);
      final hashes = <String>{};
      for (var i = 0; i < 20; i++) {
        if (i.isEven) {
          final tuple = results[i] as (int, String);
          expect(tuple.$1, i);
          expect(tuple.$2.length, greaterThanOrEqualTo(16));
          hashes.add(tuple.$2);
        } else {
          final tuple = results[i] as (int, double);
          expect(tuple.$1, i);
          expect(tuple.$2, greaterThan(0.0));
        }
      }
      // Every distinct cover URL must map to its own distinct hash (no cross-talk)
      expect(hashes.length, 10);

      // Signed-out snapshot succeeds cleanly
      final auth = await bridge.authSnapshot();
      expect(auth.signedIn, isFalse);

      // Localized FR vs EN error envelope + Isolate survival after errors
      bridge.setLocale(SeaowLocale.fr);
      late SeaowCoreException frError;
      try {
        await bridge.invokeRaw('unknown_nonexistent_op_xyz');
        fail('Expected SeaowCoreException for unknown op');
      } on SeaowCoreException catch (err) {
        frError = err;
      }
      expect(frError.kind, SeaowCoreErrorKind.invalidArgument);
      expect(frError.message, isNotEmpty);

      bridge.setLocale(SeaowLocale.en);
      late SeaowCoreException enError;
      try {
        await bridge.invokeRaw('unknown_nonexistent_op_xyz');
        fail('Expected SeaowCoreException for unknown op');
      } on SeaowCoreException catch (err) {
        enError = err;
      }
      expect(enError.kind, SeaowCoreErrorKind.invalidArgument);
      expect(enError.message, isNotEmpty);
      expect(enError.message, isNot(equals(frError.message)));

      // Worker Isolate must still be completely healthy after errors
      final presets = await bridge.eqPresets();
      expect(presets.length, 4);

      final shortCode = await bridge.generateTogetherShortCode();
      expect(shortCode, matches(RegExp(r'^[A-Z0-9]{4}-[A-Z0-9]{5}$')));

      // Live equal_power_crossfade_curve with integer durationSeconds and unity power
      final curve = await bridge.equalPowerCrossfadeCurve(
        durationSeconds: 4,
        steps: 25,
      );
      expect(curve.length, 25);
      expect(curve.first.fadeOutGain, closeTo(1.0, 1e-4));
      expect(curve.first.fadeInGain, closeTo(0.0, 1e-4));
      expect(curve.last.fadeOutGain, closeTo(0.0, 1e-4));
      expect(curve.last.fadeInGain, closeTo(1.0, 1e-4));
      for (final point in curve) {
        final power =
            point.fadeOutGain * point.fadeOutGain +
            point.fadeInGain * point.fadeInGain;
        expect(power, closeTo(1.0, 1e-4));
      }

      // Clean close & dispose + post-dispose StateError guarantee
      await bridge.close();
      expect(transport.isOpen, isFalse);

      await bridge.dispose();
      expect(transport.isDisposed, isTrue);

      await expectLater(bridge.version(), throwsStateError);
      await expectLater(bridge.eqPresets(), throwsStateError);
    });

    test('Cold-startup dispose() race during Isolate.spawn produces zero unhandled zone errors', () async {
      final discovered = FfiCoreTransport.discoverLibraryPath();
      expect(discovered, isNotNull);

      final unhandled = <Object>[];
      await runZonedGuarded<Future<void>>(
        () async {
          for (var i = 0; i < 4; i++) {
            final transport = FfiCoreTransport(libraryPath: discovered);
            final invokeFuture = transport
                .invoke('eq_presets')
                .then<String>(
                  (_) => 'ok',
                  onError: (Object err) =>
                      err is StateError ? 'state_error' : 'other:$err',
                );
            await transport.dispose();
            final outcome = await invokeFuture;
            expect(outcome, 'state_error');
            expect(transport.isDisposed, isTrue);
            await expectLater(transport.version(), throwsStateError);
          }
        },
        (Object err, StackTrace _) {
          unhandled.add(err);
        },
      );
      expect(unhandled, isEmpty);
    });
  });
}
