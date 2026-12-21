import 'dart:async';

import 'package:flutter/foundation.dart' show listEquals;
import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_typography.dart';

bool _isInstrumentalCodePoint(int rune) {
  return rune == 0x20 ||
      rune == 0x09 ||
      rune == 0x0A ||
      rune == 0x0D ||
      rune == 0x2669 ||
      rune == 0x266A ||
      rune == 0x266B ||
      rune == 0x266C ||
      rune == 0x2026 ||
      rune == 0x2E ||
      rune == 0x2A;
}

/// Returns `true` when [raw] contains only whitespace or instrumental symbols
/// after Unicode whitespace sanitization.
bool isInstrumentalLyricLine(String raw) {
  final clean = sanitizeDisplayText(raw).trim();
  if (clean.isEmpty) {
    return true;
  }
  for (final rune in clean.runes) {
    if (!_isInstrumentalCodePoint(rune)) {
      return false;
    }
  }
  return true;
}

/// Sanitizes [raw] and normalizes empty or instrumental marker lines into
/// [instrumentalMarker] (`'• • •'` by default).
String normalizeLyricDisplayLine(
  String raw, {
  String instrumentalMarker = '\u{2022} \u{2022} \u{2022}',
}) {
  final clean = sanitizeDisplayText(raw);
  if (isInstrumentalLyricLine(clean)) {
    return instrumentalMarker;
  }
  return clean.trim();
}

/// Centered, borderless, unboxed auto-scrolling synced lyrics panel with
/// instrumental dot markers, zero visible scrollbars, and top/bottom alpha fade.
class LyricsPanel extends StatefulWidget {
  const LyricsPanel({
    super.key,
    required this.lyrics,
    required this.positionSeconds,
    required this.strings,
    this.loading = false,
    this.hasTrack = true,
    this.errorMessage,
    this.desktop = false,
    this.centered = true,
    this.activeColor,
    this.inactiveColor,
    this.horizontalPadding = 24.0,
    this.lineSpacing = 18.0,
    this.scrollController,
    this.scrollAnimationDuration = const Duration(milliseconds: 340),
    this.onSeekLine,
  });

  static const Key shaderMaskKey = ValueKey<String>('lyrics_edge_fade_mask');
  static const Key scrollViewKey = ValueKey<String>('lyrics_scroll_view');
  static const List<double> fadeStops = <double>[0.0, 0.10, 0.88, 1.0];

  final LyricsData lyrics;
  final double positionSeconds;
  final SeaowStrings strings;
  final bool loading;
  final bool hasTrack;
  final String? errorMessage;
  final bool desktop;
  final bool centered;
  final Color? activeColor;
  final Color? inactiveColor;
  final double horizontalPadding;
  final double lineSpacing;
  final ScrollController? scrollController;
  final Duration scrollAnimationDuration;
  final ValueChanged<double>? onSeekLine;

  @override
  State<LyricsPanel> createState() => _LyricsPanelState();
}

class _LyricsPanelState extends State<LyricsPanel> {
  ScrollController? _ownedController;
  final List<ScrollController> _pendingDisposeControllers =
      <ScrollController>[];
  List<GlobalKey> _lineKeys = <GlobalKey>[];
  DateTime? _manualScrollPauseUntil;
  int _lastActiveIndex = -1;

  void _drainPendingDisposals() {
    for (final controller in _pendingDisposeControllers) {
      controller.dispose();
    }
    _pendingDisposeControllers.clear();
  }

  ScrollController get _effectiveController =>
      widget.scrollController ?? (_ownedController ??= ScrollController());

  int get _currentActiveIndex => widget.lyrics.synced
      ? findActiveLyricIndex(widget.lyrics.lines, widget.positionSeconds)
      : -1;

  bool get _isManualScrollPaused {
    final until = _manualScrollPauseUntil;
    return until != null && DateTime.now().isBefore(until);
  }

  void _syncLineKeys(int count) {
    if (_lineKeys.length == count) {
      return;
    }
    _lineKeys = List<GlobalKey>.generate(count, (_) => GlobalKey());
  }

