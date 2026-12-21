import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/seaow_typography.dart';
import 'seaow_icon_paths.dart';

/// All GPU vector glyphs rendered directly via [CustomPainter] with zero
/// icon-font dependencies.
enum SeaowIconGlyph {
  play,
  pause,
  lyrics,
  downloadDone,
  playlistDone,
  listenTogether,
  heartFilled,
  heartOutline,
  playlistAdd,
  queue,
  repeat,
  repeatOne,
  shuffle,
  skipNext,
  skipPrevious,
  download,
  moreVert,
  moreHoriz,
  headphones,
  bluetooth,
  speaker,
  devices,
  home,
  search,
  explore,
  library,
  settings,
  miniPlayer,
  expand,
  collapse,
  close,
  check,
  plus,
  volumeUp,
  volumeMute,
  focus,
  sleepTimer,
  share,
  trash,
  edit,
  pin,
  chevronDown,
  chevronLeft,
  chevronRight,
  album,
  artist,
  podcasts,
  playNext,
  refresh,
  login,
  minimize,
  maximize,
  restore,
  sidebarToggle,
}

/// Immutable 24x24 geometric specification for the Microphone lyrics glyph.
@immutable
class LyricsMicrophoneSpec {
  const LyricsMicrophoneSpec({
    required this.capsuleRect,
    required this.capsuleRadius,
    required this.cradleCenter,
    required this.cradleRadius,
    required this.cradleArmTopY,
    required this.stemStart,
    required this.stemEnd,
    required this.baseStart,
    required this.baseEnd,
  });

  final Rect capsuleRect;
  final double capsuleRadius;
  final Offset cradleCenter;
  final double cradleRadius;
  final double cradleArmTopY;
  final Offset stemStart;
  final Offset stemEnd;
  final Offset baseStart;
  final Offset baseEnd;
}

/// Shared vector path builders used by [SeaowIconPainter] and geometry tests.
abstract final class SeaowIconGeometry {
  static const double gridSize = 24.0;

  /// Canonical 24x24 vertices for the bold vector Play triangle.
  static const List<Offset> playTriangleGridPoints = <Offset>[
    Offset(6.2, 4.4),
    Offset(19.6, 12.0),
    Offset(6.2, 19.6),
  ];

  /// Canonical 24x24 geometry for the Microphone lyrics glyph:
  /// capsule head + U-shaped cradle + vertical stem + horizontal stand base.
  static const LyricsMicrophoneSpec lyricsMicrophoneSpec = LyricsMicrophoneSpec(
    capsuleRect: Rect.fromLTWH(9.0, 2.5, 6.0, 11.0),
    capsuleRadius: 3.0,
    cradleCenter: Offset(12.0, 10.5),
    cradleRadius: 6.0,
    cradleArmTopY: 9.5,
    stemStart: Offset(12.0, 16.5),
    stemEnd: Offset(12.0, 20.6),
    baseStart: Offset(8.2, 20.6),
    baseEnd: Offset(15.8, 20.6),
  );

  static bool isMicrophoneGlyph(SeaowIconGlyph glyph) =>
      glyph == SeaowIconGlyph.lyrics;

  /// Builds the exact filled Play triangle [Path] scaled to [size].
  /// When [applyOpticalOffset] is true, adds `+size * 0.0625` right shift.
  static Path buildPlayTrianglePath(
    double size, {
    bool applyOpticalOffset = false,
  }) {
    final s = size / gridSize;
    final dx = applyOpticalOffset
        ? SeaowTypography.opticalPlayGlyphOffset(size)
        : 0.0;
    return Path()
      ..moveTo(6.2 * s + dx, 4.4 * s)
      ..lineTo(19.6 * s + dx, 12.0 * s)
      ..lineTo(6.2 * s + dx, 19.6 * s)
      ..close();
  }

