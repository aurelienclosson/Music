import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import 'cover_palette_extractor.dart';
import 'seaow_artwork.dart';

/// Living GPU-accelerated atmospheric immersion backdrop inspired by Seaow's
/// signature `NowPlayingBackdrop`: extracts real cover colors, cross-fades
/// smoothly over 700ms across track changes, and animates three counter-flowing
/// soft radial orbs while playback is active (zero offscreen blur FBOs, zero
/// banding/pixelation, WCAG AA protective veil).
class SeaowAnimatedImmersionBackdrop extends StatefulWidget {
  const SeaowAnimatedImmersionBackdrop({
    super.key,
    required this.seedId,
    required this.hue,
    required this.playing,
    required this.isDark,
    this.buffering = false,
    this.coverUrl,
    this.bridge,
    this.coverTintOverride,
    this.isDesktop = false,
    this.scrimStrength = 1.0,
  });

  static const Key backdropKey = ValueKey<String>(
    'seaow_animated_immersion_backdrop',
  );

  final String seedId;
  final double hue;
  final bool playing;
  final bool buffering;
  final bool isDark;
  final String? coverUrl;
  final SeaowCoreBridge? bridge;
  final Color? coverTintOverride;
  final bool isDesktop;
  final double scrimStrength;

  @override
  State<SeaowAnimatedImmersionBackdrop> createState() =>
      _SeaowAnimatedImmersionBackdropState();
}

