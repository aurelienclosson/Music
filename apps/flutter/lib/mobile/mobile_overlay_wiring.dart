import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../models/track.dart';
import '../state/app_controller.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_devices_sheet.dart';
import 'mobile_now_playing_screen.dart';
import 'mobile_overflow_sheet.dart';
import 'mobile_settings_sheet.dart';
import 'mobile_sleep_timer_sheet.dart';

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
    if (settingsOpen)
      Positioned.fill(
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
    if (devicesOpen)
      Positioned.fill(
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
    if (overflowTrack != null)
      Positioned.fill(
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
    if (sleepTimerOpen)
      Positioned.fill(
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
  ];
}
