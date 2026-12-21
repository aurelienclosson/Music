import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../state/player_helpers.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_sheet_chrome.dart';

/// Material 3 sleep timer modal sheet offering 15/30/45/60 minute presets,
/// end-of-current-track mode, live countdown display, and timer cancellation.
class MobileSleepTimerSheet extends StatelessWidget {
  const MobileSleepTimerSheet({
    super.key,
    required this.controller,
    required this.onClose,
  });

  static const List<int> _presetMinutes = <int>[15, 30, 45, 60];

  final AppController controller;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final player = controller.player;
    final sleepTimer = player.state.sleepTimer;

    final String? statusText;
    if (!sleepTimer.isActive) {
      statusText = null;
    } else if (sleepTimer.endOfTrack) {
      statusText = strings.sleepTimerStoppingAtEnd;
    } else {
      final rem = sleepTimer.remainingSeconds ?? 0;
      statusText =
          '${strings.sleepTimerStoppingIn} '
          '${formatDurationSeconds(rem.toDouble())}';
    }

    return MobileSheetBackdrop(
      sheetKey: const ValueKey<String>('mobile_sleep_timer_sheet'),
      onClose: onClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          MobileSheetHeader(
            title: strings.sleepTimerTitle,
            closeTooltip: MobileTooltips.close(strings),
            closeButtonKey: const ValueKey<String>('mobile_sleep_close_btn'),
            onClose: onClose,
          ),
          if (statusText != null) ...<Widget>[
            const SizedBox(height: 12.0),
            Container(
              key: const ValueKey<String>('mobile_sleep_timer_status'),
              padding: const EdgeInsets.symmetric(
                horizontal: 14.0,
                vertical: 10.0,
              ),
              decoration: BoxDecoration(
                color: scheme.secondaryContainer,
                borderRadius: SeaowShapes.mdRadius,
              ),
              child: Row(
                children: <Widget>[
                  SeaowIcon(
                    SeaowIcons.sleepTimer,
                    size: 18.0,
                    color: scheme.primary,
                  ),
                  const SizedBox(width: 10.0),
                  Expanded(
                    child: Text(
                      statusText,
                      style: SeaowTypography.trackTitle.copyWith(
                        fontSize: 13.5,
                        color: scheme.onSecondaryContainer,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
          const SizedBox(height: 14.0),
          for (final minutes in _presetMinutes) ...<Widget>[
            _SleepTimerOptionTile(
              key: ValueKey<String>('mobile_sleep_opt_$minutes'),
              label: '$minutes min',
              selected:
                  sleepTimer.isActive &&
                  !sleepTimer.endOfTrack &&
                  sleepTimer.remainingSeconds != null &&
                  (sleepTimer.remainingSeconds! / 60.0).ceil() == minutes,
              onTap: () {
                unawaited(player.setSleepTimerMinutes(minutes));
                onClose();
              },
            ),
            const SizedBox(height: 8.0),
          ],
          _SleepTimerOptionTile(
            key: const ValueKey<String>('mobile_sleep_opt_end_of_track'),
            label: strings.sleepTimerEndOfTrack,
            selected: sleepTimer.isActive && sleepTimer.endOfTrack,
            onTap: () {
              unawaited(player.setSleepTimerEndOfTrack());
              onClose();
            },
          ),
          if (sleepTimer.isActive) ...<Widget>[
            const SizedBox(height: 14.0),
            FilledButton.tonal(
              key: const ValueKey<String>('mobile_sleep_cancel_btn'),
              onPressed: () {
                player.cancelSleepTimer();
                onClose();
              },
              style: FilledButton.styleFrom(
                minimumSize: const Size.fromHeight(48.0),
                backgroundColor: scheme.errorContainer,
                foregroundColor: scheme.onErrorContainer,
                shape: SeaowShapes.pillShape,
              ),
              child: Text(strings.sleepTimerDisable),
            ),
          ],
        ],
      ),
    );
  }
}

class _SleepTimerOptionTile extends StatelessWidget {
  const _SleepTimerOptionTile({
    super.key,
    required this.label,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      color: selected ? scheme.secondaryContainer : scheme.surfaceContainer,
      shape: RoundedRectangleBorder(
        borderRadius: SeaowShapes.lgRadius,
        side: selected
            ? BorderSide(color: scheme.primary.withValues(alpha: 0.55))
            : BorderSide.none,
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 52.0),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 16.0,
              vertical: 12.0,
            ),
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    label,
                    style: SeaowTypography.trackTitle.copyWith(
                      fontSize: 15.0,
                      color: selected
                          ? scheme.onSecondaryContainer
                          : scheme.onSurface,
                    ),
                  ),
                ),
                if (selected)
                  SeaowIcon(SeaowIcons.check, size: 18.0, color: scheme.primary),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
