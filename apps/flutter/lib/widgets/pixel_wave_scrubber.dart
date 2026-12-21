import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../state/player_helpers.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';

/// Computes clamped progress in `[0.0, 1.0]`, guarding against `NaN`,
/// `Infinity`, `duration <= 0`, negative positions, and overrun positions.
double computeWaveScrubberProgress(double position, double duration) {
  if (!position.isFinite || !duration.isFinite || duration <= 0.0) {
    return 0.0;
  }
  if (position <= 0.0) {
    return 0.0;
  }
  if (position >= duration) {
    return 1.0;
  }
  final ratio = position / duration;
  if (!ratio.isFinite) {
    return 0.0;
  }
  return ratio.clamp(0.0, 1.0);
}

/// Converts a normalized horizontal ratio `[0.0, 1.0]` into clamped seek seconds.
double computeSeekSecondsFromRatio(double ratio, double duration) {
  if (!ratio.isFinite || !duration.isFinite || duration <= 0.0) {
    return 0.0;
  }
  return ratio.clamp(0.0, 1.0) * duration;
}

/// Builds a fixed-wavelength cubic-Bezier sinusoidal waveform [Path].
/// Returns a flat horizontal line when [amplitude] is at or below `0.001`.
Path buildPixelWaveSinusoidalPath({
  required double width,
  required double centerY,
  required double period,
  required double amplitude,
  required double phaseOffset,
}) {
  if (!width.isFinite || width <= 0.0 || !centerY.isFinite) {
    return Path();
  }
  final safeAmp = amplitude.isFinite ? math.max(0.0, amplitude) : 0.0;
  if (safeAmp <= 0.001) {
    return Path()
      ..moveTo(0.0, centerY)
      ..lineTo(width, centerY);
  }
  final safePeriod = period.isFinite && period >= 8.0 ? period : 24.0;
  final half = safePeriod / 2.0;
  final safePhase = phaseOffset.isFinite ? (phaseOffset % safePeriod) : 0.0;
  final startX = -safePhase;
  final totalCycles = ((width + safePeriod * 2.0) / safePeriod).ceil() + 1;

  final path = Path()..moveTo(startX, centerY);
  for (var i = 0; i < totalCycles; i++) {
    final x0 = startX + i * safePeriod;
    final xMid = x0 + half;
    final x1 = x0 + safePeriod;
    path.cubicTo(
      x0 + half * 0.42,
      centerY - safeAmp,
      x0 + half * 0.58,
      centerY - safeAmp,
      xMid,
      centerY,
    );
    path.cubicTo(
      xMid + half * 0.42,
      centerY + safeAmp,
      xMid + half * 0.58,
      centerY + safeAmp,
      x1,
      centerY,
    );
  }
  return path;
}

/// Expressive animated sinusoidal progress scrubber with vertical pill thumb
/// in full mode and slim thumb-free wave in mini mode.
class PixelWaveScrubber extends StatefulWidget {
  const PixelWaveScrubber({
    super.key,
    required this.positionSeconds,
    required this.durationSeconds,
    required this.playing,
    this.buffering = false,
    this.onSeek,
    this.onSeekPreview,
    this.mini = false,
    this.interactiveInMini = false,
    this.showTimestamps = false,
    this.height,
    this.activeColor,
    this.trackColor,
    this.thumbColor,
    this.semanticLabel,
  });

  static const double wavelength = 24.0;
  static const Duration phaseCycleDuration = Duration(milliseconds: 1600);
  static const Duration amplitudeSettleDuration = Duration(milliseconds: 360);
  static const double fullTouchHeight = 44.0;
  static const double miniHeight = 10.0;
  static const double fullAmplitude = 4.8;
  static const double miniAmplitude = 2.5;
  static const double fullStrokeWidth = 3.2;
  static const double miniStrokeWidth = 2.2;
  static const double thumbGap = 6.0;
  static const Size restingThumbSize = Size(4.0, 16.0);
  static const Size draggingThumbSize = Size(5.0, 20.0);
  static const Key canvasKey = ValueKey<String>('pixel_wave_scrubber_canvas');

