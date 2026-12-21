import 'package:material_ui/material_ui.dart';

import '../l10n/seaow_strings.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';

/// Symmetrical 3-tab floating capsule (`Paroles · Focus · File d'attente`)
/// anchored at the bottom of Mobile Now Playing with smooth `1/3 -> 2/3`
/// liquid fusion whenever `Focus` combines with `Paroles` or `File d'attente`.
class FusedNowPlayingPill extends StatefulWidget {
  const FusedNowPlayingPill({
    super.key,
    required this.activeSideTab,
    required this.focusActive,
    required this.strings,
    required this.onToggleLyrics,
    required this.onToggleFocus,
    required this.onToggleQueue,
  });

  final FusedPillTab? activeSideTab;
  final bool focusActive;
  final SeaowStrings strings;
  final VoidCallback onToggleLyrics;
  final VoidCallback onToggleFocus;
  final VoidCallback onToggleQueue;

  @override
  State<FusedNowPlayingPill> createState() => _FusedNowPlayingPillState();
}

class _FusedNowPlayingPillState extends State<FusedNowPlayingPill> {
  static const Curve _liquidSpringCurve = Cubic(0.22, 1.08, 0.36, 1.0);
  static const Duration _geometryDuration = Duration(milliseconds: 260);
  static const Duration _opacityDuration = Duration(milliseconds: 180);

  double _lastStartFraction = 1.0 / 3.0;
  double _lastWidthFraction = 1.0 / 3.0;

  @override
  void initState() {
    super.initState();
    _syncLastVisibleGeometry();
  }

  @override
  void didUpdateWidget(covariant FusedNowPlayingPill oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncLastVisibleGeometry();
  }

  void _syncLastVisibleGeometry() {
    final geometry = SeaowTypography.computeFusedPillCapsule(
      activeSideTab: widget.activeSideTab,
      focusActive: widget.focusActive,
    );
    if (geometry.visible) {
      _lastStartFraction = geometry.startFraction;
      _lastWidthFraction = geometry.widthFraction;
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final geometry = SeaowTypography.computeFusedPillCapsule(
      activeSideTab: widget.activeSideTab,
      focusActive: widget.focusActive,
    );
    final startFraction = geometry.visible
        ? geometry.startFraction
        : _lastStartFraction;
    final widthFraction = geometry.visible
        ? geometry.widthFraction
        : _lastWidthFraction;

    final lyricsSelected = widget.activeSideTab == FusedPillTab.lyrics;
    final queueSelected = widget.activeSideTab == FusedPillTab.queue;
    final focusSelected = widget.focusActive;

    return Center(
      child: ConstrainedBox(
        key: const ValueKey<String>('mobile_fused_pill'),
        constraints: const BoxConstraints(maxWidth: 324.0),
        child: SizedBox(
          width: double.infinity,
          height: SeaowTypography.fusedPillHeight,
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: ext.navCapsuleBackground,
              borderRadius: SeaowShapes.xlRadius,
              border: Border.all(color: ext.navCapsuleRim, width: 1.0),
              boxShadow: const <BoxShadow>[
                BoxShadow(
                  color: Color(0x33000000),
                  blurRadius: 16.0,
                  offset: Offset(0.0, 6.0),
                ),
              ],
            ),
            child: Padding(
              padding: const EdgeInsets.all(4.0),
              child: LayoutBuilder(
                builder: (BuildContext context, BoxConstraints constraints) {
                  final innerWidth = constraints.maxWidth;
                  final innerHeight = constraints.maxHeight;
                  final capsuleLeft = innerWidth * startFraction;
                  final capsuleWidth = innerWidth * widthFraction;

                  return Stack(
                    children: <Widget>[
                      AnimatedPositioned(
                        duration: _geometryDuration,
                        curve: _liquidSpringCurve,
                        left: capsuleLeft,
                        top: 0.0,
                        width: capsuleWidth,
                        height: innerHeight,
                        child: AnimatedOpacity(
                          duration: _opacityDuration,
                          opacity: geometry.visible ? 1.0 : 0.0,
                          child: DecoratedBox(
                            key: const ValueKey<String>(
                              'mobile_fused_pill_capsule',
                            ),
                            decoration: BoxDecoration(
                              color: scheme.secondaryContainer,
                              borderRadius: SeaowShapes.fullRadius,
                            ),
                          ),
                        ),
                      ),
                      Material(
                        type: MaterialType.transparency,
                        child: Row(
                          children: <Widget>[
                            Expanded(
                              child: _FusedPillTabButton(
                                key: const ValueKey<String>(
                                  'mobile_np_tab_lyrics',
                                ),
                                glyph: SeaowIcons.lyrics,
                                label: widget.strings.tabLyrics,
                                selected: lyricsSelected,
                                foregroundColor: lyricsSelected
                                    ? scheme.onSecondaryContainer
                                    : scheme.onSurfaceVariant,
                                onTap: widget.onToggleLyrics,
                              ),
                            ),
                            Expanded(
                              child: _FusedPillTabButton(
                                key: const ValueKey<String>(
                                  'mobile_np_tab_focus',
                                ),
                                glyph: SeaowIcons.focus,
                                label: widget.strings.tabFocus,
                                selected: focusSelected,
                                foregroundColor: focusSelected
                                    ? scheme.primary
                                    : scheme.onSurfaceVariant,
                                onTap: widget.onToggleFocus,
                              ),
                            ),
                            Expanded(
                              child: _FusedPillTabButton(
                                key: const ValueKey<String>(
                                  'mobile_np_tab_queue',
                                ),
                                glyph: SeaowIcons.queue,
                                label: widget.strings.tabQueue,
                                selected: queueSelected,
                                foregroundColor: queueSelected
                                    ? scheme.onSecondaryContainer
                                    : scheme.onSurfaceVariant,
                                onTap: widget.onToggleQueue,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _FusedPillTabButton extends StatelessWidget {
  const _FusedPillTabButton({
    super.key,
    required this.glyph,
    required this.label,
    required this.selected,
    required this.foregroundColor,
    required this.onTap,
  });

  final SeaowIconGlyph glyph;
  final String label;
  final bool selected;
  final Color foregroundColor;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      button: true,
      selected: selected,
      label: label,
      child: InkWell(
        borderRadius: BorderRadius.circular(25.0),
        onTap: onTap,
        child: SizedBox(
          height: double.infinity,
          child: Center(
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 4.0),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.center,
                children: <Widget>[
                  SeaowIcon(glyph, size: 18.0, color: foregroundColor),
                  const SizedBox(height: 2.0),
                  Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    textAlign: TextAlign.center,
                    style: SeaowTypography.pillTabLabel.copyWith(
                      fontWeight: selected ? FontWeight.w600 : FontWeight.w500,
                      color: foregroundColor,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
