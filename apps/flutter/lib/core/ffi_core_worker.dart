part of 'ffi_core_transport.dart';

class _NativeBindings {
  _NativeBindings(DynamicLibrary lib)
    : version = lib.lookupFunction<_VersionNative, _VersionDart>(
        'seaow_c_version',
      ),
      open = lib.lookupFunction<_OpenNative, _OpenDart>('seaow_c_open'),
      invoke = lib.lookupFunction<_InvokeNative, _InvokeDart>('seaow_c_invoke'),
      close = lib.lookupFunction<_CloseNative, _CloseDart>('seaow_c_close'),
      freeString = lib.lookupFunction<_FreeStringNative, _FreeStringDart>(
        'seaow_c_free_string',
      );

  final _VersionDart version;
  final _OpenDart open;
  final _InvokeDart invoke;
  final _CloseDart close;
  final _FreeStringDart freeString;

  String takeString(Pointer<Utf8> ptr) {
    if (ptr == nullptr) {
      return '';
    }
    try {
      return ptr.toDartString();
    } finally {
      freeString(ptr);
    }
  }
}

class _OpenedLibrary {
  const _OpenedLibrary(this.library, this.resolvedPath);

  final DynamicLibrary library;
  final String resolvedPath;
}

_OpenedLibrary _loadCoreLibrary({String? explicitPath}) {
  final candidates = _candidateLibraryPaths(explicitPath: explicitPath);
  for (final candidate in candidates) {
    final lib = _tryOpenWithRequiredSymbols(candidate);
    if (lib != null) {
      return _OpenedLibrary(lib, candidate);
    }
  }
  throw StateError(
    'Unable to load seaowcore native library with C-ABI symbols.',
  );
}

DynamicLibrary? _tryOpenWithRequiredSymbols(String candidate) {
  try {
    final lib = DynamicLibrary.open(candidate);
    for (final symbol in _requiredSymbols) {
      if (!lib.providesSymbol(symbol)) {
        return null;
      }
    }
    return lib;
  } catch (_) {
    return null;
  }
}

List<String> _candidateLibraryPaths({String? explicitPath}) {
  final result = <String>[];
  void addIfNonEmpty(String? path) {
    if (path != null && path.trim().isNotEmpty && !result.contains(path)) {
      result.add(path);
    }
  }

  addIfNonEmpty(explicitPath);
  addIfNonEmpty(Platform.environment['SEAOW_CORE_LIB_PATH']);

  if (Platform.isAndroid) {
    addIfNonEmpty('libseaowcore.so');
    return result;
  }

  final fileName = Platform.isWindows ? 'seaowcore.dll' : 'libseaowcore.so';
  final sep = Platform.pathSeparator;
  final exeDir = File(Platform.resolvedExecutable).parent.path;

  if (Platform.isWindows) {
    addIfNonEmpty('$exeDir$sep$fileName');
    addIfNonEmpty('$exeDir${sep}data$sep$fileName');
  } else {
    addIfNonEmpty('$exeDir${sep}lib$sep$fileName');
    addIfNonEmpty('$exeDir$sep$fileName');
  }

  // Prefer target/release over target/debug when running from repo or apps/flutter.
  var dir = Directory.current;
  for (var depth = 0; depth < 5; depth++) {
    final releaseCandidate = '${dir.path}${sep}target${sep}release$sep$fileName';
    if (File(releaseCandidate).existsSync()) {
      addIfNonEmpty(releaseCandidate);
    }
    final parent = dir.parent;
    if (parent.path == dir.path) {
      break;
    }
    dir = parent;
  }

  dir = Directory.current;
  for (var depth = 0; depth < 5; depth++) {
    final debugCandidate = '${dir.path}${sep}target${sep}debug$sep$fileName';
    if (File(debugCandidate).existsSync()) {
      addIfNonEmpty(debugCandidate);
    }
    final parent = dir.parent;
    if (parent.path == dir.path) {
      break;
    }
    dir = parent;
  }

  addIfNonEmpty(fileName);
  return result;
}

