/// Canonical error categories emitted by the Rust core JSON envelope.
enum SeaowCoreErrorKind {
  signInRequired('SignInRequired'),
  premiumRequired('PremiumRequired'),
  authRejected('AuthRejected'),
  invalidArgument('InvalidArgument'),
  invalidJson('InvalidJson'),
  network('Network'),
  crypto('Crypto'),
  runtime('Runtime');

  const SeaowCoreErrorKind(this.wireName);

  final String wireName;

  /// Parses the exact `kind` string returned by `seaow_c_invoke`.
  static SeaowCoreErrorKind fromWire(String? raw) {
    switch (raw?.trim()) {
      case 'SignInRequired':
        return SeaowCoreErrorKind.signInRequired;
      case 'PremiumRequired':
        return SeaowCoreErrorKind.premiumRequired;
      case 'AuthRejected':
        return SeaowCoreErrorKind.authRejected;
      case 'InvalidArgument':
        return SeaowCoreErrorKind.invalidArgument;
      case 'InvalidJson':
        return SeaowCoreErrorKind.invalidJson;
      case 'Network':
        return SeaowCoreErrorKind.network;
      case 'Crypto':
        return SeaowCoreErrorKind.crypto;
      case 'Runtime':
      default:
        return SeaowCoreErrorKind.runtime;
    }
  }
}

/// Typed exception surfaced when `seaow_c_open` or `seaow_c_invoke` returns an
/// error envelope (`{"ok": false, "kind": ..., "message": ...}`).
class SeaowCoreException implements Exception {
  const SeaowCoreException({
    required this.kind,
    required this.message,
    this.op,
  });

  factory SeaowCoreException.fromEnvelope(
    Map<String, dynamic> envelope, {
    String? op,
  }) {
    final kindRaw = envelope['kind']?.toString();
    final messageRaw = envelope['message']?.toString().trim() ?? '';
    return SeaowCoreException(
      kind: SeaowCoreErrorKind.fromWire(kindRaw),
      message: messageRaw,
      op: op,
    );
  }

  final SeaowCoreErrorKind kind;
  final String message;
  final String? op;

  bool get isAuthError =>
      kind == SeaowCoreErrorKind.signInRequired ||
      kind == SeaowCoreErrorKind.authRejected;

  bool get isPremiumRequired => kind == SeaowCoreErrorKind.premiumRequired;

  bool get isNetworkError => kind == SeaowCoreErrorKind.network;

  @override
  String toString() {
    final opPart = op == null ? '' : '[$op] ';
    return 'SeaowCoreException($opPart${kind.wireName}: $message)';
  }
}
