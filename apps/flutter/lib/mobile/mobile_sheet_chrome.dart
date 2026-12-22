import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../l10n/seaow_strings.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';

/// Localized tooltips for icon-only mobile player and sheet controls.
abstract final class MobileTooltips {
  static bool _isEn(SeaowStrings strings) => strings.locale == SeaowLocale.en;

  static String collapse(SeaowStrings s) => _isEn(s) ? 'Collapse' : 'Réduire';
  static String close(SeaowStrings s) => _isEn(s) ? 'Close' : 'Fermer';
  static String moreOptions(SeaowStrings s) =>
      _isEn(s) ? 'More options' : 'Plus d\'options';
  static String play(SeaowStrings s) => _isEn(s) ? 'Play' : 'Lecture';
  static String pause(SeaowStrings s) => 'Pause';
  static String previous(SeaowStrings s) => _isEn(s) ? 'Previous' : 'Précédent';
  static String next(SeaowStrings s) => _isEn(s) ? 'Next' : 'Suivant';
  static String shuffle(SeaowStrings s) => _isEn(s) ? 'Shuffle' : 'Aléatoire';
  static String repeat(SeaowStrings s) => _isEn(s) ? 'Repeat' : 'Répéter';
  static String remove(SeaowStrings s) => _isEn(s) ? 'Remove' : 'Retirer';
  static String systemOutputSwitcher(SeaowStrings s) =>
      _isEn(s) ? 'System output' : 'Sortie système';
}

/// Reusable 28dp top-rounded modal bottom sheet backdrop with tap-outside
/// dismissal, interactive 1:1 drag-down handle dismissal, and scrollbar-free
/// scrollable content.
class MobileSheetBackdrop extends StatefulWidget {
  const MobileSheetBackdrop({
    super.key,
    required this.onClose,
    required this.child,
    this.sheetKey,
    this.maxHeightFactor = 0.92,
    this.contentPadding = const EdgeInsets.fromLTRB(20.0, 4.0, 20.0, 24.0),
    this.scrollable = true,
  });

  final VoidCallback onClose;
  final Widget child;
  final Key? sheetKey;
  final double maxHeightFactor;
  final EdgeInsetsGeometry contentPadding;
  final bool scrollable;

  @override
  State<MobileSheetBackdrop> createState() => _MobileSheetBackdropState();
}

class _MobileSheetBackdropState extends State<MobileSheetBackdrop> {
  double _dragY = 0.0;
  bool _dragging = false;

  void _onDragUpdate(DragUpdateDetails details) {
    final next = (_dragY + details.delta.dy).clamp(0.0, 320.0);
    setState(() {
      _dragging = true;
      _dragY = next;
    });
  }

