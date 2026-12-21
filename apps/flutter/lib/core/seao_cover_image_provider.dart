import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';

import '../models/catalog.dart';
import 'protocol_constants.dart';
import 'seaow_core_bridge.dart';

/// Controlled exception surfaced when an offline cover cannot be decoded in RAM.
class SeaoCoverLoadException implements Exception {
  const SeaoCoverLoadException(this.reason);

  final String reason;

  @override
  String toString() => 'SeaoCoverLoadException($reason)';
}

typedef OfflineCoverLoader = Future<OfflineCoverBytes> Function(String coverUrl);

/// In-memory [ImageProvider] that loads base64 cover bytes from Rust
/// `read_offline_cover` and decodes them directly via [ui.ImmutableBuffer]
/// with zero temporary files written to disk.
@immutable
class SeaoCoverImageProvider extends ImageProvider<SeaoCoverImageProvider> {
  const SeaoCoverImageProvider({
    required this.coverRef,
    required this.loader,
    this.scale = 1.0,
    this.loaderKey,
  });

  factory SeaoCoverImageProvider.fromBridge({
    required SeaowCoreBridge bridge,
    required String coverRef,
    double scale = 1.0,
  }) {
    return SeaoCoverImageProvider(
      coverRef: coverRef,
      loader: bridge.readOfflineCover,
      scale: scale,
      loaderKey: bridge,
    );
  }

  final String coverRef;
  final OfflineCoverLoader loader;
  final double scale;
  final Object? loaderKey;

  /// Normalizes `seao://<ref>` down to `<ref>` while passing HTTPS URLs or
  /// 24-hex cover hashes through untouched.
  static String normalizeCoverRef(String raw) {
    final trimmed = raw.trim();
    if (trimmed.startsWith(ProtocolConstants.seaoCoverScheme)) {
      return trimmed.substring(ProtocolConstants.seaoCoverScheme.length).trim();
    }
    return trimmed;
  }

  @override
  Future<SeaoCoverImageProvider> obtainKey(ImageConfiguration configuration) {
    return SynchronousFuture<SeaoCoverImageProvider>(this);
  }

  @override
  ImageStreamCompleter loadImage(
    SeaoCoverImageProvider key,
    ImageDecoderCallback decode,
  ) {
    return MultiFrameImageStreamCompleter(
      codec: _loadAsync(key, decode),
      scale: key.scale,
      debugLabel: 'SeaoCoverImageProvider(${key.coverRef})',
      informationCollector: () => <DiagnosticsNode>[
        DiagnosticsProperty<ImageProvider>('Image provider', this),
        DiagnosticsProperty<SeaoCoverImageProvider>('Image key', key),
      ],
    );
  }

  Future<ui.Codec> _loadAsync(
    SeaoCoverImageProvider key,
    ImageDecoderCallback decode,
  ) async {
    try {
      final normalized = normalizeCoverRef(key.coverRef);
      if (normalized.isEmpty) {
        throw const SeaoCoverLoadException('Empty cover reference.');
      }
      final payload = await key.loader(normalized);
      final bytes = payload.tryDecodeBytes();
      if (bytes == null || bytes.isEmpty) {
        throw const SeaoCoverLoadException('Corrupt or empty cover payload.');
      }
      final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
      return await decode(buffer);
    } catch (error) {
      scheduleMicrotask(() {
        PaintingBinding.instance.imageCache.evict(key);
      });
      if (error is SeaoCoverLoadException) {
        rethrow;
      }
      throw SeaoCoverLoadException(error.toString());
    }
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is SeaoCoverImageProvider &&
            coverRef == other.coverRef &&
            scale == other.scale &&
            identical(loaderKey ?? loader, other.loaderKey ?? other.loader);
  }

  @override
  int get hashCode =>
      Object.hash(coverRef, scale, identityHashCode(loaderKey ?? loader));
}