  /// Builds the 4-contour Microphone vector [Path] scaled to [size]:
  /// (1) closed pill capsule head, (2) open U-shaped bottom arc cradle with
  /// vertical side arms, (3) vertical stem, (4) horizontal base.
  static Path buildLyricsMicrophonePath(double size) {
    final s = size / gridSize;
    const spec = lyricsMicrophoneSpec;
    final capsule = RRect.fromRectAndRadius(
      Rect.fromLTWH(
        spec.capsuleRect.left * s,
        spec.capsuleRect.top * s,
        spec.capsuleRect.width * s,
        spec.capsuleRect.height * s,
      ),
      Radius.circular(spec.capsuleRadius * s),
    );
    final cradleRect = Rect.fromCircle(
      center: Offset(spec.cradleCenter.dx * s, spec.cradleCenter.dy * s),
      radius: spec.cradleRadius * s,
    );
    return Path()
      ..addRRect(capsule)
      ..moveTo(
        (spec.cradleCenter.dx + spec.cradleRadius) * s,
        spec.cradleArmTopY * s,
      )
      ..lineTo(
        (spec.cradleCenter.dx + spec.cradleRadius) * s,
        spec.cradleCenter.dy * s,
      )
      ..arcTo(cradleRect, 0.0, math.pi, false)
      ..lineTo(
        (spec.cradleCenter.dx - spec.cradleRadius) * s,
        spec.cradleArmTopY * s,
      )
      ..moveTo(spec.stemStart.dx * s, spec.stemStart.dy * s)
      ..lineTo(spec.stemEnd.dx * s, spec.stemEnd.dy * s)
      ..moveTo(spec.baseStart.dx * s, spec.baseStart.dy * s)
      ..lineTo(spec.baseEnd.dx * s, spec.baseEnd.dy * s);
  }
}

/// GPU [CustomPainter] rendering every [SeaowIconGlyph] on a 24x24 vector grid.
class SeaowIconPainter extends CustomPainter {
  const SeaowIconPainter({
    required this.glyph,
    required this.color,
    this.badgeColor,
    this.badgeCheckColor,
  });

  final SeaowIconGlyph glyph;
  final Color color;
  final Color? badgeColor;
  final Color? badgeCheckColor;

  Paint _fill([Color? override]) => Paint()
    ..color = override ?? color
    ..style = PaintingStyle.fill
    ..isAntiAlias = true;

  Paint _stroke(double s, [double width = 2.0, Color? override]) => Paint()
    ..color = override ?? color
    ..style = PaintingStyle.stroke
    ..strokeWidth = width * s
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round
    ..isAntiAlias = true;

  void _line(Canvas c, double s, double x1, double y1, double x2, double y2, Paint p) {
    c.drawLine(Offset(x1 * s, y1 * s), Offset(x2 * s, y2 * s), p);
  }