  @override
  void initState() {
    super.initState();
    _syncLineKeys(widget.lyrics.lines.length);
    _lastActiveIndex = _currentActiveIndex;
    if (_lastActiveIndex >= 0) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _scrollActiveLineToCenter(_lastActiveIndex, animate: false);
      });
    }
  }

  @override
  void didUpdateWidget(covariant LyricsPanel oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.scrollController == null && widget.scrollController != null) {
      final previousOwned = _ownedController;
      _ownedController = null;
      if (previousOwned != null) {
        _pendingDisposeControllers.add(previousOwned);
        WidgetsBinding.instance.addPostFrameCallback((_) {
          _drainPendingDisposals();
        });
      }
    }

    final linesChanged = !listEquals(
      oldWidget.lyrics.lines,
      widget.lyrics.lines,
    );
    final trackBecameReady =
        !oldWidget.hasTrack && widget.hasTrack && widget.lyrics.lines.isNotEmpty;
    if (linesChanged) {
      _syncLineKeys(widget.lyrics.lines.length);
      _manualScrollPauseUntil = null;
    }

    final nextActive = _currentActiveIndex;
    final activeChanged = nextActive != _lastActiveIndex;
    _lastActiveIndex = nextActive;

    if (nextActive >= 0 &&
        (activeChanged || linesChanged || trackBecameReady) &&
        !_isManualScrollPaused) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        _scrollActiveLineToCenter(
          nextActive,
          animate: !linesChanged && !trackBecameReady,
        );
      });
    }
  }

  @override
  void dispose() {
    _drainPendingDisposals();
    _ownedController?.dispose();
    _ownedController = null;
    super.dispose();
  }

  void _scrollActiveLineToCenter(int index, {required bool animate}) {
    if (!mounted ||
        index < 0 ||
        index >= _lineKeys.length ||
        !_effectiveController.hasClients) {
      return;
    }
    final lineContext = _lineKeys[index].currentContext;
    if (lineContext == null) {
      return;
    }
    unawaited(
      Scrollable.ensureVisible(
        lineContext,
        alignment: 0.5,
        duration: animate ? widget.scrollAnimationDuration : Duration.zero,
        curve: Curves.easeOutCubic,
      ),
    );
  }

  bool _handleUserScroll(UserScrollNotification notification) {
    if (notification.direction == ScrollDirection.forward ||
        notification.direction == ScrollDirection.reverse) {
      _manualScrollPauseUntil = DateTime.now().add(const Duration(seconds: 4));
    }
    return false;
  }

  Widget _buildCenteredMessage(BuildContext context, String message) {
    final scheme = Theme.of(context).colorScheme;
    return Center(
      child: Padding(
        padding: EdgeInsets.symmetric(horizontal: widget.horizontalPadding),
        child: Text(
          message,
          textAlign: TextAlign.center,
          style: SeaowTypography.body.copyWith(color: scheme.onSurfaceVariant),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;

    if (widget.loading && widget.lyrics.isEmpty) {
      return Center(
        child: Padding(
          padding: EdgeInsets.symmetric(horizontal: widget.horizontalPadding),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              CircularProgressIndicator(color: scheme.primary),
              const SizedBox(height: 12.0),
              Text(
                widget.strings.lyricsLoading,
                textAlign: TextAlign.center,
                style: SeaowTypography.body.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      );
    }

    if (!widget.hasTrack) {
      return _buildCenteredMessage(context, widget.strings.lyricsEmptyPrompt);
    }

    final cleanError = sanitizeNullableDisplayText(widget.errorMessage)?.trim();
    if (cleanError != null && cleanError.isNotEmpty && widget.lyrics.isEmpty) {
      return _buildCenteredMessage(context, cleanError);
    }

    if (widget.lyrics.isEmpty) {
      return _buildCenteredMessage(context, widget.strings.lyricsNone);
    }

    final activeIdx = _currentActiveIndex;
    final activeBase = widget.desktop
        ? SeaowTypography.lyricsActiveDesktop
        : SeaowTypography.lyricsActiveMobile;
    final inactiveBase = widget.desktop
        ? SeaowTypography.lyricsInactiveDesktop
        : SeaowTypography.lyricsInactiveMobile;
    final resolvedActiveColor = widget.activeColor ?? scheme.onSurface;
    final resolvedInactiveColor =
        widget.inactiveColor ??
        scheme.onSurfaceVariant.withValues(alpha: isDark ? 0.72 : 0.80);
    final align = widget.centered ? TextAlign.center : TextAlign.start;

    final lineWidgets = <Widget>[];
    for (var i = 0; i < widget.lyrics.lines.length; i++) {
      final line = widget.lyrics.lines[i];
      final isSynced = widget.lyrics.synced;
      final isActive = isSynced && i == activeIdx;
      final canSeek =
          isSynced && line.startMs != null && widget.onSeekLine != null;
      final displayText = normalizeLyricDisplayLine(
        line.text,
        instrumentalMarker: widget.strings.lyricsInstrumentalDots,
      );

      final textStyle = isSynced
          ? (isActive
                ? activeBase.copyWith(color: resolvedActiveColor)
                : inactiveBase.copyWith(color: resolvedInactiveColor))
          : inactiveBase.copyWith(color: resolvedActiveColor);

      Widget lineChild = Padding(
        key: _lineKeys[i],
        padding: EdgeInsets.symmetric(vertical: widget.lineSpacing * 0.5),
        child: AnimatedDefaultTextStyle(
          duration: const Duration(milliseconds: 220),
          curve: Curves.easeOutCubic,
          style: textStyle,
          child: Text(displayText, textAlign: align),
        ),
      );

      if (canSeek) {
        final targetSeconds = line.startMs! / 1000.0;
        lineChild = MouseRegion(
          cursor: SystemMouseCursors.click,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () {
              _manualScrollPauseUntil = null;
              widget.onSeekLine!(targetSeconds);
            },
            child: lineChild,
          ),
        );
      }

      lineWidgets.add(lineChild);
    }

    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints constraints) {
        final maxH = constraints.maxHeight.isFinite
            ? constraints.maxHeight
            : 400.0;
        final edgePad = (maxH * 0.28).clamp(28.0, 140.0);
        return ShaderMask(
          key: LyricsPanel.shaderMaskKey,
          blendMode: BlendMode.dstIn,
          shaderCallback: (Rect bounds) {
            return const LinearGradient(
              begin: Alignment.topCenter,
              end: Alignment.bottomCenter,
              colors: <Color>[
                Color(0x00000000),
                Color(0xFF000000),
                Color(0xFF000000),
                Color(0x00000000),
              ],
              stops: LyricsPanel.fadeStops,
            ).createShader(bounds);
          },
          child: NotificationListener<UserScrollNotification>(
            onNotification: _handleUserScroll,
            child: ScrollConfiguration(
              behavior: ScrollConfiguration.of(
                context,
              ).copyWith(scrollbars: false),
              child: SingleChildScrollView(
                key: LyricsPanel.scrollViewKey,
                controller: _effectiveController,
                padding: EdgeInsets.symmetric(
                  horizontal: widget.horizontalPadding,
                  vertical: edgePad,
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: lineWidgets,
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}
