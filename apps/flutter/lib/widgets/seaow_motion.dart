import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'seaow_icons.dart';

/// Zero-arena-conflict tactile spring press feedback using raw pointer events
/// so nested [InkWell], [GestureDetector], and [PageView] widgets never fight.
class SeaowPressableScale extends StatefulWidget {
  const SeaowPressableScale({
    super.key,
    required this.child,
    this.pressedScale = 0.965,
    this.enabled = true,
  });

  final Widget child;
  final double pressedScale;
  final bool enabled;

  @override
  State<SeaowPressableScale> createState() => _SeaowPressableScaleState();
}

class _SeaowPressableScaleState extends State<SeaowPressableScale> {
  bool _down = false;

  void _setDown(bool next) {
    if (_down != next && mounted) {
      setState(() => _down = next);
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!widget.enabled) {
      return widget.child;
    }
    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (_) => _setDown(true),
      onPointerUp: (_) => _setDown(false),
      onPointerCancel: (_) => _setDown(false),
      child: AnimatedScale(
        scale: _down ? widget.pressedScale : 1.0,
        duration: _down
            ? const Duration(milliseconds: 95)
            : const Duration(milliseconds: 220),
        curve: _down ? Curves.easeOutQuad : Curves.easeOutBack,
        child: widget.child,
      ),
    );
  }
}

/// Tactile bouncy heart icon that pops with a spring overshoot when liked.
class SeaowAnimatedHeartIcon extends StatefulWidget {
  const SeaowAnimatedHeartIcon({
    super.key,
    required this.liked,
    this.size = 22.0,
    required this.likedColor,
    required this.unlikedColor,
  });

  final bool liked;
  final double size;
  final Color likedColor;
  final Color unlikedColor;

  @override
  State<SeaowAnimatedHeartIcon> createState() => _SeaowAnimatedHeartIconState();
}

class _SeaowAnimatedHeartIconState extends State<SeaowAnimatedHeartIcon>
    with SingleTickerProviderStateMixin {
  late final AnimationController _popController;
  late final Animation<double> _scale;

  @override
  void initState() {
    super.initState();
    _popController = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 300),
      value: 1.0,
    );
    _scale = TweenSequence<double>(<TweenSequenceItem<double>>[
      TweenSequenceItem<double>(
        tween: Tween<double>(begin: 1.0, end: 1.28)
            .chain(CurveTween(curve: Curves.easeOutCubic)),
        weight: 42.0,
      ),
      TweenSequenceItem<double>(
        tween: Tween<double>(begin: 1.28, end: 0.94)
            .chain(CurveTween(curve: Curves.easeInOut)),
        weight: 28.0,
      ),
      TweenSequenceItem<double>(
        tween: Tween<double>(begin: 0.94, end: 1.0)
            .chain(CurveTween(curve: Curves.easeOut)),
        weight: 30.0,
      ),
    ]).animate(_popController);
  }

  @override
  void didUpdateWidget(covariant SeaowAnimatedHeartIcon oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.liked != widget.liked) {
      unawaited(_popController.forward(from: 0.0));
    }
  }

  @override
  void dispose() {
    _popController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ScaleTransition(
      scale: _scale,
      child: SeaowIcon(
        widget.liked ? SeaowIcons.heartFilled : SeaowIcons.heartOutline,
        size: widget.size,
        color: widget.liked ? widget.likedColor : widget.unlikedColor,
      ),
    );
  }
}

/// Warm Espresso pulsing skeleton rows shown only on first-ever uncached loads
/// instead of a jarring centered spinner.
class SeaowSkeletonTrackList extends StatefulWidget {
  const SeaowSkeletonTrackList({
    super.key,
    this.itemCount = 6,
    this.horizontalPadding = 16.0,
  });

  final int itemCount;
  final double horizontalPadding;

  @override
  State<SeaowSkeletonTrackList> createState() => _SeaowSkeletonTrackListState();
}

