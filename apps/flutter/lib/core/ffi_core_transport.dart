import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

import 'seaow_core_exception.dart';
import 'seaow_core_transport.dart';

part 'ffi_core_worker.dart';

typedef _VersionNative = Pointer<Utf8> Function();
typedef _VersionDart = Pointer<Utf8> Function();

typedef _OpenNative =
    UintPtr Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Pointer<Utf8>>);
typedef _OpenDart =
    int Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Pointer<Utf8>>);

typedef _InvokeNative =
    Pointer<Utf8> Function(UintPtr, Pointer<Utf8>, Pointer<Utf8>);
typedef _InvokeDart = Pointer<Utf8> Function(int, Pointer<Utf8>, Pointer<Utf8>);

typedef _CloseNative = Void Function(UintPtr);
typedef _CloseDart = void Function(int);

typedef _FreeStringNative = Void Function(Pointer<Utf8>);
typedef _FreeStringDart = void Function(Pointer<Utf8>);

const List<String> _requiredSymbols = <String>[
  'seaow_c_version',
  'seaow_c_open',
  'seaow_c_invoke',
  'seaow_c_close',
  'seaow_c_free_string',
];

/// Persistent background worker Isolate transport over `dart:ffi`.
class FfiCoreTransport implements SeaowCoreTransport {
  FfiCoreTransport({this.libraryPath});

  /// Optional explicit dynamic library path override.
  final String? libraryPath;

  Isolate? _isolate;
  ReceivePort? _receivePort;
  ReceivePort? _exitPort;
  SendPort? _workerSendPort;
  Future<SendPort>? _startupFuture;
  Completer<SendPort>? _readyCompleter;
  String? _resolvedLibraryPath;

  int _handle = 0;
  int _nextRequestId = 1;
  bool _disposed = false;
  final Map<int, Completer<Object?>> _pending = <int, Completer<Object?>>{};

  @override
  bool get isDisposed => _disposed;

  @override
  bool get isOpen => _handle != 0 && !_disposed;

  /// Active opaque handle (0 when unopened or closed).
  int get handle => _handle;

  /// Resolves the dynamic library path if a valid C-ABI shared library exists
  /// on disk. Returns `null` if no candidate with all 5 C-ABI symbols is found.
  static String? discoverLibraryPath({String? explicitPath}) {
    final candidates = _candidateLibraryPaths(explicitPath: explicitPath);
    for (final candidate in candidates) {
      final lib = _tryOpenWithRequiredSymbols(candidate);
      if (lib != null) {
        return candidate;
      }
    }
    return null;
  }

  @override
  Future<String> version() async {
    _checkNotDisposed();
    final result = await _sendCommand('version', const <Object?>[]);
    return result as String;
  }

  @override
  Future<int> open({
    required String localDir,
    required String configDir,
  }) async {
    _checkNotDisposed();
    final result = await _sendCommand('open', <Object?>[localDir, configDir]);
    _checkNotDisposed();
    final openedHandle = result as int;
    _handle = openedHandle;
    return openedHandle;
  }

  @override
  Future<dynamic> invoke(
    String op, [
    Map<String, dynamic>? args,
    bool dedicatedIsolate = false,
  ]) async {
    _checkNotDisposed();
    final encodedArgs = jsonEncode(args ?? const <String, dynamic>{});
    if (dedicatedIsolate) {
      await _ensureWorker();
      _checkNotDisposed();
      final libPath = _resolvedLibraryPath ?? libraryPath;
      final activeHandle = _handle;
      final response = await Isolate.run<List<Object?>>(
        () => _runSingleInvoke(libPath, activeHandle, op, encodedArgs),
      );
      _checkNotDisposed();
      return _decodeWorkerReply(response);
    }
    return _sendCommand('invoke', <Object?>[_handle, op, encodedArgs]);
  }

  @override
  Future<void> close() async {
    _checkNotDisposed();
    if (_handle == 0) {
      return;
    }
    final toClose = _handle;
    _handle = 0;
    if (_workerSendPort == null && _startupFuture == null) {
      return;
    }
    await _sendCommand('close', <Object?>[toClose]);
  }

  @override
  Future<void> dispose() async {
    if (_disposed) {
      return;
    }
    _disposed = true;
    final activeHandle = _handle;
    _handle = 0;

    final workerPort = _workerSendPort;
    final isolate = _isolate;
    final receivePort = _receivePort;
    final exitPort = _exitPort;
    final readyCompleter = _readyCompleter;

    _workerSendPort = null;
    _startupFuture = null;
    _readyCompleter = null;
    _isolate = null;
    _receivePort = null;
    _exitPort = null;

    if (readyCompleter != null && !readyCompleter.isCompleted) {
      readyCompleter.completeError(
        StateError('SeaowCoreTransport has been disposed.'),
      );
    }
    _failAllPending(StateError('SeaowCoreTransport has been disposed.'));

    if (workerPort != null) {
      final ackPort = ReceivePort();
      try {
        workerPort.send(<Object?>[0, 'shutdown', activeHandle, ackPort.sendPort]);
        await ackPort.first.timeout(const Duration(seconds: 2));
      } catch (_) {
        isolate?.kill(priority: Isolate.immediate);
      } finally {
        ackPort.close();
      }
    } else if (isolate != null) {
      isolate.kill(priority: Isolate.immediate);
    }

    receivePort?.close();
    exitPort?.close();
  }

  void _checkNotDisposed() {
    if (_disposed) {
      throw StateError('SeaowCoreTransport has been disposed.');
    }
  }

