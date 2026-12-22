import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:material_ui/material_ui.dart';

import '../theme/contrast_scrim.dart';
import '../theme/seaow_colors.dart';

/// Cover-extracted atmospheric color palette used by living immersion surfaces
/// on Mobile Now Playing, Desktop Sanctuary, and Detail heroes.
@immutable
class SeaowCoverPalette {
  const SeaowCoverPalette({
    required this.darkCanvas,
    required this.lightCanvas,
    required this.topColor,
    required this.vibrantColor,
    required this.bottomColor,
    this.isLightTop = false,
    this.isLightBottom = false,
    this.isLightRight = false,
  });

  /// Deterministic warm Espresso/Crema palette derived from a track [hue]
  /// before live cover pixels finish decoding.
  factory SeaowCoverPalette.fromHue(double hue) {
    final safeHue = hue.isFinite ? (hue % 360.0 + 360.0) % 360.0 : 28.0;
    final secondaryHue = (safeHue + 34.0) % 360.0;
    final top = HSLColor.fromAHSL(1.0, safeHue, 0.56, 0.44).toColor();
    final vibrant = HSLColor.fromAHSL(1.0, safeHue, 0.68, 0.50).toColor();
    final bottom = HSLColor.fromAHSL(1.0, secondaryHue, 0.54, 0.38).toColor();
    final darkCanvas = mixColor(SeaowDarkColors.background, bottom, 0.16);
    final lightCanvas = mixColor(SeaowLightColors.background, top, 0.10);
    return SeaowCoverPalette(
      darkCanvas: darkCanvas,
      lightCanvas: lightCanvas,
      topColor: top,
      vibrantColor: vibrant,
      bottomColor: bottom,
    );
  }

  /// Derives a complete palette from a single sampled tint override (used in tests).
  factory SeaowCoverPalette.fromTint(Color tint) {
    final hsl = HSLColor.fromColor(tint);
    final vibrant = hsl
        .withSaturation((hsl.saturation * 1.25).clamp(0.35, 0.80))
        .withLightness(hsl.lightness.clamp(0.36, 0.58))
        .toColor();
    final bottom = hsl
        .withHue((hsl.hue + 28.0) % 360.0)
        .withSaturation((hsl.saturation * 1.1).clamp(0.28, 0.70))
        .withLightness(hsl.lightness.clamp(0.28, 0.48))
        .toColor();
    final lum = tint.computeLuminance();
    return SeaowCoverPalette(
      darkCanvas: mixColor(SeaowDarkColors.background, bottom, 0.18),
      lightCanvas: mixColor(SeaowLightColors.background, tint, 0.12),
      topColor: tint,
      vibrantColor: vibrant,
      bottomColor: bottom,
      isLightTop: lum > 0.42,
      isLightBottom: lum > 0.42,
      isLightRight: lum > 0.42,
    );
  }

  final Color darkCanvas;
  final Color lightCanvas;
  final Color topColor;
  final Color vibrantColor;
  final Color bottomColor;
  final bool isLightTop;
  final bool isLightBottom;
  final bool isLightRight;

  static SeaowCoverPalette lerp(
    SeaowCoverPalette a,
    SeaowCoverPalette b,
    double t,
  ) {
    final c = t.clamp(0.0, 1.0);
    return SeaowCoverPalette(
      darkCanvas: Color.lerp(a.darkCanvas, b.darkCanvas, c) ?? b.darkCanvas,
      lightCanvas: Color.lerp(a.lightCanvas, b.lightCanvas, c) ?? b.lightCanvas,
      topColor: Color.lerp(a.topColor, b.topColor, c) ?? b.topColor,
      vibrantColor:
          Color.lerp(a.vibrantColor, b.vibrantColor, c) ?? b.vibrantColor,
      bottomColor: Color.lerp(a.bottomColor, b.bottomColor, c) ?? b.bottomColor,
      isLightTop: c < 0.5 ? a.isLightTop : b.isLightTop,
      isLightBottom: c < 0.5 ? a.isLightBottom : b.isLightBottom,
      isLightRight: c < 0.5 ? a.isLightRight : b.isLightRight,
    );
  }
}