  void _rrect(Canvas c, double s, double l, double t, double w, double h, double r, Paint p) {
    c.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(l * s, t * s, w * s, h * s),
        Radius.circular(r * s),
      ),
      p,
    );
  }

  void _drawSuccessBadge(Canvas c, double s, double cx, double cy, Color badge, Color ink) {
    c.drawCircle(Offset(cx * s, cy * s), 5.5 * s, _fill(badge));
    final check = Path()
      ..moveTo((cx - 2.4) * s, (cy + 0.05) * s)
      ..lineTo((cx - 0.75) * s, (cy + 1.7) * s)
      ..lineTo((cx + 2.5) * s, (cy - 1.7) * s);
    c.drawPath(check, _stroke(s, 2.0, ink));
  }

  Path _heartPath(double s) => Path()
    ..moveTo(12.0 * s, 20.2 * s)
    ..cubicTo(12.0 * s, 20.2 * s, 3.8 * s, 14.9 * s, 3.8 * s, 9.2 * s)
    ..cubicTo(3.8 * s, 6.2 * s, 6.1 * s, 4.0 * s, 8.8 * s, 4.0 * s)
    ..cubicTo(10.5 * s, 4.0 * s, 11.6 * s, 4.9 * s, 12.0 * s, 6.0 * s)
    ..cubicTo(12.4 * s, 4.9 * s, 13.5 * s, 4.0 * s, 15.2 * s, 4.0 * s)
    ..cubicTo(17.9 * s, 4.0 * s, 20.2 * s, 6.2 * s, 20.2 * s, 9.2 * s)
    ..cubicTo(20.2 * s, 14.9 * s, 12.0 * s, 20.2 * s, 12.0 * s, 20.2 * s)
    ..close();

  void _drawRepeat(Canvas c, double s, bool one) {
    final p = _stroke(s, 2.0);
    final top = Path()
      ..moveTo(4.5 * s, 11.2 * s)
      ..lineTo(4.5 * s, 9.0 * s)
      ..quadraticBezierTo(4.5 * s, 6.5 * s, 7.0 * s, 6.5 * s)
      ..lineTo(18.5 * s, 6.5 * s)
      ..moveTo(15.6 * s, 3.8 * s)
      ..lineTo(18.8 * s, 6.5 * s)
      ..lineTo(15.6 * s, 9.2 * s);
    final bot = Path()
      ..moveTo(19.5 * s, 12.8 * s)
      ..lineTo(19.5 * s, 15.0 * s)
      ..quadraticBezierTo(19.5 * s, 17.5 * s, 17.0 * s, 17.5 * s)
      ..lineTo(5.5 * s, 17.5 * s)
      ..moveTo(8.4 * s, 14.8 * s)
      ..lineTo(5.2 * s, 17.5 * s)
      ..lineTo(8.4 * s, 20.2 * s);
    c.drawPath(top, p);
    c.drawPath(bot, p);
    if (one) {
      _line(c, s, 12.2, 9.4, 12.2, 14.8, p);
      _line(c, s, 10.7, 10.6, 12.2, 9.4, p);
    }
  }

  void _paintGlyph(Canvas c, double side, double s) {
    final p = _stroke(s, 2.0);
    final f = _fill();
    final badge = badgeColor ?? color;
    final checkInk = badgeCheckColor ?? const Color(0xFF0E2918);
    switch (glyph) {
      case SeaowIconGlyph.play:
        c.drawPath(SeaowIconGeometry.buildPlayTrianglePath(side), f);
      case SeaowIconGlyph.pause:
        _rrect(c, s, 5.6, 4.75, 4.2, 14.5, 1.5, f);
        _rrect(c, s, 14.2, 4.75, 4.2, 14.5, 1.5, f);
      case SeaowIconGlyph.lyrics:
        c.drawPath(SeaowIconGeometry.buildLyricsMicrophonePath(side), p);
      case SeaowIconGlyph.downloadDone:
        final bp = _stroke(s, 2.1, badge);
        _line(c, s, 11.0, 3.75, 11.0, 13.5, bp);
        c.drawPath(
          Path()
            ..moveTo(7.5 * s, 10.0 * s)
            ..lineTo(11.0 * s, 13.5 * s)
            ..lineTo(14.5 * s, 10.0 * s),
          bp,
        );
        c.drawPath(
          Path()
            ..moveTo(4.5 * s, 16.5 * s)
            ..lineTo(4.5 * s, 18.5 * s)
            ..lineTo(11.5 * s, 18.5 * s),
          bp,
        );
        _drawSuccessBadge(c, s, 17.5, 17.5, badge, checkInk);
      case SeaowIconGlyph.playlistDone:
        final bp = _stroke(s, 2.15, badge);
        _line(c, s, 3.75, 6.5, 18.25, 6.5, bp);
        _line(c, s, 3.75, 11.5, 15.25, 11.5, bp);
        _line(c, s, 3.75, 16.5, 11.25, 16.5, bp);
        _drawSuccessBadge(c, s, 17.5, 17.25, badge, checkInk);
      case SeaowIconGlyph.listenTogether:
        c.drawCircle(Offset(12.0 * s, 12.0 * s), 2.1 * s, f);
        final ap = _stroke(s, 1.9);
        for (final r in const <double>[5.4, 8.8]) {
          final rect = Rect.fromCircle(
            center: Offset(12.0 * s, 12.0 * s),
            radius: r * s,
          );
          c.drawArc(rect, -0.78, 1.56, false, ap);
          c.drawArc(rect, math.pi - 0.78, 1.56, false, ap);
        }
      case SeaowIconGlyph.heartFilled:
        c.drawPath(_heartPath(s), f);
      case SeaowIconGlyph.heartOutline:
        c.drawPath(_heartPath(s), p);
      case SeaowIconGlyph.playlistAdd:
        _line(c, s, 3.75, 6.5, 19.25, 6.5, p);
        _line(c, s, 3.75, 11.5, 19.25, 11.5, p);
        _line(c, s, 3.75, 16.5, 12.5, 16.5, p);
        _line(c, s, 17.5, 13.75, 17.5, 20.25, p);
        _line(c, s, 14.25, 17.0, 20.75, 17.0, p);
      case SeaowIconGlyph.queue:
        _line(c, s, 4.0, 6.5, 20.0, 6.5, p);
        _line(c, s, 4.0, 12.0, 20.0, 12.0, p);
        _line(c, s, 4.0, 17.5, 12.5, 17.5, p);
        c.drawPath(
          Path()
            ..moveTo(16.0 * s, 15.0 * s)
            ..lineTo(20.6 * s, 17.5 * s)
            ..lineTo(16.0 * s, 20.0 * s)
            ..close(),
          f,
        );
      case SeaowIconGlyph.repeat:
        _drawRepeat(c, s, false);
      case SeaowIconGlyph.repeatOne:
        _drawRepeat(c, s, true);
      case SeaowIconGlyph.shuffle:
        c.drawPath(
          Path()
            ..moveTo(3.8 * s, 7.0 * s)
            ..lineTo(8.2 * s, 7.0 * s)
            ..lineTo(15.6 * s, 17.0 * s)
            ..lineTo(19.8 * s, 17.0 * s)
            ..moveTo(17.2 * s, 14.4 * s)
            ..lineTo(20.0 * s, 17.0 * s)
            ..lineTo(17.2 * s, 19.6 * s)
            ..moveTo(3.8 * s, 17.0 * s)
            ..lineTo(8.2 * s, 17.0 * s)
            ..lineTo(10.7 * s, 13.6 * s)
            ..moveTo(13.3 * s, 10.4 * s)
            ..lineTo(15.6 * s, 7.0 * s)
            ..lineTo(19.8 * s, 7.0 * s)
            ..moveTo(17.2 * s, 4.4 * s)
            ..lineTo(20.0 * s, 7.0 * s)
            ..lineTo(17.2 * s, 9.6 * s),
          p,
        );
      case SeaowIconGlyph.skipNext:
        c.drawPath(
          Path()
            ..moveTo(5.0 * s, 5.4 * s)
            ..lineTo(15.0 * s, 12.0 * s)
            ..lineTo(5.0 * s, 18.6 * s)
            ..close(),
          f,
        );
        _rrect(c, s, 16.4, 5.4, 2.8, 13.2, 1.2, f);
      case SeaowIconGlyph.skipPrevious:
        _rrect(c, s, 4.8, 5.4, 2.8, 13.2, 1.2, f);
        c.drawPath(
          Path()
            ..moveTo(19.0 * s, 5.4 * s)
            ..lineTo(9.0 * s, 12.0 * s)
            ..lineTo(19.0 * s, 18.6 * s)
            ..close(),
          f,
        );
      case SeaowIconGlyph.download:
        _line(c, s, 12.0, 4.0, 12.0, 14.5, p);
        c.drawPath(
          Path()
            ..moveTo(8.25 * s, 10.75 * s)
            ..lineTo(12.0 * s, 14.5 * s)
            ..lineTo(15.75 * s, 10.75 * s),
          p,
        );
        c.drawPath(
          Path()
            ..moveTo(5.0 * s, 17.5 * s)
            ..lineTo(5.0 * s, 19.5 * s)
            ..lineTo(19.0 * s, 19.5 * s)
            ..lineTo(19.0 * s, 17.5 * s),
          p,
        );
      default:
        paintSecondarySeaowGlyph(
          canvas: c,
          glyph: glyph,
          scale: s,
          fillPaint: f,
          strokePaint: ([double width = 2.0, Color? override]) =>
              _stroke(s, width, override),
        );
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    final side = math.min(size.width, size.height);
    if (!side.isFinite || side <= 0.0) {
      return;
    }
    final ox = (size.width - side) / 2.0;
    final oy = (size.height - side) / 2.0;
    final s = side / SeaowIconGeometry.gridSize;
    canvas.save();
    if (ox != 0.0 || oy != 0.0) {
      canvas.translate(ox, oy);
    }
    _paintGlyph(canvas, side, s);
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant SeaowIconPainter oldDelegate) {
    return glyph != oldDelegate.glyph ||
        color != oldDelegate.color ||
        badgeColor != oldDelegate.badgeColor ||
        badgeCheckColor != oldDelegate.badgeCheckColor;
  }
}
