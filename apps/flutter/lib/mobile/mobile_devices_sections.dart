import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/player_state.dart';
import '../models/social.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_sheet_chrome.dart';

/// Uppercase eyebrow heading used inside [MobileDevicesSheet].
class MobileDevicesEyebrow extends StatelessWidget {
  const MobileDevicesEyebrow({super.key, required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Text(
      text,
      style: SeaowTypography.sectionEyebrow.copyWith(color: scheme.outline),
    );
  }
}

/// Selectable local audio output tile (Bluetooth, wired, or speaker).
/// Strictly omits any software volume slider.
class MobileAudioOutputRow extends StatelessWidget {
  const MobileAudioOutputRow({
    super.key,
    required this.output,
    required this.strings,
    required this.isSelected,
    required this.isRemoteActive,
    required this.onTap,
  });

  final AudioOutputDevice output;
  final SeaowStrings strings;
  final bool isSelected;
  final bool isRemoteActive;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final glyph = switch (output.kind) {
      AudioOutputKind.bluetooth =>
        isSelected ? SeaowIcons.headphones : SeaowIcons.bluetooth,
      AudioOutputKind.wired => SeaowIcons.headphones,
      AudioOutputKind.speaker => SeaowIcons.speaker,
    };
    final kindLabel = switch (output.kind) {
      AudioOutputKind.bluetooth => strings.devicesBluetooth,
      AudioOutputKind.wired => strings.devicesWired,
      AudioOutputKind.speaker => strings.devicesSpeaker,
    };
    final displayName = output.name.trim().isNotEmpty
        ? sanitizeDisplayText(output.name)
        : (output.kind == AudioOutputKind.speaker
              ? strings.devicesThisPhone
              : kindLabel);
    final subtitle = isRemoteActive ? strings.devicesTapToPlayHere : kindLabel;

    return Material(
      color: isSelected ? scheme.secondaryContainer : scheme.surfaceContainer,
      shape: RoundedRectangleBorder(
        borderRadius: SeaowShapes.lgRadius,
        side: isSelected
            ? BorderSide(color: scheme.primary.withValues(alpha: 0.55))
            : BorderSide.none,
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        key: ValueKey<String>('mobile_audio_output_${output.id}'),
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 60.0),
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 14.0,
              vertical: 10.0,
            ),
            child: Row(
              children: <Widget>[
                Container(
                  width: 40.0,
                  height: 40.0,
                  decoration: BoxDecoration(
                    color: isSelected
                        ? scheme.primaryContainer
                        : scheme.surfaceContainerHighest,
                    shape: BoxShape.circle,
                  ),
                  alignment: Alignment.center,
                  child: SeaowIcon(
                    glyph,
                    size: 19.0,
                    color: isSelected
                        ? scheme.onPrimaryContainer
                        : scheme.onSurfaceVariant,
                  ),
                ),
                const SizedBox(width: 12.0),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Text(
                        displayName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackTitle.copyWith(
                          color: isSelected
                              ? scheme.primary
                              : scheme.onSurface,
                        ),
                      ),
                      const SizedBox(height: 2.0),
                      Text(
                        subtitle,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
                if (isSelected)
                  SeaowIcon(SeaowIcons.check, size: 18.0, color: scheme.primary),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Paired remote device row showing online/offline state, transfer action, and
/// discreet unlink button.
class MobileRemoteDeviceRow extends StatelessWidget {
  const MobileRemoteDeviceRow({
    super.key,
    required this.device,
    required this.strings,
    required this.isSelected,
    required this.onTap,
    required this.onUnlink,
  });

  final ConnectDevice device;
  final SeaowStrings strings;
  final bool isSelected;
  final VoidCallback? onTap;
  final VoidCallback onUnlink;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final statusText = isSelected
        ? strings.devicesRemoteListening
        : (device.online
              ? strings.devicesOnlineHint
              : strings.devicesOfflineLabel);

    return Opacity(
      opacity: device.online ? 1.0 : 0.55,
      child: Material(
        color: isSelected ? scheme.secondaryContainer : scheme.surfaceContainer,
        shape: RoundedRectangleBorder(
          borderRadius: SeaowShapes.lgRadius,
          side: isSelected
              ? BorderSide(color: scheme.primary.withValues(alpha: 0.55))
              : BorderSide.none,
        ),
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          key: ValueKey<String>('mobile_remote_device_${device.deviceId}'),
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 60.0),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(14.0, 10.0, 6.0, 10.0),
              child: Row(
                children: <Widget>[
                  Container(
                    width: 40.0,
                    height: 40.0,
                    decoration: BoxDecoration(
                      color: scheme.surfaceContainerHighest,
                      shape: BoxShape.circle,
                    ),
                    alignment: Alignment.center,
                    child: SeaowIcon(
                      SeaowIcons.devices,
                      size: 19.0,
                      color: device.online
                          ? scheme.onSurface
                          : scheme.onSurfaceVariant,
                    ),
                  ),
                  const SizedBox(width: 12.0),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        Text(
                          sanitizeDisplayText(device.deviceName),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.trackTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                        const SizedBox(height: 3.0),
                        Row(
                          children: <Widget>[
                            Container(
                              width: 7.0,
                              height: 7.0,
                              decoration: BoxDecoration(
                                color: device.online
                                    ? ext.success
                                    : scheme.outline,
                                shape: BoxShape.circle,
                              ),
                            ),
                            const SizedBox(width: 6.0),
                            Expanded(
                              child: Text(
                                statusText,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: SeaowTypography.trackSubtitle.copyWith(
                                  color: scheme.onSurfaceVariant,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                  ),
                  if (isSelected)
                    Padding(
                      padding: const EdgeInsets.only(right: 4.0),
                      child: SeaowIcon(
                        SeaowIcons.check,
                        size: 18.0,
                        color: scheme.primary,
                      ),
                    ),
                  IconButton(
                    key: ValueKey<String>(
                      'mobile_unlink_device_${device.deviceId}',
                    ),
                    tooltip: MobileTooltips.remove(strings),
                    onPressed: onUnlink,
                    style: IconButton.styleFrom(
                      minimumSize: const Size.square(
                        SeaowTypography.minTouchTarget,
                      ),
                      tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    ),
                    icon: SeaowIcon(
                      SeaowIcons.close,
                      size: 15.0,
                      color: scheme.onSurfaceVariant,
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
