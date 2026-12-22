import 'dart:async';

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:material_ui/material_ui.dart';

import '../state/app_controller.dart';
import 'mobile_bottom_chrome.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_explore_screen.dart';
import 'mobile_home_screen.dart';
import 'mobile_library_screen.dart';

/// Lightweight imperative handle for [MobilePrimaryTabsPager] supporting
/// animated tab switches and instant jumps (e.g. session reset / detail pop).
class SeaowTabPagerController {
  void Function(int index, {required bool animate})? _attach;

  void animateTo(int index) => _attach?.call(index, animate: true);
  void jumpTo(int index) => _attach?.call(index, animate: false);
}

/// Keep-alive horizontal 1:1 finger-swipeable pager for the 3 primary Mobile
/// tabs (`Accueil ↔ Recherche ↔ Bibliothèque`) without enclosing tabs in a
/// horizontal [Scrollable] (so inner `Scrollable.ensureVisible` on horizontal
/// mood chips and carousels never yanks the active tab away).
class MobilePrimaryTabsPager extends StatefulWidget {
  const MobilePrimaryTabsPager({
    super.key,
    required this.pagerController,
    required this.activeTab,
    required this.controller,
    required this.bottomPadding,
    required this.actions,
    required this.showIdleNoTrackHint,
    required this.onTabChanged,
    required this.onPageProgressChanged,
    this.currentHourOverride,
  });

  final SeaowTabPagerController pagerController;
  final MobileNavTab activeTab;
  final AppController controller;
  final double bottomPadding;
  final MobileBrowseActions actions;
  final bool showIdleNoTrackHint;
  final ValueChanged<MobileNavTab> onTabChanged;
  final ValueChanged<double?> onPageProgressChanged;
  final int? currentHourOverride;

  @override
  State<MobilePrimaryTabsPager> createState() => _MobilePrimaryTabsPagerState();
}

class _MobilePrimaryTabsPagerState extends State<MobilePrimaryTabsPager>
    with SingleTickerProviderStateMixin {
  static const int _pageCount = 3;
  late final AnimationController _pageAnim;
  bool _dragging = false;
  double _lastReported = -1.0;

  @override
  void initState() {
    super.initState();
    _pageAnim = AnimationController(
      vsync: this,
      lowerBound: -0.22,
      upperBound: (_pageCount - 1) + 0.22,
      value: widget.activeTab.index.toDouble(),
    )..addListener(_onAnimTick);
    widget.pagerController._attach = _handleCommand;
  }

  @override
  void didUpdateWidget(covariant MobilePrimaryTabsPager oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.pagerController != widget.pagerController) {
      oldWidget.pagerController._attach = null;
      widget.pagerController._attach = _handleCommand;
    }
  }

  @override
  void dispose() {
    if (widget.pagerController._attach == _handleCommand) {
      widget.pagerController._attach = null;
    }
    _pageAnim.removeListener(_onAnimTick);
    _pageAnim.dispose();
    super.dispose();
  }

  void _onAnimTick() {
    final v = _pageAnim.value.clamp(0.0, (_pageCount - 1).toDouble());
    if ((v - _lastReported).abs() > 0.002) {
      _lastReported = v;
      widget.onPageProgressChanged(v);
    }
  }

  void _handleCommand(int index, {required bool animate}) {
    final target = index.clamp(0, _pageCount - 1).toDouble();
    if (!animate) {
      _pageAnim.stop();
      _pageAnim.value = target;
      _lastReported = target;
      widget.onPageProgressChanged(null);
      return;
    }
    unawaited(
      _pageAnim
          .animateTo(
            target,
            duration: const Duration(milliseconds: 240),
            curve: Curves.easeOutCubic,
          )
          .whenComplete(() {
            if (mounted && !_dragging) {
              widget.onPageProgressChanged(null);
            }
          }),
    );
  }

  void _onHorizontalDragStart(DragStartDetails details) {
    _pageAnim.stop();
    setState(() => _dragging = true);
  }

  void _onHorizontalDragUpdate(DragUpdateDetails details, double width) {
    if (width <= 0.0) return;
    final rawNext = _pageAnim.value - details.delta.dx / width;
    final maxPage = (_pageCount - 1).toDouble();
    // Apply soft rubber-band resistance past the outer Home/Library edges.
    final clamped = rawNext < 0.0
        ? (rawNext * 0.35).clamp(-0.18, 0.0)
        : (rawNext > maxPage
              ? (maxPage + (rawNext - maxPage) * 0.35).clamp(
                  maxPage,
                  maxPage + 0.18,
                )
              : rawNext);
    _pageAnim.value = clamped;
  }

  void _onHorizontalDragEnd(DragEndDetails details) {
    final vx = details.primaryVelocity ?? 0.0;
    final current = _pageAnim.value;
    int targetIdx;
    if (vx < -320.0) {
      targetIdx = (current.floor() + 1).clamp(0, _pageCount - 1);
    } else if (vx > 320.0) {
      targetIdx = (current.ceil() - 1).clamp(0, _pageCount - 1);
    } else {
      targetIdx = current.round().clamp(0, _pageCount - 1);
    }
    setState(() => _dragging = false);
    final nextTab = MobileNavTab.values[targetIdx];
    if (nextTab != widget.activeTab) {
      unawaited(HapticFeedback.selectionClick());
      widget.onTabChanged(nextTab);
    }
    _handleCommand(targetIdx, animate: true);
  }

  void _onHorizontalDragCancel() {
    if (!_dragging) return;
    setState(() => _dragging = false);
    _handleCommand(widget.activeTab.index, animate: true);
  }

  @override
  Widget build(BuildContext context) {
    final tabs = <Widget>[
      MobileHomeScreen(
        controller: widget.controller,
        bottomContentPadding: widget.bottomPadding,
        actions: widget.actions,
        showIdleNoTrackHint: widget.showIdleNoTrackHint,
        currentHourOverride: widget.currentHourOverride,
      ),
      MobileExploreScreen(
        controller: widget.controller,
        bottomContentPadding: widget.bottomPadding,
        actions: widget.actions,
      ),
      MobileLibraryScreen(
        controller: widget.controller,
        bottomContentPadding: widget.bottomPadding,
        actions: widget.actions,
      ),
    ];

    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints constraints) {
        final width = constraints.maxWidth;
        return GestureDetector(
          key: const ValueKey<String>('mobile_primary_tabs_pager'),
          behavior: HitTestBehavior.translucent,
          onHorizontalDragStart: _onHorizontalDragStart,
          onHorizontalDragUpdate: (DragUpdateDetails d) =>
              _onHorizontalDragUpdate(d, width),
          onHorizontalDragEnd: _onHorizontalDragEnd,
          onHorizontalDragCancel: _onHorizontalDragCancel,
          child: ClipRect(
            child: AnimatedBuilder(
              animation: _pageAnim,
              builder: (BuildContext context, Widget? _) {
                final page = _pageAnim.value;
                return Stack(
                  fit: StackFit.expand,
                  children: List<Widget>.generate(_pageCount, (int i) {
                    final delta = i - page;
                    final visible = delta.abs() < 0.999;
                    return Offstage(
                      offstage: !visible,
                      child: TickerMode(
                        enabled: visible,
                        child: Transform.translate(
                          offset: Offset(delta * width, 0.0),
                          child: tabs[i],
                        ),
                      ),
                    );
                  }),
                );
              },
            ),
          ),
        );
      },
    );
  }
}
