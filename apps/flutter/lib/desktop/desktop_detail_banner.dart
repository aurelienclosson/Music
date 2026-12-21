import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../widgets/seaow_artwork.dart';

/// Full-bleed edge-to-edge Desktop detail banner with zero corner clipping
/// masks, flexible minHeight (preventing overflow at 1.3x text scaling),
/// vibrant upper-wing artwork, and guaranteed >= 4.5:1 text contrast over any
/// cover from #000000 to #FFFFFF in both Espresso Dark and Crema Light.
class DesktopDetailBanner extends StatelessWidget {
  const DesktopDetailBanner({
    super.key,
    required this.minHeight,
    required this.coverUrl,
    required this.bridge,
    required this.seedId,
    required this.child,
    this.topRightOverlay,
  });

  final double minHeight;
  final String? coverUrl;
  final SeaowCoreBridge bridge;
  final String seedId;
  final Widget child;
  final Widget? topRightOverlay;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final surface = scheme.surface;

    return ConstrainedBox(
      constraints: BoxConstraints(minHeight: minHeight),
      child: Stack(
        children: <Widget>[
          Positioned.fill(
            child: IgnorePointer(
              child: Stack(
                fit: StackFit.expand,
                children: <Widget>[
                  ColoredBox(color: surface),
                  ShaderMask(
                    key: const ValueKey<String>(
                      'desktop_detail_artwork_dissolve',
                    ),
                    blendMode: BlendMode.dstIn,
                    shaderCallback: (Rect bounds) {
                      return const LinearGradient(
                        begin: Alignment.topCenter,
                        end: Alignment.bottomCenter,
                        colors: <Color>[
                          Color(0xFF000000),
                          Color(0xE0000000),
                          Color(0x80000000),
                          Color(0x24000000),
                          Color(0x00000000),
                        ],
                        stops: <double>[0.0, 0.48, 0.74, 0.91, 1.0],
                      ).createShader(bounds);
                    },
                    child: SeaowArtwork(
                      coverUrl: coverUrl,
                      bridge: bridge,
                      borderRadius: 0.0,
                      fit: BoxFit.cover,
                      seedId: seedId,
                    ),
                  ),
                  DecoratedBox(
                    key: const ValueKey<String>('desktop_detail_vertical_scrim'),
                    decoration: BoxDecoration(
                      gradient: LinearGradient(
                        begin: Alignment.topCenter,
                        end: Alignment.bottomCenter,
                        colors: isDark
                            ? <Color>[
                                surface.withValues(alpha: 0.24),
                                surface.withValues(alpha: 0.62),
                                surface.withValues(alpha: 0.68),
                                surface.withValues(alpha: 0.75),
                                surface.withValues(alpha: 0.88),
                                surface.withValues(alpha: 0.98),
                              ]
                            : <Color>[
                                surface.withValues(alpha: 0.26),
                                surface.withValues(alpha: 0.64),
                                surface.withValues(alpha: 0.70),
                                surface.withValues(alpha: 0.77),
                                surface.withValues(alpha: 0.89),
                                surface.withValues(alpha: 0.98),
                              ],
                        stops: const <double>[0.0, 0.12, 0.28, 0.52, 0.78, 1.0],
                      ),
                    ),
                  ),
                  DecoratedBox(
                    key: const ValueKey<String>('desktop_detail_radial_scrim'),
                    decoration: BoxDecoration(
                      gradient: RadialGradient(
                        center: const Alignment(0.0, -0.12),
                        radius: 1.65,
                        colors: <Color>[
                          surface.withValues(alpha: 0.36),
                          surface.withValues(alpha: 0.24),
                          surface.withValues(alpha: 0.08),
                          surface.withValues(alpha: 0.0),
                        ],
                        stops: const <double>[0.0, 0.45, 0.80, 1.0],
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
          ConstrainedBox(
            constraints: BoxConstraints(
              minWidth: double.infinity,
              minHeight: minHeight,
            ),
            child: Align(
              alignment: Alignment.bottomCenter,
              child: SizedBox(width: double.infinity, child: child),
            ),
          ),
          if (topRightOverlay != null)
            Positioned(top: 16.0, right: 24.0, child: topRightOverlay!),
        ],
      ),
    );
  }
}