/// Fast 16x16 GPU-downsampled cover palette extractor with bounded RAM LRU cache.
class SeaowCoverPaletteExtractor {
  SeaowCoverPaletteExtractor._();

  static const int _sampleDim = 16;
  static const int _maxCachedPalettes = 48;
  static final Map<String, SeaowCoverPalette> _cache =
      <String, SeaowCoverPalette>{};
  static final Map<String, Future<SeaowCoverPalette>> _inFlight =
      <String, Future<SeaowCoverPalette>>{};

  static SeaowCoverPalette? getCached(String cacheKey) => _cache[cacheKey];

  static void clearForTest() {
    _cache.clear();
    _inFlight.clear();
  }

  /// Extracts a [SeaowCoverPalette] from [provider] by rendering it into a tiny
  /// 16x16 offscreen canvas (~1 KiB RGBA readback) and caching by [cacheKey].
  static Future<SeaowCoverPalette> extract(
    ImageProvider<Object> provider, {
    required String cacheKey,
    required double fallbackHue,
  }) {
    final existing = _cache[cacheKey];
    if (existing != null) {
      return Future<SeaowCoverPalette>.value(existing);
    }
    final pending = _inFlight[cacheKey];
    if (pending != null) {
      return pending;
    }
    final future = _extractInternal(
      provider,
      cacheKey: cacheKey,
      fallbackHue: fallbackHue,
    );
    _inFlight[cacheKey] = future;
    future.whenComplete(() {
      if (identical(_inFlight[cacheKey], future)) {
        _inFlight.remove(cacheKey);
      }
    });
    return future;
  }

  static Future<SeaowCoverPalette> _extractInternal(
    ImageProvider<Object> provider, {
    required String cacheKey,
    required double fallbackHue,
  }) async {
    final fallback = SeaowCoverPalette.fromHue(fallbackHue);
    final imageCompleter = Completer<ImageInfo?>();
    final stream = provider.resolve(ImageConfiguration.empty);
    late final ImageStreamListener listener;
    listener = ImageStreamListener(
      (ImageInfo info, bool _) {
        stream.removeListener(listener);
        if (!imageCompleter.isCompleted) {
          imageCompleter.complete(info);
        } else {
          info.dispose();
        }
      },
      onError: (Object _, StackTrace? _) {
        stream.removeListener(listener);
        if (!imageCompleter.isCompleted) {
          imageCompleter.complete(null);
        }
      },
    );
    stream.addListener(listener);

    ImageInfo? info;
    try {
      info = await imageCompleter.future.timeout(
        const Duration(seconds: 4),
        onTimeout: () {
          stream.removeListener(listener);
          return null;
        },
      );
      if (info == null) {
        return fallback;
      }
      final palette = await _sampleUiImage(info.image, fallback);
      _cache.remove(cacheKey);
      _cache[cacheKey] = palette;
      while (_cache.length > _maxCachedPalettes) {
        _cache.remove(_cache.keys.first);
      }
      return palette;
    } catch (_) {
      return fallback;
    } finally {
      info?.dispose();
    }
  }

  static Future<SeaowCoverPalette> _sampleUiImage(
    ui.Image source,
    SeaowCoverPalette fallback,
  ) async {
    final recorder = ui.PictureRecorder();
    final canvas = Canvas(recorder);
    final srcRect = Rect.fromLTWH(
      0.0,
      0.0,
      source.width.toDouble(),
      source.height.toDouble(),
    );
    const dstRect = Rect.fromLTWH(
      0.0,
      0.0,
      _sampleDim * 1.0,
      _sampleDim * 1.0,
    );
    canvas.drawImageRect(
      source,
      srcRect,
      dstRect,
      Paint()..filterQuality = FilterQuality.low,
    );
    final picture = recorder.endRecording();
    ui.Image? tiny;
    try {
      tiny = await picture.toImage(_sampleDim, _sampleDim);
      final data = await tiny.toByteData(format: ui.ImageByteFormat.rawRgba);
      if (data == null || data.lengthInBytes < _sampleDim * _sampleDim * 4) {
        return fallback;
      }
      return _quantizeRgba(data.buffer.asUint8List(), fallback);
    } finally {
      picture.dispose();
      tiny?.dispose();
    }
  }

