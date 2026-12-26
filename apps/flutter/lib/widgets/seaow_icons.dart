import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/seaow_colors.dart';
import '../theme/seaow_typography.dart';
import 'seaow_icon_painters.dart';

export 'seaow_icon_painters.dart';

/// Canonical icon glyph aliases for uniform usage across shared, Mobile, and
/// Desktop widgets.
abstract final class SeaowIcons {
  static const SeaowIconGlyph play = SeaowIconGlyph.play;
  static const SeaowIconGlyph pause = SeaowIconGlyph.pause;
  static const SeaowIconGlyph lyrics = SeaowIconGlyph.lyrics;
  static const SeaowIconGlyph downloadDone = SeaowIconGlyph.downloadDone;
  static const SeaowIconGlyph playlistDone = SeaowIconGlyph.playlistDone;
  static const SeaowIconGlyph listenTogether = SeaowIconGlyph.listenTogether;
  static const SeaowIconGlyph heartFilled = SeaowIconGlyph.heartFilled;
  static const SeaowIconGlyph heartOutline = SeaowIconGlyph.heartOutline;
  static const SeaowIconGlyph playlistAdd = SeaowIconGlyph.playlistAdd;
  static const SeaowIconGlyph queue = SeaowIconGlyph.queue;
  static const SeaowIconGlyph repeat = SeaowIconGlyph.repeat;
  static const SeaowIconGlyph repeatOne = SeaowIconGlyph.repeatOne;
  static const SeaowIconGlyph shuffle = SeaowIconGlyph.shuffle;
  static const SeaowIconGlyph skipNext = SeaowIconGlyph.skipNext;
  static const SeaowIconGlyph skipPrevious = SeaowIconGlyph.skipPrevious;
  static const SeaowIconGlyph download = SeaowIconGlyph.download;
  static const SeaowIconGlyph moreVert = SeaowIconGlyph.moreVert;
  static const SeaowIconGlyph moreHoriz = SeaowIconGlyph.moreHoriz;
  static const SeaowIconGlyph headphones = SeaowIconGlyph.headphones;
  static const SeaowIconGlyph bluetooth = SeaowIconGlyph.bluetooth;
  static const SeaowIconGlyph speaker = SeaowIconGlyph.speaker;
  static const SeaowIconGlyph devices = SeaowIconGlyph.devices;
  static const SeaowIconGlyph home = SeaowIconGlyph.home;
  static const SeaowIconGlyph search = SeaowIconGlyph.search;
  static const SeaowIconGlyph explore = SeaowIconGlyph.explore;
  static const SeaowIconGlyph library = SeaowIconGlyph.library;
  static const SeaowIconGlyph settings = SeaowIconGlyph.settings;
  static const SeaowIconGlyph miniPlayer = SeaowIconGlyph.miniPlayer;
  static const SeaowIconGlyph expand = SeaowIconGlyph.expand;
  static const SeaowIconGlyph collapse = SeaowIconGlyph.collapse;
  static const SeaowIconGlyph close = SeaowIconGlyph.close;
  static const SeaowIconGlyph check = SeaowIconGlyph.check;
  static const SeaowIconGlyph plus = SeaowIconGlyph.plus;
  static const SeaowIconGlyph volumeUp = SeaowIconGlyph.volumeUp;
  static const SeaowIconGlyph volumeMute = SeaowIconGlyph.volumeMute;
  static const SeaowIconGlyph focus = SeaowIconGlyph.focus;
  static const SeaowIconGlyph sleepTimer = SeaowIconGlyph.sleepTimer;
  static const SeaowIconGlyph share = SeaowIconGlyph.share;
  static const SeaowIconGlyph trash = SeaowIconGlyph.trash;
  static const SeaowIconGlyph edit = SeaowIconGlyph.edit;
  static const SeaowIconGlyph pin = SeaowIconGlyph.pin;
  static const SeaowIconGlyph chevronDown = SeaowIconGlyph.chevronDown;
  static const SeaowIconGlyph chevronLeft = SeaowIconGlyph.chevronLeft;
  static const SeaowIconGlyph chevronRight = SeaowIconGlyph.chevronRight;
  static const SeaowIconGlyph album = SeaowIconGlyph.album;
  static const SeaowIconGlyph artist = SeaowIconGlyph.artist;
  static const SeaowIconGlyph podcasts = SeaowIconGlyph.podcasts;
  static const SeaowIconGlyph playNext = SeaowIconGlyph.playNext;
  static const SeaowIconGlyph refresh = SeaowIconGlyph.refresh;
  static const SeaowIconGlyph login = SeaowIconGlyph.login;
  static const SeaowIconGlyph minimize = SeaowIconGlyph.minimize;
  static const SeaowIconGlyph maximize = SeaowIconGlyph.maximize;
  static const SeaowIconGlyph restore = SeaowIconGlyph.restore;
  static const SeaowIconGlyph sidebarToggle = SeaowIconGlyph.sidebarToggle;
}