  final double positionSeconds;
  final double durationSeconds;
  final bool playing;
  final bool buffering;
  final ValueChanged<double>? onSeek;
  final ValueChanged<double>? onSeekPreview;
  final bool mini;
  final bool interactiveInMini;
  final bool showTimestamps;
  final double? height;
  final Color? activeColor;
  final Color? trackColor;
  final Color? thumbColor;
  final String? semanticLabel;

  @override
  State<PixelWaveScrubber> createState() => _PixelWaveScrubberState();
}

class _PixelWaveScrubberState extends State<PixelWaveScrubber>
    with TickerProviderStateMixin {
  late final AnimationController _phaseController;
  late final AnimationController _amplitudeController;
  late final Listenable _repaintListenable;

  bool _isDragging = false;
  double _dragFraction = 0.0;

  bool get _isWaveActive => widget.playing && !widget.buffering;

  double get _safeDuration =>
      widget.durationSeconds.isFinite && widget.durationSeconds > 0.0
      ? widget.durationSeconds
      : 0.0;

  bool get _canInteract =>
      (!widget.mini || widget.interactiveInMini) &&
      _safeDuration > 0.0 &&
      (widget.onSeek != null || widget.onSeekPreview != null);

  @override
  void initState() {
    super.initState();
    _phaseController = AnimationController(
      vsync: this,
      duration: PixelWaveScrubber.phaseCycleDuration,
    );
    _amplitudeController = AnimationController(
      vsync: this,
      duration: PixelWaveScrubber.amplitudeSettleDuration,
      value: _isWaveActive ? 1.0 : 0.0,
    );
    _repaintListenable = Listenable.merge(<Listenable>[
      _phaseController,
      _amplitudeController,
    ]);
    if (_isWaveActive) {
      unawaited(_phaseController.repeat());
    }
  }

  @override
  void didUpdateWidget(covariant PixelWaveScrubber oldWidget) {
    super.didUpdateWidget(oldWidget);
    final wasActive = oldWidget.playing && !oldWidget.buffering;
    if (_isWaveActive && !wasActive) {
      unawaited(_phaseController.repeat());
      unawaited(
        _amplitudeController.animateTo(1.0, curve: Curves.easeOutCubic),
      );
    } else if (!_isWaveActive && wasActive) {
      _phaseController.stop();
      unawaited(
        _amplitudeController.animateTo(0.0, curve: Curves.easeOutCubic),
      );
    }
    if (!_canInteract && _isDragging) {
      _isDragging = false;
    }
  }

  @override
  void dispose() {
    _phaseController.dispose();
    _amplitudeController.dispose();
    super.dispose();
  }

  double _ratioForDx(double dx, double width) {
    if (!dx.isFinite || !width.isFinite || width <= 0.0) {
      return 0.0;
    }
    return (dx / width).clamp(0.0, 1.0);
  }

  void _stepSeek(double deltaSeconds) {
    final duration = _safeDuration;
    if (duration <= 0.0 || widget.onSeek == null) {
      return;
    }
    final current =
        computeWaveScrubberProgress(widget.positionSeconds, duration) *
        duration;
    final target = (current + deltaSeconds).clamp(0.0, duration);
    widget.onSeek!(target);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final effectiveHeight =
        widget.height ??
        (widget.mini
            ? PixelWaveScrubber.miniHeight
            : PixelWaveScrubber.fullTouchHeight);
    final safeHeight = effectiveHeight.isFinite && effectiveHeight > 0.0
        ? effectiveHeight
        : (widget.mini
              ? PixelWaveScrubber.miniHeight
              : PixelWaveScrubber.fullTouchHeight);
    final activeColor = widget.activeColor ?? scheme.primary;
    final trackColor = widget.trackColor ?? ext.waveTrack;
    final thumbColor = widget.thumbColor ?? scheme.primary;

    final liveProgress = computeWaveScrubberProgress(
      widget.positionSeconds,
      widget.durationSeconds,
    );
    final activeProgress = _isDragging ? _dragFraction : liveProgress;
    final canInteract = _canInteract;

    Widget scrubber = SizedBox(
      height: safeHeight,
      width: double.infinity,
      child: LayoutBuilder(
        builder: (BuildContext context, BoxConstraints constraints) {
          final width =
              constraints.maxWidth.isFinite && constraints.maxWidth > 0.0
              ? constraints.maxWidth
              : 1.0;

          final painted = CustomPaint(
            key: PixelWaveScrubber.canvasKey,
            size: Size(width, safeHeight),
            painter: PixelWaveScrubberPainter(
              progress: activeProgress,
              mini: widget.mini,
              isDragging: _isDragging,
              isWaveActive: _isWaveActive,
              phaseAnimation: _phaseController,
              amplitudeAnimation: _amplitudeController,
              activeColor: activeColor,
              trackColor: trackColor,
              thumbColor: thumbColor,
              repaint: _repaintListenable,
            ),
          );

          if (!canInteract) {
            return painted;
          }

          return MouseRegion(
            cursor: _isDragging
                ? SystemMouseCursors.grabbing
                : SystemMouseCursors.click,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTapUp: (TapUpDetails details) {
                final ratio = _ratioForDx(details.localPosition.dx, width);
                widget.onSeek?.call(
                  computeSeekSecondsFromRatio(ratio, _safeDuration),
                );
              },
              onHorizontalDragStart: (DragStartDetails details) {
                final ratio = _ratioForDx(details.localPosition.dx, width);
                setState(() {
                  _isDragging = true;
                  _dragFraction = ratio;
                });
                widget.onSeekPreview?.call(
                  computeSeekSecondsFromRatio(ratio, _safeDuration),
                );
              },
              onHorizontalDragUpdate: (DragUpdateDetails details) {
                final ratio = _ratioForDx(details.localPosition.dx, width);
                setState(() {
                  _dragFraction = ratio;
                });
                widget.onSeekPreview?.call(
                  computeSeekSecondsFromRatio(ratio, _safeDuration),
                );
              },
              onHorizontalDragEnd: (DragEndDetails _) {
                final target = computeSeekSecondsFromRatio(
                  _dragFraction,
                  _safeDuration,
                );
                setState(() {
                  _isDragging = false;
                });
                widget.onSeek?.call(target);
              },
              onHorizontalDragCancel: () {
                setState(() {
                  _isDragging = false;
                });
              },
              child: painted,
            ),
          );
        },
      ),
    );

    if (!widget.mini || widget.interactiveInMini) {
      final canStep = canInteract && widget.onSeek != null;
      final stepFraction = _safeDuration > 0.0
          ? (5.0 / _safeDuration).clamp(0.01, 1.0)
          : 0.0;
      final incPct = ((activeProgress + stepFraction).clamp(0.0, 1.0) * 100)
          .round();
      final decPct = ((activeProgress - stepFraction).clamp(0.0, 1.0) * 100)
          .round();
      scrubber = Semantics(
        slider: true,
        enabled: canInteract,
        label: widget.semanticLabel,
        value: '${(activeProgress * 100).round()}%',
        increasedValue: canStep ? '$incPct%' : null,
        decreasedValue: canStep ? '$decPct%' : null,
        onIncrease: canStep ? () => _stepSeek(5.0) : null,
        onDecrease: canStep ? () => _stepSeek(-5.0) : null,
        child: scrubber,
      );
    }

    if (widget.showTimestamps && !widget.mini) {
      final tsStyle = SeaowTypography.timestamp.copyWith(
        color: scheme.onSurfaceVariant,
      );
      return Column(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          scrubber,
          const SizedBox(height: 2.0),
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: <Widget>[
              Text(
                formatDurationSeconds(activeProgress * _safeDuration),
                style: tsStyle,
              ),
              Text(formatDurationSeconds(_safeDuration), style: tsStyle),
            ],
          ),
        ],
      );
    }

    return scrubber;
  }
}