  static SeaowCoverPalette _quantizeRgba(
    List<int> rgba,
    SeaowCoverPalette fallback,
  ) {
    var topR = 0.0, topG = 0.0, topB = 0.0, topW = 0.0;
    var botR = 0.0, botG = 0.0, botB = 0.0, botW = 0.0;
    var rightLum = 0.0, rightN = 0;
    var bestScore = -1.0;
    Color? bestVibrant;

    for (var y = 0; y < _sampleDim; y++) {
      for (var x = 0; x < _sampleDim; x++) {
        final idx = (y * _sampleDim + x) * 4;
        final a = rgba[idx + 3];
        if (a < 128) continue;
        final r = rgba[idx];
        final g = rgba[idx + 1];
        final b = rgba[idx + 2];
        final color = Color.fromARGB(255, r, g, b);
        final hsl = HSLColor.fromColor(color);
        final lum = color.computeLuminance();

        if (y < _sampleDim ~/ 2) {
          topR += r;
          topG += g;
          topB += b;
          topW += 1.0;
        } else {
          botR += r;
          botG += g;
          botB += b;
          botW += 1.0;
        }
        if (x >= _sampleDim ~/ 2) {
          rightLum += lum;
          rightN++;
        }

        // Prefer saturated, mid-luminance colors for living immersion orbs.
        final midness = 1.0 - (hsl.lightness - 0.50).abs() * 1.6;
        final score = hsl.saturation * math.max(0.05, midness);
        if (score > bestScore && hsl.saturation > 0.16) {
          bestScore = score;
          bestVibrant = hsl
              .withSaturation(hsl.saturation.clamp(0.42, 0.82))
              .withLightness(hsl.lightness.clamp(0.36, 0.58))
              .toColor();
        }
      }
    }

    if (topW <= 0.0 || botW <= 0.0) {
      return fallback;
    }

    final avgTop = Color.fromARGB(
      255,
      (topR / topW).round().clamp(0, 255),
      (topG / topW).round().clamp(0, 255),
      (topB / topW).round().clamp(0, 255),
    );
    final avgBot = Color.fromARGB(
      255,
      (botR / botW).round().clamp(0, 255),
      (botG / botW).round().clamp(0, 255),
      (botB / botW).round().clamp(0, 255),
    );
    final vibrant = bestVibrant ??
        HSLColor.fromColor(avgTop)
            .withSaturation(0.55)
            .withLightness(0.48)
            .toColor();
    final secondary = HSLColor.fromColor(avgBot)
        .withSaturation(
          math.max(0.36, HSLColor.fromColor(avgBot).saturation).clamp(0.36, 0.78),
        )
        .withLightness(
          HSLColor.fromColor(avgBot).lightness.clamp(0.30, 0.52),
        )
        .toColor();

    final darkCanvas = mixColor(SeaowDarkColors.background, avgBot, 0.22);
    final lightCanvas = mixColor(SeaowLightColors.background, avgTop, 0.12);

    return SeaowCoverPalette(
      darkCanvas: darkCanvas,
      lightCanvas: lightCanvas,
      topColor: avgTop,
      vibrantColor: vibrant,
      bottomColor: secondary,
      isLightTop: avgTop.computeLuminance() > 0.40,
      isLightBottom: avgBot.computeLuminance() > 0.40,
      isLightRight: rightN > 0 && (rightLum / rightN) > 0.40,
    );
  }
}