class _SeaowAnimatedImmersionBackdropState
    extends State<SeaowAnimatedImmersionBackdrop>
    with TickerProviderStateMixin {
  late final AnimationController _driftController;
  late final AnimationController _paletteTransition;

  late SeaowCoverPalette _fromPalette;
  late SeaowCoverPalette _targetPalette;
  String? _activeExtractionKey;

  bool get _shouldAnimate => widget.playing && !widget.buffering;

  @override
  void initState() {
    super.initState();
    _driftController = AnimationController(
      vsync: this,
      duration: const Duration(seconds: 28),
    );
    _paletteTransition = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 700),
      value: 1.0,
    );
    _fromPalette = _resolveInitialPalette();
    _targetPalette = _fromPalette;
    _triggerCoverExtraction();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncMotionState();
  }

  @override
  void didUpdateWidget(covariant SeaowAnimatedImmersionBackdrop oldWidget) {
    super.didUpdateWidget(oldWidget);
    final identityChanged =
        oldWidget.coverUrl != widget.coverUrl ||
        oldWidget.seedId != widget.seedId ||
        oldWidget.coverTintOverride != widget.coverTintOverride;
    if (identityChanged) {
      _transitionToPalette(_resolveInitialPalette());
      _triggerCoverExtraction();
    }
    if (oldWidget.playing != widget.playing ||
        oldWidget.buffering != widget.buffering) {
      _syncMotionState();
    }
  }

  @override
  void dispose() {
    _driftController.dispose();
    _paletteTransition.dispose();
    super.dispose();
  }

  void _syncMotionState() {
    final reducedMotion =
        MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (_shouldAnimate && !reducedMotion) {
      if (!_driftController.isAnimating) {
        unawaited(_driftController.repeat());
      }
    } else if (_driftController.isAnimating) {
      _driftController.stop(canceled: false);
    }
  }

  SeaowCoverPalette _resolveInitialPalette() {
    if (widget.coverTintOverride != null) {
      return SeaowCoverPalette.fromTint(widget.coverTintOverride!);
    }
    final key = _cacheKey();
    if (key != null) {
      final cached = SeaowCoverPaletteExtractor.getCached(key);
      if (cached != null) {
        return cached;
      }
    }
    return SeaowCoverPalette.fromHue(widget.hue);
  }

  String? _cacheKey() {
    final trimmed = widget.coverUrl?.trim() ?? '';
    if (trimmed.isEmpty) {
      return null;
    }
    return SeaowArtwork.upgradeCoverUrlHiRes(
      trimmed,
      targetPx: SeaowArtwork.thumbBucketPx,
    );
  }

  void _transitionToPalette(SeaowCoverPalette next) {
    _fromPalette = _currentPalette();
    _targetPalette = next;
    _paletteTransition
      ..value = 0.0
      ..animateTo(1.0, curve: Curves.easeInOutCubic);
  }

  SeaowCoverPalette _currentPalette() {
    return SeaowCoverPalette.lerp(
      _fromPalette,
      _targetPalette,
      Curves.easeInOutCubic.transform(_paletteTransition.value),
    );
  }

  void _triggerCoverExtraction() {
    if (widget.coverTintOverride != null) {
      return;
    }
    final key = _cacheKey();
    if (key == null) {
      _activeExtractionKey = null;
      return;
    }
    _activeExtractionKey = key;
    if (SeaowCoverPaletteExtractor.getCached(key) != null) {
      return;
    }
    final provider = SeaowArtwork.resolvePaletteImageProvider(
      coverUrl: widget.coverUrl,
      bridge: widget.bridge,
    );
    if (provider == null) {
      return;
    }
    unawaited(
      SeaowCoverPaletteExtractor.extract(
        provider,
        cacheKey: key,
        fallbackHue: widget.hue,
      ).then((SeaowCoverPalette extracted) {
        if (!mounted || _activeExtractionKey != key) {
          return;
        }
        _transitionToPalette(extracted);
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return IgnorePointer(
      child: RepaintBoundary(
        key: SeaowAnimatedImmersionBackdrop.backdropKey,
        child: AnimatedBuilder(
          animation: Listenable.merge(<Listenable>[
            _driftController,
            _paletteTransition,
          ]),
          builder: (BuildContext context, Widget? _) {
            final palette = _currentPalette();
            return CustomPaint(
              painter: _LivingImmersionPainter(
                palette: palette,
                surfaceColor: scheme.surface,
                phase: _driftController.value,
                isDark: widget.isDark,
                isDesktop: widget.isDesktop,
                scrimStrength: widget.scrimStrength,
              ),
              child: const SizedBox.expand(),
            );
          },
        ),
      ),
    );
  }
}

class _LivingImmersionPainter extends CustomPainter {
  const _LivingImmersionPainter({
    required this.palette,
    required this.surfaceColor,
    required this.phase,
    required this.isDark,
    required this.isDesktop,
    required this.scrimStrength,
  });

  final SeaowCoverPalette palette;
  final Color surfaceColor;
  final double phase;
  final bool isDark;
  final bool isDesktop;
  final double scrimStrength;

  @override
  void paint(Canvas canvas, Size size) {
    if (size.isEmpty) {
      return;
    }
    final rect = Offset.zero & size;
    final canvasBase = isDark ? palette.darkCanvas : palette.lightCanvas;
    canvas.drawRect(rect, Paint()..color = canvasBase);

    final angle = phase * 2.0 * math.pi;
    final w = size.width;
    final h = size.height;
    final maxDim = math.max(w, h);

    // 1. Static soft atmospheric color field anchored to cover zones.
    final effectiveTop = (isDark && palette.isLightTop)
        ? Color.lerp(palette.topColor, canvasBase, 0.52)!
        : palette.topColor;
    final topFieldAlpha = isDark
        ? (palette.isLightTop ? 0.20 : 0.42)
        : 0.24;
    _drawOrb(
      canvas,
      center: Offset(w * 0.24, h * 0.18),
      radius: maxDim * 0.85,
      color: effectiveTop.withValues(alpha: topFieldAlpha),
    );

    // 2. Orb A — counter-flowing top-left vibrant aura (Lissajous harmonic 1:2).
    final orbAX = w * (0.20 + 0.14 * math.sin(angle));
    final orbAY = h * (0.26 + 0.10 * math.cos(angle * 2.0));
    final orbARadius = maxDim * ((isDesktop ? 0.82 : 0.64) + 0.09 * math.sin(angle));
    final orbAAlpha = isDark
        ? (isDesktop ? (palette.isLightTop ? 0.22 : 0.36) : 0.50)
        : (isDesktop ? 0.22 : 0.30);
    _drawOrb(
      canvas,
      center: Offset(orbAX, orbAY),
      radius: orbARadius,
      color: palette.vibrantColor.withValues(alpha: orbAAlpha),
    );

    // 3. Orb B — counter-flowing bottom-right deep secondary aura.
    final orbBX = w * (0.80 - 0.15 * math.cos(angle));
    final orbBY = h * (0.76 - 0.12 * math.sin(angle));
    final orbBRadius = maxDim * ((isDesktop ? 0.88 : 0.72) + 0.08 * math.cos(angle * 2.0));
    final orbBAlpha = isDark
        ? (isDesktop ? (palette.isLightTop ? 0.22 : 0.34) : 0.52)
        : (isDesktop ? 0.22 : 0.32);
    _drawOrb(
      canvas,
      center: Offset(orbBX, orbBY),
      radius: orbBRadius,
      color: palette.bottomColor.withValues(alpha: orbBAlpha),
    );

    // 4. Orb C — upper-right warm breathing luminous halo.
    final orbCX = w * (0.72 + 0.10 * math.sin(angle * 2.0 + 1.1));
    final orbCY = h * (0.22 + 0.08 * math.cos(angle + 0.6));
    final orbCRadius = maxDim * ((isDesktop ? 0.68 : 0.50) + 0.06 * math.cos(angle));
    final orbCAlpha = isDark
        ? (isDesktop ? (palette.isLightTop ? 0.14 : 0.24) : 0.28)
        : (isDesktop ? 0.15 : 0.18);
    _drawOrb(
      canvas,
      center: Offset(orbCX, orbCY),
      radius: orbCRadius,
      color: Color.lerp(effectiveTop, palette.vibrantColor, 0.5)!
          .withValues(alpha: orbCAlpha),
    );

    // 5. Seamless protective readability veil (vertical on Mobile, horizontal on Desktop).
    final s = scrimStrength.clamp(0.0, 1.0);
    if (s > 0.0) {
      final veil = isDesktop
          ? LinearGradient(
              begin: Alignment.centerLeft,
              end: Alignment.centerRight,
              stops: const <double>[0.0, 0.36, 0.74, 1.0],
              colors: <Color>[
                canvasBase.withValues(alpha: (isDark ? 0.18 : 0.12) * s),
                canvasBase.withValues(alpha: (isDark ? 0.52 : 0.54) * s),
                surfaceColor.withValues(alpha: (isDark ? 0.78 : 0.82) * s),
                surfaceColor.withValues(alpha: (isDark ? 0.88 : 0.90) * s),
              ],
            )
          : LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              stops: const <double>[0.0, 0.38, 0.68, 1.0],
              colors: <Color>[
                canvasBase.withValues(
                  alpha: (palette.isLightTop && isDark ? 0.42 : 0.22) * s,
                ),
                Colors.transparent,
                canvasBase.withValues(
                  alpha: (palette.isLightBottom && isDark ? 0.76 : 0.66) * s,
                ),
                Color.lerp(canvasBase, surfaceColor, 0.65)!
                    .withValues(alpha: 0.92 * s),
              ],
            );
      canvas.drawRect(rect, Paint()..shader = veil.createShader(rect));
    }
  }

  void _drawOrb(
    Canvas canvas, {
    required Offset center,
    required double radius,
    required Color color,
  }) {
    if (radius <= 1.0) return;
    final paint = Paint()
      ..shader = RadialGradient(
        stops: const <double>[0.0, 0.45, 0.78, 1.0],
        colors: <Color>[
          color,
          color.withValues(alpha: color.a * 0.58),
          color.withValues(alpha: color.a * 0.16),
          color.withValues(alpha: 0.0),
        ],
      ).createShader(Rect.fromCircle(center: center, radius: radius));
    canvas.drawCircle(center, radius, paint);
  }

  @override
  bool shouldRepaint(covariant _LivingImmersionPainter oldDelegate) {
    return oldDelegate.phase != phase ||
        oldDelegate.palette != palette ||
        oldDelegate.surfaceColor != surfaceColor ||
        oldDelegate.isDark != isDark ||
        oldDelegate.isDesktop != isDesktop ||
        oldDelegate.scrimStrength != scrimStrength;
  }
}
