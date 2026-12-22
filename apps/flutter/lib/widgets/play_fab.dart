import 'package:material_ui/material_ui.dart';

import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'seaow_icons.dart';
import 'seaow_motion.dart';

/// Alias supporting both [SeaowPlayFab] and [PlayFab] references cleanly.
typedef PlayFab = SeaowPlayFab;

/// Permanently circular Play/Pause action button across playing, paused, and
/// buffering states with tactile spring press, smooth icon morph, and optically
/// centered 50%-diameter Play triangle.
class SeaowPlayFab extends StatelessWidget {
  const SeaowPlayFab({
    super.key,
    required this.playing,
    required this.onPressed,
    this.buffering = false,
    this.size = 56.0,
    this.useContainerWhenPaused = false,
    this.enabled = true,
    this.elevation = 0.0,
    this.backgroundColor,
    this.foregroundColor,
    this.semanticLabel,
    this.tooltip,
  });

  static const double glyphSizeRatio = 0.50;
  static const Key materialKey = ValueKey<String>('play_fab_material');
  static const Key playGlyphKey = ValueKey<String>('play_fab_play_glyph');
  static const Key pauseGlyphKey = ValueKey<String>('play_fab_pause_glyph');
  static const Key bufferingSpinnerKey = ValueKey<String>(
    'play_fab_buffering_spinner',
  );

  final bool playing;
  final VoidCallback? onPressed;
  final bool buffering;
  final double size;
  final bool useContainerWhenPaused;
  final bool enabled;
  final double elevation;
  final Color? backgroundColor;
  final Color? foregroundColor;
  final String? semanticLabel;
  final String? tooltip;

  /// Computes the canonical glyph dimension (`50%` of button diameter).
  static double computeGlyphSize(double diameter) {
    final safe = diameter.isFinite && diameter >= 24.0 ? diameter : 56.0;
    return safe * glyphSizeRatio;
  }

  /// Computes the optical right shift applied to the Play triangle.
  static double computePlayOpticalOffset(double diameter) {
    return SeaowTypography.opticalPlayGlyphOffset(computeGlyphSize(diameter));
  }

  @override
  Widget build(BuildContext context) {
    final safeSize = size.isFinite && size >= 24.0 ? size : 56.0;
    final glyphSize = computeGlyphSize(safeSize);
    final scheme = Theme.of(context).colorScheme;
    final isContainerPaused = useContainerWhenPaused && !playing && !buffering;
    final bg =
        backgroundColor ??
        (isContainerPaused ? scheme.primaryContainer : scheme.primary);
    final fg =
        foregroundColor ??
        (isContainerPaused ? scheme.onPrimaryContainer : scheme.onPrimary);

    final Widget content;
    if (buffering) {
      content = SizedBox.square(
        key: bufferingSpinnerKey,
        dimension: safeSize * 0.44,
        child: CircularProgressIndicator(
          color: fg,
          strokeWidth: (safeSize * 0.045).clamp(2.0, 3.0),
          strokeCap: StrokeCap.round,
        ),
      );
    } else if (playing) {
      content = SeaowIcon(
        SeaowIcons.pause,
        key: pauseGlyphKey,
        size: glyphSize,
        color: fg,
      );
    } else {
      content = SeaowIcon(
        SeaowIcons.play,
        key: playGlyphKey,
        size: glyphSize,
        color: fg,
        applyOpticalPlayOffset: true,
      );
    }

    final canTap = enabled && onPressed != null;
    Widget button = SeaowPressableScale(
      enabled: canTap,
      pressedScale: 0.92,
      child: SizedBox.square(
        dimension: safeSize,
        child: ClipOval(
          clipBehavior: Clip.antiAlias,
          child: Material(
            key: materialKey,
            color: bg,
            elevation: elevation,
            shape: SeaowShapes.circleShape,
            clipBehavior: Clip.antiAlias,
            animationDuration: const Duration(milliseconds: 180),
            child: InkWell(
              customBorder: SeaowShapes.circleShape,
              onTap: canTap ? onPressed : null,
              splashColor: fg.withValues(alpha: 0.16),
              highlightColor: fg.withValues(alpha: 0.08),
              child: Center(
                child: TweenAnimationBuilder<double>(
                  key: ValueKey<String>('fab_icon_${buffering}_$playing'),
                  tween: Tween<double>(begin: 0.78, end: 1.0),
                  duration: const Duration(milliseconds: 180),
                  curve: Curves.easeOutBack,
                  builder: (BuildContext ctx, double scale, Widget? child) {
                    return Transform.scale(scale: scale, child: child);
                  },
                  child: content,
                ),
              ),
            ),
          ),
        ),
      ),
    );

    if (tooltip != null && tooltip!.isNotEmpty) {
      button = Tooltip(message: tooltip!, child: button);
    }

    return Semantics(
      button: true,
      enabled: canTap,
      label: semanticLabel,
      child: button,
    );
  }
}
