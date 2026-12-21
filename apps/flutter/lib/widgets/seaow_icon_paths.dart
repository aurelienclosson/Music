import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'seaow_icon_painters.dart';

/// Shared helper painting UI, navigation, and desktop chrome vector glyphs
/// onto a 24x24 normalized grid for [SeaowIconPainter].
void paintSecondarySeaowGlyph({
  required Canvas canvas,
  required SeaowIconGlyph glyph,
  required double scale,
  required Paint fillPaint,
  required Paint Function([double width, Color? override]) strokePaint,
}) {
  final s = scale;
  final p = strokePaint(2.0);
  final f = fillPaint;

  void line(double x1, double y1, double x2, double y2, [Paint? paint]) {
    canvas.drawLine(Offset(x1 * s, y1 * s), Offset(x2 * s, y2 * s), paint ?? p);
  }

  void rrect(double l, double t, double w, double h, double r, [Paint? paint]) {
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(l * s, t * s, w * s, h * s),
        Radius.circular(r * s),
      ),
      paint ?? p,
    );
  }

  switch (glyph) {
    case SeaowIconGlyph.moreVert:
      for (final y in const <double>[5.5, 12.0, 18.5]) {
        canvas.drawCircle(Offset(12.0 * s, y * s), 1.65 * s, f);
      }
    case SeaowIconGlyph.moreHoriz:
      for (final x in const <double>[5.5, 12.0, 18.5]) {
        canvas.drawCircle(Offset(x * s, 12.0 * s), 1.65 * s, f);
      }
    case SeaowIconGlyph.headphones:
      canvas.drawPath(
        Path()
          ..moveTo(4.5 * s, 13.5 * s)
          ..cubicTo(4.5 * s, 7.6 * s, 8.0 * s, 4.2 * s, 12.0 * s, 4.2 * s)
          ..cubicTo(16.0 * s, 4.2 * s, 19.5 * s, 7.6 * s, 19.5 * s, 13.5 * s),
        p,
      );
      rrect(3.4, 12.8, 3.6, 6.2, 1.6, f);
      rrect(17.0, 12.8, 3.6, 6.2, 1.6, f);
    case SeaowIconGlyph.bluetooth:
      canvas.drawPath(
        Path()
          ..moveTo(7.0 * s, 7.5 * s)
          ..lineTo(17.0 * s, 16.5 * s)
          ..lineTo(12.0 * s, 21.0 * s)
          ..lineTo(12.0 * s, 3.0 * s)
          ..lineTo(17.0 * s, 7.5 * s)
          ..lineTo(7.0 * s, 16.5 * s),
        p,
      );
    case SeaowIconGlyph.speaker:
      rrect(5.5, 3.0, 13.0, 18.0, 2.6, p);
      canvas.drawCircle(Offset(12.0 * s, 7.2 * s), 1.35 * s, f);
      canvas.drawCircle(Offset(12.0 * s, 14.5 * s), 3.4 * s, strokePaint(1.9));
      canvas.drawCircle(Offset(12.0 * s, 14.5 * s), 1.0 * s, f);
    case SeaowIconGlyph.devices:
      rrect(3.0, 5.0, 13.0, 9.5, 1.6, p);
      line(6.0, 17.5, 12.0, 17.5);
      rrect(15.0, 9.5, 6.0, 10.0, 1.6, p);
    case SeaowIconGlyph.home:
      canvas.drawPath(
        Path()
          ..moveTo(3.2 * s, 10.6 * s)
          ..lineTo(12.0 * s, 3.6 * s)
          ..lineTo(20.8 * s, 10.6 * s)
          ..moveTo(5.2 * s, 9.5 * s)
          ..lineTo(5.2 * s, 20.0 * s)
          ..lineTo(18.8 * s, 20.0 * s)
          ..lineTo(18.8 * s, 9.5 * s)
          ..moveTo(9.6 * s, 20.0 * s)
          ..lineTo(9.6 * s, 14.0 * s)
          ..lineTo(14.4 * s, 14.0 * s)
          ..lineTo(14.4 * s, 20.0 * s),
        p,
      );
    case SeaowIconGlyph.search:
      canvas.drawCircle(Offset(10.6 * s, 10.6 * s), 6.6 * s, p);
      line(15.5, 15.5, 20.2, 20.2);
    case SeaowIconGlyph.explore:
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 8.8 * s, p);
      canvas.drawPath(
        Path()
          ..moveTo(16.0 * s, 8.0 * s)
          ..lineTo(13.8 * s, 13.8 * s)
          ..lineTo(8.0 * s, 16.0 * s)
          ..lineTo(10.2 * s, 10.2 * s)
          ..close(),
        p,
      );
    case SeaowIconGlyph.library:
      rrect(4.5, 4.5, 4.0, 15.0, 1.2, p);
      rrect(10.0, 4.5, 4.0, 15.0, 1.2, p);
      line(16.2, 5.2, 19.8, 19.2);
    case SeaowIconGlyph.settings:
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 6.2 * s, p);
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 2.7 * s, p);
      for (var i = 0; i < 8; i++) {
        final a = i * math.pi / 4.0;
        line(
          12.0 + math.cos(a) * 6.4,
          12.0 + math.sin(a) * 6.4,
          12.0 + math.cos(a) * 9.5,
          12.0 + math.sin(a) * 9.5,
        );
      }
    case SeaowIconGlyph.miniPlayer:
      rrect(3.0, 4.5, 18.0, 15.0, 2.2, strokePaint(1.85));
      rrect(11.8, 11.5, 7.2, 5.8, 1.2, f);
    case SeaowIconGlyph.expand:
      canvas.drawPath(
        Path()
          ..moveTo(14.0 * s, 4.5 * s)
          ..lineTo(19.5 * s, 4.5 * s)
          ..lineTo(19.5 * s, 10.0 * s)
          ..moveTo(19.5 * s, 4.5 * s)
          ..lineTo(13.2 * s, 10.8 * s)
          ..moveTo(10.0 * s, 19.5 * s)
          ..lineTo(4.5 * s, 19.5 * s)
          ..lineTo(4.5 * s, 14.0 * s)
          ..moveTo(4.5 * s, 19.5 * s)
          ..lineTo(10.8 * s, 13.2 * s),
        p,
      );
    case SeaowIconGlyph.collapse:
      canvas.drawPath(
        Path()
          ..moveTo(4.5 * s, 10.0 * s)
          ..lineTo(10.0 * s, 10.0 * s)
          ..lineTo(10.0 * s, 4.5 * s)
          ..moveTo(10.0 * s, 10.0 * s)
          ..lineTo(4.2 * s, 4.2 * s)
          ..moveTo(19.5 * s, 14.0 * s)
          ..lineTo(14.0 * s, 14.0 * s)
          ..lineTo(14.0 * s, 19.5 * s)
          ..moveTo(14.0 * s, 14.0 * s)
          ..lineTo(19.8 * s, 19.8 * s),
        p,
      );
    case SeaowIconGlyph.close:
      line(6.0, 6.0, 18.0, 18.0);
      line(18.0, 6.0, 6.0, 18.0);
    case SeaowIconGlyph.check:
      canvas.drawPath(
        Path()
          ..moveTo(5.0 * s, 12.6 * s)
          ..lineTo(9.8 * s, 17.2 * s)
          ..lineTo(19.2 * s, 7.2 * s),
        p,
      );
    case SeaowIconGlyph.plus:
      line(12.0, 5.2, 12.0, 18.8);
      line(5.2, 12.0, 18.8, 12.0);
    case SeaowIconGlyph.volumeUp:
    case SeaowIconGlyph.volumeMute:
      canvas.drawPath(
        Path()
          ..moveTo(3.5 * s, 9.5 * s)
          ..lineTo(8.0 * s, 9.5 * s)
          ..lineTo(12.8 * s, 5.5 * s)
          ..lineTo(12.8 * s, 18.5 * s)
          ..lineTo(8.0 * s, 14.5 * s)
          ..lineTo(3.5 * s, 14.5 * s)
          ..close(),
        f,
      );
      if (glyph == SeaowIconGlyph.volumeUp) {
        for (final r in const <double>[3.6, 6.8]) {
          canvas.drawArc(
            Rect.fromCircle(center: Offset(13.2 * s, 12.0 * s), radius: r * s),
            -0.8,
            1.6,
            false,
            p,
          );
        }
      } else {
        line(16.0, 9.2, 21.0, 14.8);
        line(21.0, 9.2, 16.0, 14.8);
      }
    case SeaowIconGlyph.focus:
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 6.8 * s, p);
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 2.1 * s, f);
      line(12.0, 2.5, 12.0, 5.2);
      line(12.0, 18.8, 12.0, 21.5);
      line(2.5, 12.0, 5.2, 12.0);
      line(18.8, 12.0, 21.5, 12.0);
    case SeaowIconGlyph.sleepTimer:
      canvas.drawPath(
        Path()
          ..moveTo(15.2 * s, 4.2 * s)
          ..cubicTo(9.6 * s, 4.6 * s, 5.4 * s, 9.4 * s, 6.2 * s, 15.0 * s)
          ..cubicTo(7.0 * s, 19.6 * s, 11.4 * s, 21.6 * s, 16.4 * s, 19.8 * s)
          ..cubicTo(17.8 * s, 19.3 * s, 18.9 * s, 18.4 * s, 19.6 * s, 17.3 * s)
          ..cubicTo(15.2 * s, 17.6 * s, 11.6 * s, 14.0 * s, 11.9 * s, 9.6 * s)
          ..cubicTo(12.1 * s, 7.2 * s, 13.4 * s, 5.3 * s, 15.2 * s, 4.2 * s)
          ..close(),
        p,
      );
    case SeaowIconGlyph.share:
      canvas.drawCircle(Offset(17.5 * s, 5.5 * s), 2.6 * s, p);
      canvas.drawCircle(Offset(6.5 * s, 12.0 * s), 2.6 * s, p);
      canvas.drawCircle(Offset(17.5 * s, 18.5 * s), 2.6 * s, p);
      line(8.8, 10.6, 15.2, 6.9);
      line(8.8, 13.4, 15.2, 17.1);
    case SeaowIconGlyph.trash:
      line(4.5, 6.5, 19.5, 6.5);
      canvas.drawPath(
        Path()
          ..moveTo(9.2 * s, 6.5 * s)
          ..lineTo(9.2 * s, 4.3 * s)
          ..lineTo(14.8 * s, 4.3 * s)
          ..lineTo(14.8 * s, 6.5 * s)
          ..moveTo(6.2 * s, 6.5 * s)
          ..lineTo(7.2 * s, 19.6 * s)
          ..lineTo(16.8 * s, 19.6 * s)
          ..lineTo(17.8 * s, 6.5 * s),
        p,
      );
      line(10.0, 10.2, 10.3, 16.5);
      line(14.0, 10.2, 13.7, 16.5);
    case SeaowIconGlyph.edit:
      canvas.drawPath(
        Path()
          ..moveTo(14.5 * s, 4.5 * s)
          ..lineTo(19.5 * s, 9.5 * s)
          ..lineTo(9.2 * s, 19.8 * s)
          ..lineTo(4.2 * s, 19.8 * s)
          ..lineTo(4.2 * s, 14.8 * s)
          ..close(),
        p,
      );
      line(12.2, 6.8, 17.2, 11.8);
    case SeaowIconGlyph.pin:
      canvas.drawCircle(Offset(12.0 * s, 9.2 * s), 4.2 * s, p);
      canvas.drawCircle(Offset(12.0 * s, 9.2 * s), 1.5 * s, f);
      line(12.0, 13.4, 12.0, 20.2);
    case SeaowIconGlyph.chevronDown:
      canvas.drawPath(
        Path()
          ..moveTo(6.0 * s, 9.0 * s)
          ..lineTo(12.0 * s, 15.2 * s)
          ..lineTo(18.0 * s, 9.0 * s),
        p,
      );
    case SeaowIconGlyph.chevronLeft:
      canvas.drawPath(
        Path()
          ..moveTo(15.0 * s, 6.0 * s)
          ..lineTo(8.8 * s, 12.0 * s)
          ..lineTo(15.0 * s, 18.0 * s),
        p,
      );
    case SeaowIconGlyph.chevronRight:
      canvas.drawPath(
        Path()
          ..moveTo(9.0 * s, 6.0 * s)
          ..lineTo(15.2 * s, 12.0 * s)
          ..lineTo(9.0 * s, 18.0 * s),
        p,
      );
    case SeaowIconGlyph.album:
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 8.6 * s, p);
      canvas.drawCircle(Offset(12.0 * s, 12.0 * s), 2.8 * s, p);
    case SeaowIconGlyph.artist:
      canvas.drawCircle(Offset(12.0 * s, 8.2 * s), 3.8 * s, p);
      canvas.drawPath(
        Path()
          ..moveTo(5.0 * s, 19.6 * s)
          ..cubicTo(5.4 * s, 15.6 * s, 8.4 * s, 14.0 * s, 12.0 * s, 14.0 * s)
          ..cubicTo(15.6 * s, 14.0 * s, 18.6 * s, 15.6 * s, 19.0 * s, 19.6 * s),
        p,
      );
    case SeaowIconGlyph.podcasts:
      canvas.drawCircle(Offset(12.0 * s, 11.2 * s), 2.0 * s, f);
      canvas.drawArc(
        Rect.fromCircle(center: Offset(12.0 * s, 11.2 * s), radius: 5.2 * s),
        -2.4,
        4.8,
        false,
        p,
      );
      canvas.drawArc(
        Rect.fromCircle(center: Offset(12.0 * s, 11.2 * s), radius: 8.4 * s),
        -2.5,
        5.0,
        false,
        p,
      );
      line(12.0, 14.0, 12.0, 20.5);
    case SeaowIconGlyph.playNext:
      canvas.drawPath(
        Path()
          ..moveTo(4.5 * s, 5.8 * s)
          ..lineTo(13.5 * s, 11.2 * s)
          ..lineTo(4.5 * s, 16.6 * s)
          ..close(),
        f,
      );
      line(15.0, 7.0, 20.2, 7.0);
      line(16.0, 12.0, 20.2, 12.0);
      line(13.0, 17.0, 20.2, 17.0);
    case SeaowIconGlyph.refresh:
      canvas.drawArc(
        Rect.fromCircle(center: Offset(12.0 * s, 12.0 * s), radius: 7.4 * s),
        -0.4,
        4.9,
        false,
        p,
      );
      canvas.drawPath(
        Path()
          ..moveTo(16.2 * s, 4.4 * s)
          ..lineTo(19.6 * s, 7.2 * s)
          ..lineTo(15.8 * s, 9.2 * s),
        p,
      );
    case SeaowIconGlyph.login:
      canvas.drawPath(
        Path()
          ..moveTo(14.5 * s, 4.5 * s)
          ..lineTo(19.0 * s, 4.5 * s)
          ..lineTo(19.0 * s, 19.5 * s)
          ..lineTo(14.5 * s, 19.5 * s),
        p,
      );
      line(4.5, 12.0, 14.5, 12.0);
      canvas.drawPath(
        Path()
          ..moveTo(10.8 * s, 8.2 * s)
          ..lineTo(14.8 * s, 12.0 * s)
          ..lineTo(10.8 * s, 15.8 * s),
        p,
      );
    case SeaowIconGlyph.minimize:
      line(5.5, 12.5, 18.5, 12.5);
    case SeaowIconGlyph.maximize:
      rrect(5.5, 5.5, 13.0, 13.0, 1.8, p);
    case SeaowIconGlyph.restore:
      rrect(5.2, 8.2, 10.6, 10.6, 1.6, p);
      canvas.drawPath(
        Path()
          ..moveTo(8.5 * s, 8.2 * s)
          ..lineTo(8.5 * s, 5.6 * s)
          ..lineTo(18.6 * s, 5.6 * s)
          ..lineTo(18.6 * s, 15.6 * s)
          ..lineTo(15.8 * s, 15.6 * s),
        p,
      );
    case SeaowIconGlyph.sidebarToggle:
      rrect(3.8, 4.5, 16.4, 15.0, 2.2, p);
      line(9.2, 4.5, 9.2, 19.5);
    default:
      break;
  }
}
