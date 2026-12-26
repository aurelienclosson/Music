import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/auth_controller.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/state/update_controller.dart';

class _SpyTransport implements SeaowCoreTransport {
  _SpyTransport(this.inner);

  final FakeCoreTransport inner;
  final List<String> ops = <String>[];

  @override
  bool get isDisposed => inner.isDisposed;
  @override
  bool get isOpen => inner.isOpen;
  @override
  Future<String> version() => inner.version();
  @override
  Future<int> open({required String localDir, required String configDir}) =>
      inner.open(localDir: localDir, configDir: configDir);
  @override
  Future<dynamic> invoke(
    String op, [
    Map<String, dynamic>? args,
    bool dedicatedIsolate = false,
  ]) {
    ops.add(op);
    return inner.invoke(op, args, dedicatedIsolate);
  }

  @override
  Future<void> close() => inner.close();
  @override
  Future<void> dispose() => inner.dispose();
}

class _GatedMobile extends FakeMobilePlatformGateway {
  Completer<void>? loadGate;
  Completer<UpdateState?>? checkGate;

  @override
  Future<void> playerLoadQueue({
    required List<TrackItem> tracks,
    required int startIndex,
    bool autoPlay = true,
    StreamQuality quality = StreamQuality.high,
    ShuffleMode? shuffleMode,
  }) async {
    calls.add('playerLoadQueue');
    callPayloads.add(<String, dynamic>{'count': tracks.length, 'autoPlay': autoPlay});
    if (loadGate != null) {
      await loadGate!.future;
    }
  }

  @override
  Future<UpdateState?> updateCheck({String? channel}) async {
    calls.add('updateCheck');
    return checkGate != null ? checkGate!.future : super.updateCheck(channel: channel);
  }
}

PlayerStateSnapshot _snap(List<TrackItem> q, int i, {bool playing = true, double pos = 0.0}) =>
    PlayerStateSnapshot(queue: q, currentIndex: i, playing: playing, positionSeconds: pos, durationSeconds: 180.0);

List<String> _sigs(FakeCoreTransport t) => t.callsFor('taste_record_signal').map((c) {
  final sig = c.args['signal'] as Map<String, dynamic>;
  return '${sig['kind']}:${(sig['track'] as Map<String, dynamic>)['id']}';
}).toList();

Future<void> _tick() => Future<void>.delayed(Duration.zero);

PlayerController _mobPlayer(SeaowCoreBridge b, FakeMobilePlatformGateway m) {
  final p = PlayerController(
    bridge: b,
    stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
    settingsProvider: AppSettings.new,
    isDesktop: false,
    mobilePlatform: m,
  );
  addTearDown(() async {
    p.dispose();
    await m.dispose();
    await b.dispose();
  });
  return p;
}

Map<String, dynamic> _off(List<TrackItem> tracks) => <String, dynamic>{
  'tracks': tracks.map((t) => <String, dynamic>{'entry': t.toJson(), 'status': 'completed'}).toList(growable: false),
  'queue': const <String>[],
};

Map<String, dynamic> _upd(String stage) => <String, dynamic>{
  'stage': stage, 'availableVersion': '2.5.0', 'percent': stage == 'ready' ? 100 : 0,
  'gotBytes': 0, 'totalBytes': 0, 'canCancel': false, 'checking': false, 'upToDate': false,
};