  void _onDragEnd(DragEndDetails details) {
    final vy = details.primaryVelocity ?? 0.0;
    final dismiss = _dragY >= 92.0 || (vy > 420.0 && _dragY >= 24.0);
    setState(() {
      _dragging = false;
      _dragY = 0.0;
    });
    if (dismiss) {
      unawaited(HapticFeedback.selectionClick());
      widget.onClose();
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final media = MediaQuery.of(context);
    final maxHeight = math.max(240.0, media.size.height * widget.maxHeightFactor);
    final bottomInset = media.viewInsets.bottom;
    final scrimFactor = (1.0 - (_dragY / 320.0) * 0.55).clamp(0.35, 1.0);

    return Material(
      type: MaterialType.transparency,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          GestureDetector(
            key: const ValueKey<String>('mobile_sheet_scrim'),
            behavior: HitTestBehavior.opaque,
            onTap: widget.onClose,
            child: ColoredBox(
              color: ext.modalScrim.withValues(
                alpha: ext.modalScrim.a * scrimFactor,
              ),
            ),
          ),
          Align(
            alignment: Alignment.bottomCenter,
            child: Padding(
              padding: EdgeInsets.only(bottom: bottomInset),
              child: AnimatedContainer(
                duration: _dragging
                    ? Duration.zero
                    : const Duration(milliseconds: 220),
                curve: Curves.easeOutCubic,
                transform: Matrix4.translationValues(0.0, _dragY, 0.0),
                child: ConstrainedBox(
                  constraints: BoxConstraints(
                    maxWidth: 560.0,
                    maxHeight: math.max(180.0, maxHeight - bottomInset),
                  ),
                  child: Material(
                    key: widget.sheetKey,
                    color: scheme.surfaceContainerHigh,
                    elevation: 8.0,
                    shadowColor: Colors.black.withValues(alpha: 0.45),
                    shape: const RoundedRectangleBorder(
                      borderRadius: SeaowShapes.sheetTopRadius,
                    ),
                    clipBehavior: Clip.antiAlias,
                    child: SafeArea(
                      top: false,
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onVerticalDragUpdate: _onDragUpdate,
                            onVerticalDragEnd: _onDragEnd,
                            onVerticalDragCancel: () {
                              if (_dragY != 0.0 || _dragging) {
                                setState(() {
                                  _dragging = false;
                                  _dragY = 0.0;
                                });
                              }
                            },
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                vertical: 10.0,
                              ),
                              child: Center(
                                child: Container(
                                  width: 36.0,
                                  height: 4.0,
                                  decoration: BoxDecoration(
                                    color: scheme.outline.withValues(
                                      alpha: 0.42,
                                    ),
                                    borderRadius: SeaowShapes.fullRadius,
                                  ),
                                ),
                              ),
                            ),
                          ),
                          if (widget.scrollable)
                            Flexible(
                              child: SingleChildScrollView(
                                physics: const ClampingScrollPhysics(),
                                padding: widget.contentPadding,
                                child: widget.child,
                              ),
                            )
                          else
                            Flexible(
                              child: Padding(
                                padding: widget.contentPadding,
                                child: widget.child,
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Standard mobile sheet title bar with a 40dp circular tonal close button.
class MobileSheetHeader extends StatelessWidget {
  const MobileSheetHeader({
    super.key,
    required this.title,
    required this.closeTooltip,
    required this.onClose,
    this.closeButtonKey,
  });

  final String title;
  final String closeTooltip;
  final VoidCallback onClose;
  final Key? closeButtonKey;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Row(
      children: <Widget>[
        Expanded(
          child: Text(
            title,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: SeaowTypography.screenTitle.copyWith(
              fontSize: 22.0,
              color: scheme.onSurface,
            ),
          ),
        ),
        const SizedBox(width: 12.0),
        Tooltip(
          message: closeTooltip,
          child: Material(
            color: scheme.surfaceContainerHighest,
            shape: SeaowShapes.circleShape,
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              key: closeButtonKey,
              customBorder: SeaowShapes.circleShape,
              onTap: onClose,
              child: SizedBox(
                width: SeaowTypography.minTouchTarget,
                height: SeaowTypography.minTouchTarget,
                child: Center(
                  child: SeaowIcon(
                    SeaowIcons.close,
                    size: 18.0,
                    color: scheme.onSurface,
                  ),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// Reusable 40dp circular frosted chrome button for full-bleed player stages.
class MobileFrostedCircleButton extends StatelessWidget {
  const MobileFrostedCircleButton({
    super.key,
    required this.child,
    required this.onPressed,
    required this.tooltip,
    this.buttonKey,
    this.size = 40.0,
    this.overLightArtwork = false,
  });

  final Widget child;
  final VoidCallback? onPressed;
  final String tooltip;
  final Key? buttonKey;
  final double size;
  final bool overLightArtwork;

  @override
  Widget build(BuildContext context) {
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final Color plateColor;
    final Color rimColor;
    if (isDark) {
      plateColor = overLightArtwork
          ? const Color(0xBD161210)
          : const Color(0xA61D1815);
      rimColor = Colors.white.withValues(alpha: 0.18);
    } else {
      plateColor = const Color(0xD9FFF8F4);
      rimColor = const Color(0x26211A16);
    }

    return Tooltip(
      message: tooltip,
      child: Material(
        color: plateColor,
        shape: CircleBorder(side: BorderSide(color: rimColor, width: 1.0)),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: buttonKey,
          customBorder: SeaowShapes.circleShape,
          onTap: onPressed,
          child: SizedBox(width: size, height: size, child: Center(child: child)),
        ),
      ),
    );
  }
}