void _workerEntryPoint(List<Object?> initMessage) {
  final hostPort = initMessage[0] as SendPort;
  final explicitPath = initMessage[1] as String?;

  final _OpenedLibrary opened;
  final _NativeBindings bindings;
  try {
    opened = _loadCoreLibrary(explicitPath: explicitPath);
    bindings = _NativeBindings(opened.library);
  } catch (err) {
    hostPort.send(<Object?>['startup_error', err.toString()]);
    return;
  }

  final workerReceive = ReceivePort();
  hostPort.send(<Object?>['ready', workerReceive.sendPort, opened.resolvedPath]);

  var trackedHandle = 0;

  workerReceive.listen((Object? rawMsg) {
    if (rawMsg is! List<Object?> || rawMsg.length < 2) {
      return;
    }
    final requestId = rawMsg[0] as int;
    final command = rawMsg[1] as String;

    if (command == 'shutdown') {
      final handleArg = rawMsg.length > 2 ? (rawMsg[2] as int? ?? 0) : 0;
      final ackPort = rawMsg.length > 3 ? rawMsg[3] as SendPort? : null;
      final handleToClose = handleArg != 0 ? handleArg : trackedHandle;
      if (handleToClose != 0) {
        bindings.close(handleToClose);
        trackedHandle = 0;
      }
      ackPort?.send(true);
      workerReceive.close();
      return;
    }

    try {
      switch (command) {
        case 'version':
          final ver = bindings.takeString(bindings.version());
          hostPort.send(<Object?>[requestId, true, ver]);
          break;
        case 'open':
          final localDir = rawMsg[2] as String;
          final configDir = rawMsg[3] as String;
          final reply = _executeOpen(bindings, localDir, configDir);
          if (reply[0] == true) {
            final newHandle = reply[1] as int;
            if (trackedHandle != 0 && trackedHandle != newHandle) {
              bindings.close(trackedHandle);
            }
            trackedHandle = newHandle;
          }
          hostPort.send(<Object?>[requestId, ...reply]);
          break;
        case 'invoke':
          final handle = rawMsg[2] as int;
          final op = rawMsg[3] as String;
          final argsJson = rawMsg[4] as String;
          final reply = _executeInvoke(bindings, handle, op, argsJson);
          hostPort.send(<Object?>[requestId, ...reply]);
          break;
        case 'close':
          final handle = rawMsg[2] as int;
          if (handle != 0) {
            bindings.close(handle);
            if (trackedHandle == handle) {
              trackedHandle = 0;
            }
          }
          hostPort.send(<Object?>[requestId, true, null]);
          break;
        default:
          hostPort.send(<Object?>[
            requestId,
            false,
            'InvalidArgument',
            'Unknown worker command.',
            command,
          ]);
      }
    } catch (err) {
      hostPort.send(<Object?>[
        requestId,
        false,
        'Runtime',
        err.toString(),
        command,
      ]);
    }
  });
}

List<Object?> _runSingleInvoke(
  String? explicitPath,
  int handle,
  String op,
  String argsJson,
) {
  try {
    final opened = _loadCoreLibrary(explicitPath: explicitPath);
    final bindings = _NativeBindings(opened.library);
    return _executeInvoke(bindings, handle, op, argsJson);
  } catch (err) {
    return <Object?>[false, 'Runtime', err.toString(), op];
  }
}

List<Object?> _executeOpen(
  _NativeBindings bindings,
  String localDir,
  String configDir,
) {
  final localPtr = localDir.toNativeUtf8(allocator: calloc);
  final configPtr = configDir.toNativeUtf8(allocator: calloc);
  final errOutPtr = calloc<Pointer<Utf8>>();
  try {
    final handle = bindings.open(localPtr, configPtr, errOutPtr);
    final errRawPtr = errOutPtr.value;
    final errText = errRawPtr != nullptr ? bindings.takeString(errRawPtr) : '';
    if (handle != 0) {
      return <Object?>[true, handle];
    }
    return _parseErrorEnvelope(errText, 'open');
  } finally {
    calloc.free(localPtr);
    calloc.free(configPtr);
    calloc.free(errOutPtr);
  }
}

List<Object?> _executeInvoke(
  _NativeBindings bindings,
  int handle,
  String op,
  String argsJson,
) {
  final opPtr = op.toNativeUtf8(allocator: calloc);
  final argsPtr = argsJson.toNativeUtf8(allocator: calloc);
  try {
    final resPtr = bindings.invoke(handle, opPtr, argsPtr);
    final envelopeText = bindings.takeString(resPtr);
    return _parseInvokeEnvelope(envelopeText, op);
  } finally {
    calloc.free(opPtr);
    calloc.free(argsPtr);
  }
}

List<Object?> _parseInvokeEnvelope(String rawJson, String op) {
  if (rawJson.isEmpty) {
    return <Object?>[false, 'Runtime', 'Empty response envelope.', op];
  }
  final Object? decoded;
  try {
    decoded = jsonDecode(rawJson);
  } catch (_) {
    return <Object?>[false, 'InvalidJson', 'Malformed response envelope.', op];
  }
  if (decoded is! Map<String, dynamic>) {
    return <Object?>[false, 'InvalidJson', 'Malformed response envelope.', op];
  }
  if (decoded['ok'] == true) {
    return <Object?>[true, decoded['data']];
  }
  return <Object?>[
    false,
    decoded['kind']?.toString() ?? 'Runtime',
    decoded['message']?.toString() ?? '',
    op,
  ];
}

List<Object?> _parseErrorEnvelope(String rawJson, String op) {
  if (rawJson.isEmpty) {
    return <Object?>[false, 'Runtime', 'Failed to open runtime.', op];
  }
  try {
    final decoded = jsonDecode(rawJson);
    if (decoded is Map<String, dynamic>) {
      return <Object?>[
        false,
        decoded['kind']?.toString() ?? 'Runtime',
        decoded['message']?.toString() ?? rawJson,
        op,
      ];
    }
  } catch (_) {
    // Fall through to raw message.
  }
  return <Object?>[false, 'Runtime', rawJson, op];
}
