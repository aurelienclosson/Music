import 'package:material_ui/material_ui.dart';

/// Canonical rounded corner radii and shape borders for Mobile and Desktop.
abstract final class SeaowShapes {
  static const double xs = 4.0;
  static const double sm = 8.0;
  static const double md = 12.0;
  static const double lg = 16.0;
  static const double dock = 22.0;
  static const double miniPlayer = 24.0;
  static const double xl = 28.0;
  static const double full = 999.0;

  static const BorderRadius xsRadius = BorderRadius.all(Radius.circular(xs));
  static const BorderRadius smRadius = BorderRadius.all(Radius.circular(sm));
  static const BorderRadius mdRadius = BorderRadius.all(Radius.circular(md));
  static const BorderRadius lgRadius = BorderRadius.all(Radius.circular(lg));
  static const BorderRadius dockRadius = BorderRadius.all(
    Radius.circular(dock),
  );
  static const BorderRadius miniPlayerRadius = BorderRadius.all(
    Radius.circular(miniPlayer),
  );
  static const BorderRadius xlRadius = BorderRadius.all(Radius.circular(xl));
  static const BorderRadius fullRadius = BorderRadius.all(
    Radius.circular(full),
  );
  static const BorderRadius sheetTopRadius = BorderRadius.vertical(
    top: Radius.circular(xl),
  );

  static const OutlinedBorder circleShape = CircleBorder();
  static const OutlinedBorder pillShape = StadiumBorder();

  static RoundedRectangleBorder roundedShape(
    double radius, {
    BorderSide side = BorderSide.none,
  }) {
    return RoundedRectangleBorder(
      borderRadius: BorderRadius.all(Radius.circular(radius)),
      side: side,
    );
  }
}