class _SeaowSkeletonTrackListState extends State<SeaowSkeletonTrackList>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse;

  @override
  void initState() {
    super.initState();
    _pulse = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 1100),
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final reduced = MediaQuery.maybeDisableAnimationsOf(context) ?? false;
    if (!reduced && !_pulse.isAnimating) {
      unawaited(_pulse.repeat(reverse: true));
    } else if (reduced && _pulse.isAnimating) {
      _pulse.stop();
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return AnimatedBuilder(
      animation: _pulse,
      builder: (BuildContext context, Widget? _) {
        final alpha = 0.36 + 0.24 * Curves.easeInOut.transform(_pulse.value);
        final bone = scheme.surfaceContainerHighest.withValues(alpha: alpha);
        return Padding(
          padding: EdgeInsets.symmetric(
            horizontal: widget.horizontalPadding,
            vertical: 8.0,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: List<Widget>.generate(widget.itemCount, (int i) {
              final titleW = 135.0 + ((i * 47) % 85);
              final subW = 86.0 + ((i * 29) % 58);
              return Padding(
                padding: const EdgeInsets.symmetric(vertical: 8.0),
                child: Row(
                  children: <Widget>[
                    Container(
                      width: 50.0,
                      height: 50.0,
                      decoration: BoxDecoration(
                        color: bone,
                        borderRadius: SeaowShapes.mdRadius,
                      ),
                    ),
                    const SizedBox(width: 12.0),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Container(
                            width: titleW,
                            height: 13.0,
                            decoration: BoxDecoration(
                              color: bone,
                              borderRadius: SeaowShapes.fullRadius,
                            ),
                          ),
                          const SizedBox(height: 8.0),
                          Container(
                            width: subW,
                            height: 10.0,
                            decoration: BoxDecoration(
                              color: bone.withValues(alpha: alpha * 0.72),
                              borderRadius: SeaowShapes.fullRadius,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              );
            }),
          ),
        );
      },
    );
  }
}

/// Interactive left-edge 1:1 finger swipe-back wrapper for Mobile detail views.
class SeaowSwipeBackWrapper extends StatefulWidget {
  const SeaowSwipeBackWrapper({
    super.key,
    required this.onBack,
    required this.child,
    this.edgeWidth = 34.0,
  });

  final VoidCallback onBack;
  final Widget child;
  final double edgeWidth;

  @override
  State<SeaowSwipeBackWrapper> createState() => _SeaowSwipeBackWrapperState();
}

class _SeaowSwipeBackWrapperState extends State<SeaowSwipeBackWrapper> {
  double _dragX = 0.0;
  bool _trackingEdge = false;
  bool _crossedThreshold = false;

  void _onDragStart(DragStartDetails details) {
    if (details.localPosition.dx <= widget.edgeWidth) {
      _trackingEdge = true;
      _crossedThreshold = false;
    } else {
      _trackingEdge = false;
    }
  }

  void _onDragUpdate(DragUpdateDetails details) {
    if (!_trackingEdge) return;
    final next = (_dragX + details.delta.dx).clamp(0.0, 260.0);
    if (next >= 92.0 && !_crossedThreshold) {
      _crossedThreshold = true;
      unawaited(HapticFeedback.selectionClick());
    } else if (next < 80.0 && _crossedThreshold) {
      _crossedThreshold = false;
    }
    setState(() => _dragX = next);
  }

  void _onDragEnd(DragEndDetails details) {
    if (!_trackingEdge) return;
    final vx = details.primaryVelocity ?? 0.0;
    final shouldPop = _dragX >= 92.0 || (vx > 480.0 && _dragX >= 36.0);
    _trackingEdge = false;
    _crossedThreshold = false;
    setState(() => _dragX = 0.0);
    if (shouldPop) {
      widget.onBack();
    }
  }

  void _onDragCancel() {
    _trackingEdge = false;
    _crossedThreshold = false;
    if (_dragX != 0.0) {
      setState(() => _dragX = 0.0);
    }
  }

  @override
  Widget build(BuildContext context) {
    final progress = (_dragX / 260.0).clamp(0.0, 1.0);
    return Stack(
      fit: StackFit.expand,
      children: <Widget>[
        AnimatedContainer(
          duration: _trackingEdge
              ? Duration.zero
              : const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
          transform: Matrix4.translationValues(_dragX * 0.72, 0.0, 0.0),
          decoration: _dragX > 0.5
              ? BoxDecoration(
                  boxShadow: <BoxShadow>[
                    BoxShadow(
                      color: Colors.black.withValues(
                        alpha: 0.32 * (1.0 - progress * 0.4),
                      ),
                      blurRadius: 20.0,
                      offset: const Offset(-6.0, 0.0),
                    ),
                  ],
                )
              : null,
          child: widget.child,
        ),
        Positioned(
          left: 0.0,
          top: 0.0,
          bottom: 0.0,
          width: widget.edgeWidth,
          child: GestureDetector(
            key: const ValueKey<String>('mobile_swipe_back_edge'),
            behavior: HitTestBehavior.translucent,
            onHorizontalDragStart: _onDragStart,
            onHorizontalDragUpdate: _onDragUpdate,
            onHorizontalDragEnd: _onDragEnd,
            onHorizontalDragCancel: _onDragCancel,
          ),
        ),
      ],
    );
  }
}

/// Tactile swipe-right-to-queue wrapper for Mobile track rows (snaps back
/// cleanly without removing the row, firing a haptic tick + warm pill reveal).
class SeaowSwipeToQueueRow extends StatelessWidget {
  const SeaowSwipeToQueueRow({
    super.key,
    required this.rowKey,
    required this.label,
    required this.onQueue,
    required this.child,
  });

  final Key rowKey;
  final String label;
  final VoidCallback onQueue;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Dismissible(
      key: rowKey,
      direction: DismissDirection.startToEnd,
      dismissThresholds: const <DismissDirection, double>{
        DismissDirection.startToEnd: 0.24,
      },
      confirmDismiss: (DismissDirection _) async {
        unawaited(HapticFeedback.mediumImpact());
        onQueue();
        return false;
      },
      background: Container(
        margin: const EdgeInsets.symmetric(horizontal: 10.0, vertical: 3.0),
        padding: const EdgeInsets.symmetric(horizontal: 18.0),
        alignment: Alignment.centerLeft,
        decoration: BoxDecoration(
          color: scheme.primaryContainer,
          borderRadius: SeaowShapes.mdRadius,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            SeaowIcon(
              SeaowIcons.queue,
              size: 18.0,
              color: scheme.onPrimaryContainer,
            ),
            const SizedBox(width: 8.0),
            Text(
              label,
              style: SeaowTypography.trackTitle.copyWith(
                fontSize: 13.0,
                color: scheme.onPrimaryContainer,
              ),
            ),
          ],
        ),
      ),
      child: child,
    );
  }
}
