import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../models/track.dart';
import '../state/app_controller.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_devices_sheet.dart';
import 'mobile_now_playing_screen.dart';
import 'mobile_overflow_sheet.dart';
import 'mobile_settings_sheet.dart';
import 'mobile_sleep_timer_sheet.dart';

/// Directional Material 3 route transition (fade-through for tabs, shared-axis
/// horizontal slide for detail push/pop) without leaving dismissed routes mounted.
class MobileRouteTransition extends StatelessWidget {
  const MobileRouteTransition({
    super.key,
    required this.direction,
    required this.child,
  });

  /// `0` = tab fade-through, `1` = forward detail push, `-1` = back detail pop.
  final int direction;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final Offset beginOffset = switch (direction) {
      1 => const Offset(0.07, 0.0),
      -1 => const Offset(-0.05, 0.0),
      _ => const Offset(0.0, 0.018),
    };
    final Duration duration = direction == 1
        ? const Duration(milliseconds: 260)
        : const Duration(milliseconds: 220);
    return TweenAnimationBuilder<double>(
      tween: Tween<double>(begin: 0.0, end: 1.0),
      duration: duration,
      curve: Curves.easeOutCubic,
      builder: (BuildContext ctx, double t, Widget? built) {
        return Opacity(
          opacity: t.clamp(0.0, 1.0),
          child: FractionalTranslation(
            translation: Offset(
              beginOffset.dx * (1.0 - t),
              beginOffset.dy * (1.0 - t),
            ),
            child: built,
          ),
        );
      },
      child: child,
    );
  }
}

/// Animated slide-up + fade entrance wrapper for full-screen mobile overlays
/// and modal sheets without keeping dismissed widgets alive in widget tests.
class _MobileOverlayMotion extends StatelessWidget {
  const _MobileOverlayMotion({
    required this.child,
    this.beginY = 0.08,
    this.duration = const Duration(milliseconds: 260),
  });

  final Widget child;
  final double beginY;
  final Duration duration;

  @override
  Widget build(BuildContext context) {
    return TweenAnimationBuilder<double>(
      tween: Tween<double>(begin: 0.0, end: 1.0),
      duration: duration,
      curve: Curves.easeOutCubic,
      builder: (BuildContext context, double t, Widget? built) {
        return Opacity(
          opacity: t.clamp(0.0, 1.0),
          child: FractionalTranslation(
            translation: Offset(0.0, beginY * (1.0 - t)),
            child: built,
          ),
        );
      },
      child: child,
    );
  }
}

/// Builds active overlay seams for [MobileShell], seamlessly falling back to
/// the real M3A-2 screens & sheets whenever a custom test builder is omitted.
List<Widget> buildMobileOverlaySeamsWithDefaults({
  required BuildContext context,
  required AppController controller,
  required bool nowPlayingOpen,
  required bool settingsOpen,
  required bool devicesOpen,
  required bool sleepTimerOpen,
  required TrackItem? overflowTrack,
  required Set<String> knownInPlaylistIds,
  required MobileNowPlayingBuilder? nowPlayingBuilder,
  required MobileOverlaySheetBuilder? settingsSheetBuilder,
  required MobileOverlaySheetBuilder? devicesSheetBuilder,
  required MobileTrackOverflowBuilder? overflowSheetBuilder,
  required MobileOverlaySheetBuilder? sleepTimerSheetBuilder,
  required VoidCallback onCollapseNowPlaying,
  required VoidCallback onCloseSettings,
  required VoidCallback onCloseDevices,
  required VoidCallback onCloseOverflow,
  required VoidCallback onCloseSleepTimer,
  required VoidCallback onOpenDevices,
  required ValueChanged<TrackItem> onOpenOverflow,
  required VoidCallback onOpenSleepTimer,
  required ValueChanged<TrackItem> onOpenPlaylistPicker,
  required void Function(
    String kind,
    String id,
    String title,
    String subtitle,
    String? cover,
  )
  onOpenCollection,
  required void Function(String id, String name, String? cover) onOpenArtist,
}) {
  return <Widget>[
    if (nowPlayingOpen)
      Positioned.fill(
        child: _MobileOverlayMotion(
          beginY: 0.14,
          duration: const Duration(milliseconds: 300),
          child: nowPlayingBuilder != null
              ? nowPlayingBuilder(
                  context,
                  controller,
                  onCollapse: onCollapseNowPlaying,
                  onOpenDevices: onOpenDevices,
                  onOpenOverflow: onOpenOverflow,
                  onOpenPlaylistPicker: onOpenPlaylistPicker,
                  onOpenArtist: onOpenArtist,
                )
              : MobileNowPlayingScreen(
                  controller: controller,
                  knownInPlaylistIds: knownInPlaylistIds,
                  onCollapse: onCollapseNowPlaying,
                  onOpenDevices: onOpenDevices,
                  onOpenOverflow: onOpenOverflow,
                  onOpenPlaylistPicker: onOpenPlaylistPicker,
                  onOpenArtist: onOpenArtist,
                ),
        ),
      ),
    if (settingsOpen)
      Positioned.fill(
        child: _MobileOverlayMotion(
          beginY: 0.06,
          duration: const Duration(milliseconds: 240),
          child: settingsSheetBuilder != null
              ? settingsSheetBuilder(
                  context,
                  controller,
                  onClose: onCloseSettings,
                )
              : MobileSettingsSheet(
                  controller: controller,
                  onClose: onCloseSettings,
                  onOpenDevices: () {
                    onCloseSettings();
                    onOpenDevices();
                  },
                ),
        ),
      ),
    if (devicesOpen)
      Positioned.fill(
        child: _MobileOverlayMotion(
          beginY: 0.08,
          duration: const Duration(milliseconds: 240),
          child: devicesSheetBuilder != null
              ? devicesSheetBuilder(
                  context,
                  controller,
                  onClose: onCloseDevices,
                )
              : MobileDevicesSheet(
                  controller: controller,
                  onClose: onCloseDevices,
                ),
        ),
      ),
    if (overflowTrack != null)
      Positioned.fill(
        child: _MobileOverlayMotion(
          beginY: 0.08,
          duration: const Duration(milliseconds: 220),
          child: overflowSheetBuilder != null
              ? overflowSheetBuilder(
                  context,
                  controller,
                  overflowTrack,
                  onClose: onCloseOverflow,
                  onOpenSleepTimer: onOpenSleepTimer,
                  onOpenPlaylistPicker: onOpenPlaylistPicker,
                  onOpenCollection: onOpenCollection,
                  onOpenArtist: onOpenArtist,
                )
              : MobileOverflowSheet(
                  controller: controller,
                  track: overflowTrack,
                  knownInPlaylistIds: knownInPlaylistIds,
                  onClose: onCloseOverflow,
                  onOpenSleepTimer: onOpenSleepTimer,
                  onOpenPlaylistPicker: onOpenPlaylistPicker,
                  onOpenCollection: onOpenCollection,
                  onOpenArtist: onOpenArtist,
                ),
        ),
      ),
    if (sleepTimerOpen)
      Positioned.fill(
        child: _MobileOverlayMotion(
          beginY: 0.08,
          duration: const Duration(milliseconds: 220),
          child: sleepTimerSheetBuilder != null
              ? sleepTimerSheetBuilder(
                  context,
                  controller,
                  onClose: onCloseSleepTimer,
                )
              : MobileSleepTimerSheet(
                  controller: controller,
                  onClose: onCloseSleepTimer,
                ),
        ),
      ),
  ];
}