/// Crisp GPU-rendered vector icon widget reading dynamic theme colors.
class SeaowIcon extends StatelessWidget {
  const SeaowIcon(
    this.glyph, {
    super.key,
    this.size = 20.0,
    this.color,
    this.applyOpticalPlayOffset = true,
    this.semanticLabel,
  });

  final SeaowIconGlyph glyph;
  final double size;
  final Color? color;
  final bool applyOpticalPlayOffset;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    final safeSize = size.isFinite && size > 0.0 ? size : 20.0;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final isSuccessBadge =
        glyph == SeaowIconGlyph.downloadDone ||
        glyph == SeaowIconGlyph.playlistDone;

    final Color effectiveColor;
    if (isSuccessBadge) {
      effectiveColor = color ?? ext.success;
    } else if (glyph == SeaowIconGlyph.heartFilled) {
      effectiveColor = color ?? scheme.primary;
    } else {
      effectiveColor = color ?? IconTheme.of(context).color ?? scheme.onSurface;
    }

    Widget painted = CustomPaint(
      size: Size.square(safeSize),
      painter: SeaowIconPainter(
        glyph: glyph,
        color: effectiveColor,
        badgeColor: isSuccessBadge ? effectiveColor : null,
        badgeCheckColor: isSuccessBadge ? ext.successBadgeCheckInk : null,
      ),
    );

    if (glyph == SeaowIconGlyph.play && applyOpticalPlayOffset) {
      painted = Transform.translate(
        offset: Offset(SeaowTypography.opticalPlayGlyphOffset(safeSize), 0.0),
        child: painted,
      );
    }

    final box = SizedBox.square(dimension: safeSize, child: painted);
    if (semanticLabel != null && semanticLabel!.isNotEmpty) {
      return Semantics(label: semanticLabel, image: true, child: box);
    }
    return ExcludeSemantics(child: box);
  }
}

/// Bar count variants for the circular waveform brand emblem.
enum SeaowEmblemBars { five, seven }

/// Release channel determining brand emblem color accents.
enum SeaowAppChannel { release, beta, nightly }

/// Compile-time channel slug passed via `--dart-define=SEAOW_CHANNEL=...`.
const String kSeaowChannel = String.fromEnvironment(
  'SEAOW_CHANNEL',
  defaultValue: 'release',
);

/// Parses a raw channel string into a canonical [SeaowAppChannel].
SeaowAppChannel parseSeaowAppChannel(String raw) {
  switch (raw.trim().toLowerCase()) {
    case 'beta':
    case 'ptb':
      return SeaowAppChannel.beta;
    case 'nightly':
    case 'canary':
      return SeaowAppChannel.nightly;
    default:
      return SeaowAppChannel.release;
  }
}

/// Active application channel resolved from [kSeaowChannel].
SeaowAppChannel activeSeaowChannel() => parseSeaowAppChannel(kSeaowChannel);

/// Channel-specific emblem brand palette (Beta Crema Light & Nightly Cold Brew Midnight).
@immutable
class SeaowEmblemPalette {
  const SeaowEmblemPalette({
    required this.backdrop,
    required this.rim,
    required this.primaryBar,
    required this.outerBar,
  });

  final Color backdrop;
  final Color rim;
  final Color primaryBar;
  final Color outerBar;

  static const SeaowEmblemPalette productionEspresso = SeaowEmblemPalette(
    backdrop: SeaowDarkColors.background,
    rim: SeaowDarkColors.surfaceContainerHighest,
    primaryBar: SeaowDarkColors.primary,
    outerBar: SeaowDarkColors.primary,
  );

  static const SeaowEmblemPalette betaCrema = SeaowEmblemPalette(
    backdrop: SeaowLightColors.background,
    rim: SeaowLightColors.outlineVariant,
    primaryBar: SeaowLightColors.primary,
    outerBar: SeaowLightColors.primary,
  );

  static const SeaowEmblemPalette nightlyMidnight = SeaowEmblemPalette(
    backdrop: Color(0xFF12141E),
    rim: Color(0xFF2A314A),
    primaryBar: Color(0xFF9DB4FF),
    outerBar: Color(0xFF9DB4FF),
  );