void main() {
  group('M2A Iteration 5 surgical edge regressions', () {
    test('EDGE1A/1B: Mobile in-flight confirmation enables immediate native 2-track wrap wB -> wA', () async {
      const two = <TrackItem>[
        TrackItem(id: 'wA', title: 'Wrap A', artist: 'A', durationSeconds: 180),
        TrackItem(id: 'wB', title: 'Wrap B', artist: 'B', durationSeconds: 180),
      ];

      // EDGE1A: Unmodified FakeMobilePlatformGateway 2-track wrap without 2nd wB tick
      final tA = FakeCoreTransport();
      final mA = FakeMobilePlatformGateway();
      final pA = _mobPlayer(SeaowCoreBridge(transport: tA), mA);
      await pA.loadQueue(two, startIndex: 0);
      mA.emitPlayerSnapshot(_snap(two, 0, pos: 2.0));
      await _tick();
      await pA.skipNext();
      mA.emitPlayerSnapshot(_snap(two, 0, pos: 0.25));
      await _tick();
      expect(pA.currentTrack?.id, 'wA');
      expect(_sigs(tA), <String>['fastSkip:wA', 'completed:wB']);

      // EDGE1B: EventChannel confirms wB while MethodChannel playerLoadQueue awaits return
      final tB = FakeCoreTransport();
      final mB = _GatedMobile();
      final pB = _mobPlayer(SeaowCoreBridge(transport: tB), mB);
      await pB.loadQueue(two, startIndex: 0);
      mB.emitPlayerSnapshot(_snap(two, 0, pos: 2.0));
      await _tick();

      final gate = Completer<void>();
      mB.loadGate = gate;
      final skipFut = pB.skipNext();
      await _tick();
      mB.emitPlayerSnapshot(_snap(two, 0, pos: 2.25));
      await _tick();
      expect(pB.currentTrack?.id, 'wB');
      mB.emitPlayerSnapshot(_snap(two, 1, pos: 0.1));
      await _tick();
      gate.complete();
      mB.loadGate = null;
      await skipFut;

      mB.emitPlayerSnapshot(_snap(two, 0, pos: 0.25));
      await _tick();
      expect(pB.currentTrack?.id, 'wA');
      expect(_sigs(tB), <String>['fastSkip:wA', 'completed:wB']);
    });

    test('EDGE2/2B: Mobile auth.signOut() and clearQueue() clear native queue without resurrecting tracks or firing telemetry', () async {
      const priv = <TrackItem>[
        TrackItem(id: 'priv_1', title: 'Secret 1', artist: 'A', durationSeconds: 180),
        TrackItem(id: 'priv_2', title: 'Secret 2', artist: 'B', durationSeconds: 180),
      ];
      final spy = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('auth_snapshot', (_) => <String, dynamic>{
            'signedIn': true, 'fullName': 'Aurelien', 'plan': 'premium', 'authuser': '0', 'sessionEpoch': 1,
          })
          ..registerHandler('lastfm_status', (_) => <String, dynamic>{
            'connected': true, 'username': 'aurelien_lfm', 'configured': true, 'pendingScrobbles': 0,
          }),
      );
      final mobile = FakeMobilePlatformGateway();
      final bridge = SeaowCoreBridge(transport: spy);
      final app = AppController(bridge: bridge, isDesktop: false, mobilePlatform: mobile);
      addTearDown(() async {
        app.dispose();
        await mobile.dispose();
        await bridge.dispose();
      });

      await app.initialize(localDir: '/tmp/l_e2', configDir: '/tmp/c_e2', enableBackgroundTimers: false);
      await app.player.loadQueue(priv, startIndex: 0);
      await _tick();

      final mark = spy.ops.length;
      await app.auth.signOut();
      await _tick();
      final post = spy.ops.sublist(mark);
      expect(app.auth.signedIn, isFalse);
      expect(app.player.state.queue, isEmpty);
      expect(app.player.currentTrack, isNull);
      expect(post.where((op) => op == 'lyrics' || op == 'has_video_clip' || op == 'lastfm_update_now_playing'), isEmpty);

      // EDGE2B: Direct clearQueue() + buffered stale snapshot drop + loadQueue([])
      final spy2 = _SpyTransport(FakeCoreTransport());
      final gated = _GatedMobile();
      final p2 = _mobPlayer(SeaowCoreBridge(transport: spy2), gated);
      await p2.loadQueue(priv, startIndex: 0);
      gated.emitPlayerSnapshot(_snap(priv, 0));
      await _tick();

      final mark2 = spy2.ops.length;
      await p2.clearQueue();
      gated.emitPlayerSnapshot(_snap(priv, 0, playing: false));
      await _tick();
      expect(p2.state.queue, isEmpty);
      expect(p2.currentTrack, isNull);
      gated.emitPlayerSnapshot(const PlayerStateSnapshot());
      await _tick();
      expect(spy2.ops.sublist(mark2), isEmpty);
      expect(gated.callPayloads.last['count'], 0);

      await p2.loadQueue(priv, startIndex: 0);
      await p2.loadQueue(const <TrackItem>[]);
      expect(p2.state.queue, isEmpty);
      expect(p2.currentTrack, isNull);
    });

    test('EDGE6: Mobile buffered empty snapshot before initial loadQueue confirmation is dropped', () async {
      const q = <TrackItem>[
        TrackItem(id: 'mA', title: 'Track A', artist: 'A', durationSeconds: 180),
        TrackItem(id: 'mB', title: 'Track B', artist: 'B', durationSeconds: 180),
      ];
      final transport = FakeCoreTransport();
      final mobile = _GatedMobile();
      final player = _mobPlayer(SeaowCoreBridge(transport: transport), mobile);

      await player.loadQueue(q, startIndex: 0);
      mobile.emitPlayerSnapshot(const PlayerStateSnapshot());
      await _tick();
      expect(player.state.queue.length, 2);
      expect(player.currentTrack?.id, 'mA');
      expect(_sigs(transport), isEmpty);

      mobile.emitPlayerSnapshot(_snap(q, 0));
      await _tick();
      mobile.emitPlayerSnapshot(_snap(q, 1));
      await _tick();
      expect(player.currentTrack?.id, 'mB');
      expect(_sigs(transport), <String>['completed:mA']);
    });

    testWidgets('EDGE4/4B & EDGE5B: LibraryController shutdown lock emits zero post-shutdown RPCs and reverse refreshAll preserves downloadTrack', (WidgetTester tester) async {
      const t1 = TrackItem(id: 'dl_1', title: 'Track 1', artist: 'A');
      const t2 = TrackItem(id: 'dl_2', title: 'Track 2', artist: 'B');
      const t3 = TrackItem(id: 'lk_3', title: 'Track 3', artist: 'C');

      // EDGE4B: Mid-flight FIFO shutdown (no app.dispose())
      final dlG = Completer<void>();
      final remG = Completer<void>();
      final lkG = Completer<void>();
      final stopG = Completer<void>();
      final spy1 = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('download_track', (_) => dlG.future)
          ..registerHandler('remove_offline_track', (_) => remG.future)
          ..registerHandler('set_like', (_) => lkG.future)
          ..registerHandler('connect_ws_stop', (_) => stopG.future),
      );
      final app1 = AppController(bridge: SeaowCoreBridge(transport: spy1), isDesktop: true);
      final f1 = app1.library.downloadTrack(t1);
      final f2 = app1.library.removeOfflineTrack(t2.id);
      final f3 = app1.library.toggleLike(t3);
      await tester.pump();
      final shut1 = app1.shutdown();
      await tester.pump();
      final mark1 = spy1.ops.length;
      dlG.complete();
      remG.complete();
      lkG.complete();
      await tester.pump();
      stopG.complete();
      await Future.wait<void>(<Future<void>>[shut1, f1, f2, f3]);
      expect(spy1.ops.sublist(mark1).where((op) => op == 'offline_snapshot' || op == 'taste_record_signal'), isEmpty);
      expect(app1.library.errorMessage, isNull);

      // EDGE4: After bridge.dispose() / shutdown() completes (no app.dispose())
      final dlG2 = Completer<void>();
      final lkG2 = Completer<void>();
      final spy2 = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('download_track', (_) => dlG2.future)
          ..registerHandler('set_like', (_) => lkG2.future),
      );
      final app2 = AppController(bridge: SeaowCoreBridge(transport: spy2), isDesktop: true);
      final dlF2 = app2.library.downloadTrack(t1);
      final lkF2 = app2.library.toggleLike(t3);
      await tester.pump();
      await app2.shutdown();
      final mark2 = spy2.ops.length;
      dlG2.complete();
      lkG2.complete();
      expect(await dlF2, isFalse);
      expect(await lkF2, isFalse);
      expect(app2.library.errorMessage, isNull);
      expect(spy2.ops.sublist(mark2), isEmpty);

      // EDGE5B: Reverse overlap slow refreshAll() finishing after downloadTrack()
      final libG = Completer<List<Map<String, dynamic>>>();
      var snapCalls = 0;
      final b3 = SeaowCoreBridge(
        transport: FakeCoreTransport()
          ..registerHandler('library', (_) => libG.future)
          ..registerHandler('offline_snapshot', (_) => _off(++snapCalls == 1 ? const <TrackItem>[] : const <TrackItem>[t1])),
      );
      final lib3 = LibraryController(bridge: b3, stringsProvider: () => SeaowStrings.of(SeaowLocale.fr));
      addTearDown(() async {
        lib3.dispose();
        await b3.dispose();
      });

      final refFut = lib3.refreshAll();
      await tester.pump();
      expect(await lib3.downloadTrack(t1), isTrue);
      expect(lib3.isDownloaded(t1.id), isTrue);
      libG.complete(const <Map<String, dynamic>>[]);
      await refFut;
      expect(lib3.isDownloaded(t1.id), isTrue);
    });

    testWidgets('A1/A1-FIFO/A1-DISPOSED/A8: UpdateController never installs during/after shutdown or dispose and Mobile check stops before updateGetState', (WidgetTester tester) async {
      // A1-FIFO: mid-FIFO shutdown (no app.dispose())
      final st1 = Completer<Map<String, dynamic>>();
      final stop1 = Completer<void>();
      final spy1 = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('desktop_update_status', (_) => _upd('available'))
          ..registerHandler('desktop_update_check_and_stage', (_) => st1.future)
          ..registerHandler('connect_ws_stop', (_) => stop1.future),
      );
      final app1 = AppController(bridge: SeaowCoreBridge(transport: spy1), isDesktop: true);
      await app1.updates.refreshStatus();
      final inst1 = app1.updates.startOrInstallUpdate();
      await tester.pump();
      final shut1 = app1.shutdown();
      await tester.pump();
      st1.complete(_upd('ready'));
      await tester.pump();
      stop1.complete();
      await shut1;
      expect(await inst1, isFalse);
      expect(spy1.ops.where((op) => op == 'desktop_update_install_and_restart'), isEmpty);

      // A1: after shutdown() completes (no app.dispose())
      final st2 = Completer<Map<String, dynamic>>();
      final spy2 = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('desktop_update_status', (_) => _upd('available'))
          ..registerHandler('desktop_update_check_and_stage', (_) => st2.future),
      );
      final app2 = AppController(bridge: SeaowCoreBridge(transport: spy2), isDesktop: true);
      await app2.updates.refreshStatus();
      final inst2 = app2.updates.startOrInstallUpdate();
      await tester.pump();
      await app2.shutdown();
      final mark2 = spy2.ops.length;
      st2.complete(_upd('ready'));
      expect(await inst2, isFalse);
      expect(spy2.ops.sublist(mark2), isEmpty);

      // A1-DISPOSED: after updates.dispose()
      final st3 = Completer<Map<String, dynamic>>();
      final spy3 = _SpyTransport(
        FakeCoreTransport()
          ..registerHandler('desktop_update_status', (_) => _upd('available'))
          ..registerHandler('desktop_update_check_and_stage', (_) => st3.future),
      );
      final b3 = SeaowCoreBridge(transport: spy3);
      final upd3 = UpdateController(bridge: b3, stringsProvider: () => SeaowStrings.of(SeaowLocale.fr), isDesktop: true);
      addTearDown(() => b3.dispose());
      await upd3.refreshStatus();
      final inst3 = upd3.startOrInstallUpdate();
      await tester.pump();
      upd3.dispose();
      final mark3 = spy3.ops.length;
      st3.complete(_upd('ready'));
      expect(await inst3, isFalse);
      expect(spy3.ops.sublist(mark3), isEmpty);

      final checkG = Completer<UpdateState?>();
      final mobile = _GatedMobile()..checkGate = checkG;
      final app4 = AppController(
        bridge: SeaowCoreBridge(transport: _SpyTransport(FakeCoreTransport())),
        isDesktop: false,
        mobilePlatform: mobile,
      );
      final checkFut = app4.updates.checkForUpdates();
      await tester.pump();
      await tester.runAsync(() => app4.shutdown());
      checkG.complete(null);
      await checkFut;
      expect(mobile.calls.where((c) => c == 'updateGetState'), isEmpty);
      await tester.runAsync(() => mobile.dispose());
    });

    testWidgets('A2/A3 & A4: CatalogController blocks chained post-shutdown RPCs and stale AuthController.cancelSignIn preserves active signOut busy', (WidgetTester tester) async {
      // A2: CatalogController.submitSearch suspended on search across shutdown() (no app.dispose())
      final searchG = Completer<Map<String, dynamic>>();
      final spy1 = _SpyTransport(FakeCoreTransport()..registerHandler('search', (_) => searchG.future));
      final app1 = AppController(bridge: SeaowCoreBridge(transport: spy1), isDesktop: true);
      final searchFut = app1.catalog.submitSearch('daft punk');
      await tester.pump();
      await app1.shutdown();
      final mark1 = spy1.ops.length;
      searchG.complete(<String, dynamic>{'entries': const <Object>[]});
      await searchFut;
      expect(spy1.ops.sublist(mark1), isEmpty);

      // A3: CatalogController.openCollection suspended on page across shutdown() (no app.dispose())
      final pageG = Completer<Map<String, dynamic>>();
      final spy2 = _SpyTransport(FakeCoreTransport()..registerHandler('page', (_) => pageG.future));
      final app2 = AppController(bridge: SeaowCoreBridge(transport: spy2), isDesktop: true);
      final colFut = app2.catalog.openCollection(id: 'PL_RAW_123456', kind: 'playlist');
      await tester.pump();
      await app2.shutdown();
      final mark2 = spy2.ops.length;
      pageG.complete(<String, dynamic>{'tracks': const <Object>[], 'shelves': const <Object>[]});
      await colFut;
      expect(spy2.ops.sublist(mark2), isEmpty);

      // A4: Stale AuthController.cancelSignIn completing during active signOut preserves busy == true
      final cancelG = Completer<void>();
      final outG = Completer<Map<String, dynamic>>();
      final b3 = SeaowCoreBridge(
        transport: FakeCoreTransport()
          ..registerHandler('desktop_google_auth_cancel', (_) => cancelG.future)
          ..registerHandler('sign_out', (_) => outG.future),
      );
      final auth = AuthController(bridge: b3, stringsProvider: () => SeaowStrings.of(SeaowLocale.fr), isDesktop: true);
      addTearDown(() async { auth.dispose(); await b3.dispose(); });
      final cancelFut = auth.cancelSignIn();
      await tester.pump();
      final outFut = auth.signOut();
      expect(auth.busy, isTrue);
      cancelG.complete();
      await cancelFut;
      expect(auth.busy, isTrue);
      outG.complete(<String, dynamic>{'sessionEpoch': 2, 'purgeOfflineVault': true, 'haltPlayback': true});
      await outFut;
      expect(auth.busy, isFalse);
    });
  });
}
