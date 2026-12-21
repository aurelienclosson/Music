import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import 'qr_matrix.dart';

export 'qr_matrix.dart';

/// High-contrast scannable QR code widget rendered with a crisp 4-module quiet
/// zone on a `#FFFFFF` plate so phone cameras scan reliably in Dark & Light.
class QrCodeWidget extends StatefulWidget {
  const QrCodeWidget({
    super.key,
    required this.data,
    this.size = 160.0,
    this.quietZoneModules = 4,
    this.backgroundColor = const Color(0xFFFFFFFF),
    this.moduleColor = SeaowLightColors.onSurface,
    this.borderRadius = SeaowShapes.md,
    this.semanticLabel,
  });

  static const Key canvasKey = ValueKey<String>('qr_code_canvas');
  static const Key fallbackKey = ValueKey<String>('qr_code_fallback');

  final String data;
  final double size;
  final int quietZoneModules;
  final Color backgroundColor;
  final Color moduleColor;
  final double borderRadius;
  final String? semanticLabel;

  @override
  State<QrCodeWidget> createState() => _QrCodeWidgetState();
}

class _QrCodeWidgetState extends State<QrCodeWidget> {
  QrMatrix? _matrix;

  @override
  void initState() {
    super.initState();
    _matrix = QrMatrix.tryEncode(widget.data);
  }

  @override
  void didUpdateWidget(covariant QrCodeWidget oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.data != widget.data) {
      _matrix = QrMatrix.tryEncode(widget.data);
    }
  }

  @override
  Widget build(BuildContext context) {
    final safeSize = widget.size.isFinite && widget.size > 0.0
        ? widget.size
        : 160.0;
    final radius = BorderRadius.circular(
      widget.borderRadius.isFinite && widget.borderRadius >= 0.0
          ? widget.borderRadius
          : SeaowShapes.md,
    );
    final matrix = _matrix;

    if (matrix == null) {
      final scheme = Theme.of(context).colorScheme;
      return SizedBox.square(
        dimension: safeSize,
        child: DecoratedBox(
          key: QrCodeWidget.fallbackKey,
          decoration: BoxDecoration(
            color: scheme.surfaceContainerHighest,
            borderRadius: radius,
          ),
        ),
      );
    }

    Widget painted = SizedBox.square(
      dimension: safeSize,
      child: DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(
          borderRadius: radius,
          border: Border.all(
            color: SeaowLightColors.borderHairline,
            width: 1.0,
          ),
        ),
        child: ClipRRect(
          borderRadius: radius,
          clipBehavior: Clip.antiAlias,
          child: CustomPaint(
            key: QrCodeWidget.canvasKey,
            size: Size.square(safeSize),
            painter: QrCodePainter(
              matrix: matrix,
              quietZoneModules: widget.quietZoneModules,
              backgroundColor: widget.backgroundColor,
              moduleColor: widget.moduleColor,
            ),
          ),
        ),
      ),
    );

    if (widget.semanticLabel != null && widget.semanticLabel!.isNotEmpty) {
      painted = Semantics(
        image: true,
        label: widget.semanticLabel,
        child: ExcludeSemantics(child: painted),
      );
    }

    return painted;
  }
}

/// CustomPainter rendering a [QrMatrix] with seam-free module geometry.
class QrCodePainter extends CustomPainter {
  const QrCodePainter({
    required this.matrix,
    this.quietZoneModules = 4,
    this.backgroundColor = const Color(0xFFFFFFFF),
    this.moduleColor = SeaowLightColors.onSurface,
  });

  final QrMatrix matrix;
  final int quietZoneModules;
  final Color backgroundColor;
  final Color moduleColor;

  @override
  void paint(Canvas canvas, Size size) {
    final side = math.min(size.width, size.height);
    if (!side.isFinite || side <= 0.0) {
      return;
    }
    canvas.drawRect(
      Offset.zero & size,
      Paint()
        ..color = backgroundColor
        ..style = PaintingStyle.fill
        ..isAntiAlias = false,
    );

    final quiet = math.max(0, quietZoneModules);
    final totalModules = matrix.size + quiet * 2;
    final modulePx = side / totalModules;
    final ox = (size.width - side) / 2.0 + quiet * modulePx;
    final oy = (size.height - side) / 2.0 + quiet * modulePx;

    final darkPaint = Paint()
      ..color = moduleColor
      ..style = PaintingStyle.fill
      ..isAntiAlias = false;

    final overlap = math.min(0.25, modulePx * 0.08);
    for (var r = 0; r < matrix.size; r++) {
      final top = oy + r * modulePx;
      final bottom = top + modulePx + overlap;
      for (var c = 0; c < matrix.size; c++) {
        if (!matrix.moduleAt(r, c)) {
          continue;
        }
        final left = ox + c * modulePx;
        final right = left + modulePx + overlap;
        canvas.drawRect(Rect.fromLTRB(left, top, right, bottom), darkPaint);
      }
    }
  }

  @override
  bool shouldRepaint(covariant QrCodePainter oldDelegate) {
    return matrix != oldDelegate.matrix ||
        quietZoneModules != oldDelegate.quietZoneModules ||
        backgroundColor != oldDelegate.backgroundColor ||
        moduleColor != oldDelegate.moduleColor;
  }
}