  /// Returns the fixed brand palette for non-production channels, or `null` for
  /// `release` so production keeps dynamic Espresso Dark / Crema Light theme tokens.
  static SeaowEmblemPalette? forChannel(SeaowAppChannel channel) {
    switch (channel) {
      case SeaowAppChannel.beta:
        return betaCrema;
      case SeaowAppChannel.nightly:
        return nightlyMidnight;
      case SeaowAppChannel.release:
        return null;
    }
  }
}

/// Pure GPU circular waveform emblem with zero text chrome.
class SeaowEmblem extends StatelessWidget {
  const SeaowEmblem({
    super.key,
    this.size = 38.0,
    this.bars = SeaowEmblemBars.five,
    this.showCircularBackdrop = true,
    this.monochrome = false,
    this.channelOverride,
    this.primaryBarColor,
    this.outerBarColor,
    this.backdropColor,
    this.rimColor,
  });

  final double size;
  final SeaowEmblemBars bars;
  final bool showCircularBackdrop;
  final bool monochrome;
  final SeaowAppChannel? channelOverride;
  final Color? primaryBarColor;
  final Color? outerBarColor;
  final Color? backdropColor;
  final Color? rimColor;

  @override
  Widget build(BuildContext context) {
    final safeSize = size.isFinite && size > 0.0 ? size : 38.0;
    final scheme = Theme.of(context).colorScheme;
    final channelPalette = SeaowEmblemPalette.forChannel(
      channelOverride ?? activeSeaowChannel(),
    );
    final effectiveOuter =
        outerBarColor ?? channelPalette?.outerBar ?? scheme.onSurface;
    final effectivePrimary = monochrome
        ? effectiveOuter
        : (primaryBarColor ?? channelPalette?.primaryBar ?? scheme.primary);
    final effectiveBackdrop =
        backdropColor ?? channelPalette?.backdrop ?? scheme.surfaceContainerHigh;
    final effectiveRim =
        rimColor ??
        channelPalette?.rim ??
        scheme.outlineVariant.withValues(alpha: 0.72);

    return ExcludeSemantics(
      child: SizedBox.square(
        dimension: safeSize,
        child: CustomPaint(
          size: Size.square(safeSize),
          painter: SeaowEmblemPainter(
            bars: bars,
            showCircularBackdrop: showCircularBackdrop,
            primaryBarColor: effectivePrimary,
            outerBarColor: effectiveOuter,
            backdropColor: effectiveBackdrop,
            rimColor: effectiveRim,
          ),
        ),
      ),
    );
  }
}

/// CustomPainter for [SeaowEmblem].
class SeaowEmblemPainter extends CustomPainter {
  const SeaowEmblemPainter({
    required this.bars,
    required this.showCircularBackdrop,
    required this.primaryBarColor,
    required this.outerBarColor,
    required this.backdropColor,
    required this.rimColor,
  });

  final SeaowEmblemBars bars;
  final bool showCircularBackdrop;
  final Color primaryBarColor;
  final Color outerBarColor;
  final Color backdropColor;
  final Color rimColor;

  static const List<double> _fiveBarHeights = <double>[
    0.34,
    0.62,
    0.88,
    0.62,
    0.34,
  ];
  static const List<double> _sevenBarHeights = <double>[
    0.18,
    0.36,
    0.64,
    0.90,
    0.64,
    0.36,
    0.18,
  ];

  @override
  void paint(Canvas canvas, Size size) {
    final side = math.min(size.width, size.height);
    if (!side.isFinite || side <= 0.0) {
      return;
    }
    final center = Offset(size.width / 2.0, size.height / 2.0);
    if (showCircularBackdrop) {
      final radius = math.max(0.0, (side - 1.0) / 2.0);
      canvas.drawCircle(
        center,
        radius,
        Paint()
          ..color = backdropColor
          ..style = PaintingStyle.fill
          ..isAntiAlias = true,
      );
      canvas.drawCircle(
        center,
        radius,
        Paint()
          ..color = rimColor
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.0
          ..isAntiAlias = true,
      );
    }

    final ratios = bars == SeaowEmblemBars.five
        ? _fiveBarHeights
        : _sevenBarHeights;
    final centerIndex = ratios.length ~/ 2;
    final inner = side * (showCircularBackdrop ? 0.64 : 0.86);
    final barWidth = bars == SeaowEmblemBars.five
        ? math.max(1.6, inner * 0.125)
        : math.max(1.4, inner * 0.090);
    final gap = bars == SeaowEmblemBars.five
        ? math.max(1.2, inner * 0.088)
        : math.max(1.0, inner * 0.060);
    final totalW = ratios.length * barWidth + (ratios.length - 1) * gap;
    final startX = center.dx - totalW / 2.0;

    final primaryPaint = Paint()
      ..color = primaryBarColor
      ..style = PaintingStyle.fill
      ..isAntiAlias = true;
    final outerPaint = Paint()
      ..color = outerBarColor
      ..style = PaintingStyle.fill
      ..isAntiAlias = true;

    for (var i = 0; i < ratios.length; i++) {
      final h = math.max(barWidth, inner * ratios[i]);
      final left = startX + i * (barWidth + gap);
      final top = center.dy - h / 2.0;
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(left, top, barWidth, h),
          Radius.circular(barWidth / 2.0),
        ),
        i == centerIndex ? primaryPaint : outerPaint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant SeaowEmblemPainter oldDelegate) {
    return bars != oldDelegate.bars ||
        showCircularBackdrop != oldDelegate.showCircularBackdrop ||
        primaryBarColor != oldDelegate.primaryBarColor ||
        outerBarColor != oldDelegate.outerBarColor ||
        backdropColor != oldDelegate.backdropColor ||
        rimColor != oldDelegate.rimColor;
  }
}

