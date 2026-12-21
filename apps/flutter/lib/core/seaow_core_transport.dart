/// Abstract asynchronous transport for invoking Rust `seaowcore` operations.
///
/// Implemented by [FfiCoreTransport] (real background worker Isolate over
/// `dart:ffi`) and [FakeCoreTransport] (hermetic in-memory test double).
abstract class SeaowCoreTransport {
  bool get isDisposed;

  bool get isOpen;

  /// Returns the core crate SemVer string (`seaow_c_version`).
  Future<String> version();

  /// Opens or attaches to the shared runtime for `(localDir, configDir)`.
  Future<int> open({required String localDir, required String configDir});

  /// Invokes a core operation by name with optional JSON-serializable arguments.
  ///
  /// When [dedicatedIsolate] is `true`, long-blocking operations execute on an
  /// independent isolate using the same shared handle so they never delay other
  /// concurrent requests on the persistent worker isolate.
  Future<dynamic> invoke(
    String op, [
    Map<String, dynamic>? args,
    bool dedicatedIsolate = false,
  ]);

  /// Releases the currently open runtime handle without terminating the worker.
  Future<void> close();

  /// Releases any open handle and terminates the worker isolate permanently.
  ///
  /// Any subsequent call after [dispose] MUST throw [StateError].
  Future<void> dispose();
}