  Future<SendPort> _ensureWorker() {
    _checkNotDisposed();
    final existing = _workerSendPort;
    if (existing != null) {
      return Future<SendPort>.value(existing);
    }
    final inFlight = _startupFuture;
    if (inFlight != null) {
      return inFlight;
    }
    final completer = Completer<SendPort>();
    // Prevent an unhandled async error if dispose() completes the completer
    // while Isolate.spawn is still suspended before `await readyCompleter.future`.
    completer.future.ignore();
    _readyCompleter = completer;
    final future = _spawnWorker(completer);
    _startupFuture = future;
    return future;
  }

  Future<SendPort> _spawnWorker(Completer<SendPort> readyCompleter) async {
    final receivePort = ReceivePort();
    final exitPort = ReceivePort();
    _receivePort = receivePort;
    _exitPort = exitPort;

    receivePort.listen((Object? message) {
      if (message is! List<Object?> || message.isEmpty) {
        return;
      }
      if (message[0] == 'ready') {
        final sendPort = message[1] as SendPort;
        _resolvedLibraryPath = message[2] as String?;
        if (identical(_readyCompleter, readyCompleter)) {
          _readyCompleter = null;
        }
        if (_disposed) {
          sendPort.send(<Object?>[0, 'shutdown', 0, null]);
          if (!readyCompleter.isCompleted) {
            readyCompleter.completeError(
              StateError('SeaowCoreTransport has been disposed.'),
            );
          }
          return;
        }
        _workerSendPort = sendPort;
        if (!readyCompleter.isCompleted) {
          readyCompleter.complete(sendPort);
        }
        return;
      }
      if (message[0] == 'startup_error') {
        final errMessage = message[1]?.toString() ?? 'Failed to load core.';
        if (identical(_readyCompleter, readyCompleter)) {
          _readyCompleter = null;
        }
        if (!readyCompleter.isCompleted) {
          readyCompleter.completeError(
            SeaowCoreException(
              kind: SeaowCoreErrorKind.runtime,
              message: errMessage,
              op: 'startup',
            ),
          );
        }
        return;
      }

      final requestId = message[0] as int;
      final completer = _pending.remove(requestId);
      if (completer == null || completer.isCompleted) {
        return;
      }
      try {
        final value = _decodeWorkerReply(message.sublist(1));
        completer.complete(value);
      } catch (err) {
        completer.completeError(err);
      }
    });

    exitPort.listen((_) {
      if (!_disposed) {
        _workerSendPort = null;
        _startupFuture = null;
        final pendingReady = _readyCompleter;
        _readyCompleter = null;
        if (pendingReady != null && !pendingReady.isCompleted) {
          pendingReady.completeError(
            const SeaowCoreException(
              kind: SeaowCoreErrorKind.runtime,
              message: 'Core worker terminated unexpectedly.',
              op: 'startup',
            ),
          );
        } else if (pendingReady == null) {
          receivePort.close();
          exitPort.close();
          if (identical(_receivePort, receivePort)) {
            _receivePort = null;
          }
          if (identical(_exitPort, exitPort)) {
            _exitPort = null;
          }
          _isolate = null;
        }
        _failAllPending(
          const SeaowCoreException(
            kind: SeaowCoreErrorKind.runtime,
            message: 'Core worker terminated unexpectedly.',
          ),
        );
      }
    });

    Isolate? spawned;
    try {
      spawned = await Isolate.spawn<List<Object?>>(
        _workerEntryPoint,
        <Object?>[receivePort.sendPort, libraryPath],
        onExit: exitPort.sendPort,
        debugName: 'seaow_core_ffi_worker',
      );
      if (_disposed) {
        spawned.kill(priority: Isolate.immediate);
        spawned = null;
        _isolate = null;
        if (identical(_readyCompleter, readyCompleter)) {
          _readyCompleter = null;
        }
        receivePort.close();
        exitPort.close();
        throw StateError('SeaowCoreTransport has been disposed.');
      }
      _isolate = spawned;
      return await readyCompleter.future;
    } catch (err) {
      _startupFuture = null;
      _workerSendPort = null;
      if (identical(_readyCompleter, readyCompleter)) {
        _readyCompleter = null;
      }
      final iso = spawned ?? _isolate;
      if (iso != null) {
        iso.kill(priority: Isolate.immediate);
      }
      _isolate = null;
      receivePort.close();
      exitPort.close();
      if (identical(_receivePort, receivePort)) {
        _receivePort = null;
      }
      if (identical(_exitPort, exitPort)) {
        _exitPort = null;
      }
      rethrow;
    }
  }

  Future<Object?> _sendCommand(String command, List<Object?> payload) async {
    final port = await _ensureWorker();
    _checkNotDisposed();
    final requestId = _nextRequestId++;
    final completer = Completer<Object?>();
    _pending[requestId] = completer;
    port.send(<Object?>[requestId, command, ...payload]);
    return completer.future;
  }

  void _failAllPending(Object error) {
    final pendingList = _pending.values.toList(growable: false);
    _pending.clear();
    for (final completer in pendingList) {
      if (!completer.isCompleted) {
        completer.completeError(error);
      }
    }
  }

  Object? _decodeWorkerReply(List<Object?> reply) {
    final ok = reply.isNotEmpty && reply[0] == true;
    if (ok) {
      return reply.length > 1 ? reply[1] : null;
    }
    final kindWire = reply.length > 1 ? reply[1]?.toString() : null;
    final message = reply.length > 2 ? (reply[2]?.toString() ?? '') : '';
    final op = reply.length > 3 ? reply[3]?.toString() : null;
    throw SeaowCoreException(
      kind: SeaowCoreErrorKind.fromWire(kindWire),
      message: message,
      op: op,
    );
  }
}