/// Three animated vertical equalizer bars that run only when [playing] is true
/// and stop cleanly when paused so pumpAndSettle settles immediately.
class SeaowEqualizerBars extends StatefulWidget {
  const SeaowEqualizerBars({
    super.key,
    required this.playing,
    this.size = 14.0,
    this.color,
  });

  static const Key canvasKey = ValueKey<String>('equalizer_bars_canvas');

  final bool playing;
  final double size;
  final Color? color;

  @override
  State<SeaowEqualizerBars> createState() => _SeaowEqualizerBarsState();
}

class _SeaowEqualizerBarsState extends State<SeaowEqualizerBars>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1200),
  );

  @override
  void initState() {
    super.initState();
    if (widget.playing) {
      unawaited(_controller.repeat());
    }
  }

  @override
  void didUpdateWidget(covariant SeaowEqualizerBars oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.playing && !oldWidget.playing) {
      unawaited(_controller.repeat());
    } else if (!widget.playing && oldWidget.playing) {
      _controller.stop();
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final safeSize = widget.size.isFinite && widget.size > 0.0
        ? widget.size
        : 14.0;
    final effectiveColor =
        widget.color ?? Theme.of(context).colorScheme.primary;
    return ExcludeSemantics(
      child: SizedBox.square(
        dimension: safeSize,
        child: CustomPaint(
          key: SeaowEqualizerBars.canvasKey,
          size: Size.square(safeSize),
          painter: SeaowEqualizerBarsPainter(
            animation: _controller,
            playing: widget.playing,
            color: effectiveColor,
          ),
        ),
      ),
    );
  }
}

/// CustomPainter for [SeaowEqualizerBars] driven directly by repaint listenable.
class SeaowEqualizerBarsPainter extends CustomPainter {
  SeaowEqualizerBarsPainter({
    required this.animation,
    required this.playing,
    required this.color,
  }) : super(repaint: animation);

  final Animation<double> animation;
  final bool playing;
  final Color color;

  static const List<double> _pausedFractions = <double>[0.34, 0.56, 0.28];

  List<double> get currentFractions {
    if (!playing) {
      return _pausedFractions;
    }
    final phase = animation.value * 2.0 * math.pi;
    return <double>[
      0.32 + 0.68 * (0.5 + 0.5 * math.sin(phase * 2.0)),
      0.35 + 0.65 * (0.5 + 0.5 * math.sin(phase * 3.0 + 1.7)),
      0.30 + 0.64 * (0.5 + 0.5 * math.sin(phase * 2.0 + 3.4)),
    ];
  }

  @override
  void paint(Canvas canvas, Size size) {
    final side = math.min(size.width, size.height);
    if (!side.isFinite || side <= 0.0) {
      return;
    }
    final ox = (size.width - side) / 2.0;
    final oy = (size.height - side) / 2.0;
    final barW = (side * 0.21).clamp(2.0, 3.6);
    final gap = side * 0.13;
    final totalW = barW * 3.0 + gap * 2.0;
    final startX = ox + (side - totalW) / 2.0;
    final bottom = oy + side * 0.88;
    final maxH = side * 0.74;
    final fractions = currentFractions;
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.fill
      ..isAntiAlias = true;

    for (var i = 0; i < 3; i++) {
      final h = math.max(barW, maxH * fractions[i]);
      final x = startX + i * (barW + gap);
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(x, bottom - h, barW, h),
          Radius.circular(barW / 2.0),
        ),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(covariant SeaowEqualizerBarsPainter oldDelegate) {
    return playing != oldDelegate.playing ||
        color != oldDelegate.color ||
        animation != oldDelegate.animation;
  }
}