/// CustomPainter for [PixelWaveScrubber] repainting via merged animation ticks.
class PixelWaveScrubberPainter extends CustomPainter {
  PixelWaveScrubberPainter({
    required this.progress,
    required this.mini,
    required this.isDragging,
    required this.isWaveActive,
    required this.phaseAnimation,
    required this.amplitudeAnimation,
    required this.activeColor,
    required this.trackColor,
    required this.thumbColor,
    required Listenable repaint,
  }) : super(repaint: repaint);

  final double progress;
  final bool mini;
  final bool isDragging;
  final bool isWaveActive;
  final Animation<double> phaseAnimation;
  final Animation<double> amplitudeAnimation;
  final Color activeColor;
  final Color trackColor;
  final Color thumbColor;

  double get currentPhaseFraction => phaseAnimation.value;

  double get currentAmplitudeFactor => amplitudeAnimation.value;

  double get currentAmplitudePx =>
      (mini ? PixelWaveScrubber.miniAmplitude : PixelWaveScrubber.fullAmplitude) *
      currentAmplitudeFactor;

  Size? get currentThumbSize => mini
      ? null
      : (isDragging
            ? PixelWaveScrubber.draggingThumbSize
            : PixelWaveScrubber.restingThumbSize);

  @override
  void paint(Canvas canvas, Size size) {
    if (!size.width.isFinite ||
        !size.height.isFinite ||
        size.width <= 0.0 ||
        size.height <= 0.0) {
      return;
    }
    final w = size.width;
    final centerY = size.height / 2.0;
    final safeProgress = progress.isFinite ? progress.clamp(0.0, 1.0) : 0.0;
    final playedX = (w * safeProgress).clamp(0.0, w);
    final strokeWidth = mini
        ? PixelWaveScrubber.miniStrokeWidth
        : PixelWaveScrubber.fullStrokeWidth;
    final amp = currentAmplitudePx;
    final phaseOffset = currentPhaseFraction * PixelWaveScrubber.wavelength;

    final trackPaint = Paint()
      ..color = trackColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..isAntiAlias = true;
    final wavePaint = Paint()
      ..color = activeColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..isAntiAlias = true;

    if (mini) {
      if (playedX < w) {
        canvas.drawLine(Offset(playedX, centerY), Offset(w, centerY), trackPaint);
      }
      if (playedX > 0.0) {
        canvas.save();
        canvas.clipRect(Rect.fromLTWH(0.0, 0.0, playedX, size.height));
        canvas.drawPath(
          buildPixelWaveSinusoidalPath(
            width: w,
            centerY: centerY,
            period: PixelWaveScrubber.wavelength,
            amplitude: amp,
            phaseOffset: phaseOffset,
          ),
          wavePaint,
        );
        canvas.restore();
      }
      return;
    }

    final thumbSize = currentThumbSize!;
    final halfThumbW = thumbSize.width / 2.0;
    final thumbCenterX = playedX
        .clamp(halfThumbW, math.max(halfThumbW, w - halfThumbW))
        .toDouble();
    final remainStart = math.min(
      w,
      thumbCenterX + halfThumbW + PixelWaveScrubber.thumbGap,
    );
    final waveEnd = math.max(
      0.0,
      thumbCenterX - halfThumbW - PixelWaveScrubber.thumbGap,
    );

    if (remainStart < w - strokeWidth * 0.5) {
      canvas.drawLine(
        Offset(remainStart, centerY),
        Offset(w, centerY),
        trackPaint,
      );
    }

    if (waveEnd > 0.0) {
      canvas.save();
      canvas.clipRect(Rect.fromLTWH(0.0, 0.0, waveEnd, size.height));
      canvas.drawPath(
        buildPixelWaveSinusoidalPath(
          width: w,
          centerY: centerY,
          period: PixelWaveScrubber.wavelength,
          amplitude: amp,
          phaseOffset: phaseOffset,
        ),
        wavePaint,
      );
      canvas.restore();
    }

    final thumbRect = Rect.fromCenter(
      center: Offset(thumbCenterX, centerY),
      width: thumbSize.width,
      height: thumbSize.height,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        thumbRect,
        const Radius.circular(SeaowShapes.full),
      ),
      Paint()
        ..color = thumbColor
        ..style = PaintingStyle.fill
        ..isAntiAlias = true,
    );
  }

  @override
  bool shouldRepaint(covariant PixelWaveScrubberPainter oldDelegate) {
    return progress != oldDelegate.progress ||
        mini != oldDelegate.mini ||
        isDragging != oldDelegate.isDragging ||
        isWaveActive != oldDelegate.isWaveActive ||
        activeColor != oldDelegate.activeColor ||
        trackColor != oldDelegate.trackColor ||
        thumbColor != oldDelegate.thumbColor;
  }
}
