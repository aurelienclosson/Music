import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/social.dart';
import '../state/app_controller.dart';
import '../state/social_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_helpers.dart';
import 'desktop_nav_models.dart';

export 'desktop_dialogs.dart'
    show
        showDesktopDeletePlaylistDialog,
        showDesktopPlaylistFormDialog,
        showDesktopPlaylistPicker,
        showDesktopTrackOverflowMenu;

/// Floating Desktop Listen Together popover (`XXXX-XXXXX` room host/join/leave).
class DesktopTogetherPopover extends StatefulWidget {
  const DesktopTogetherPopover({
    super.key,
    required this.controller,
    required this.onClose,
  });

  final AppController controller;
  final VoidCallback onClose;

  @override
  State<DesktopTogetherPopover> createState() => _DesktopTogetherPopoverState();
}

class _DesktopTogetherPopoverState extends State<DesktopTogetherPopover> {
  final TextEditingController _joinController = TextEditingController();

  @override
  void dispose() {
    _joinController.dispose();
    super.dispose();
  }

  Future<void> _submitJoin() async {
    final raw = _joinController.text.trim();
    if (raw.isEmpty) {
      return;
    }
    final displayName = widget.controller.auth.firstName;
    final room = await widget.controller.social.joinRoom(
      rawCode: raw,
      displayName: displayName.isEmpty ? null : displayName,
    );
    if (room != null && mounted) {
      _joinController.clear();
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        widget.controller.social,
        widget.controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = widget.controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final social = widget.controller.social;
        final session = social.togetherSession;

        return _PopoverCardShell(
          key: const ValueKey<String>('desktop_together_popover'),
          width: 340.0,
          title: strings.listenTogether,
          onClose: widget.onClose,
          child: session != null
              ? Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Row(
                      children: <Widget>[
                        Container(
                          width: 8.0,
                          height: 8.0,
                          decoration: BoxDecoration(
                            color: session.connected
                                ? ext.success
                                : scheme.primary,
                            shape: BoxShape.circle,
                          ),
                        ),
                        const SizedBox(width: 8.0),
                        Text(
                          session.connected
                              ? strings.ltRelayConnected
                              : strings.ltRelayConnecting,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: session.connected
                                ? ext.success
                                : scheme.onSurfaceVariant,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 12.0),
                    Container(
                      padding: const EdgeInsets.all(12.0),
                      decoration: BoxDecoration(
                        color: scheme.surfaceContainerHigh,
                        borderRadius: SeaowShapes.mdRadius,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          SelectableText(
                            '${strings.ltCodePrefix} ${session.canonicalCode}',
                            style: SeaowTypography.trackTitle.copyWith(
                              color: scheme.primary,
                              letterSpacing: 0.8,
                            ),
                          ),
                          const SizedBox(height: 4.0),
                          Text(
                            '${session.participantCount} ${strings.ltParticipantsSuffix}',
                            style: SeaowTypography.trackSubtitle.copyWith(
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(height: 14.0),
                    OutlinedButton(
                      onPressed: () {
                        unawaited(social.leaveRoom());
                      },
                      style: OutlinedButton.styleFrom(
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Text(
                        strings.ltLeaveSession,
                        style: TextStyle(color: scheme.error),
                      ),
                    ),
                  ],
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  mainAxisSize: MainAxisSize.min,
                  children: <Widget>[
                    Text(
                      strings.ltDesc,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                    const SizedBox(height: 14.0),
                    FilledButton(
                      onPressed: social.togetherBusy
                          ? null
                          : () {
                              final name = widget.controller.auth.firstName;
                              unawaited(
                                social.hostRoom(
                                  displayName: name.isEmpty ? null : name,
                                ),
                              );
                            },
                      style: FilledButton.styleFrom(
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Text(strings.ltStartSession),
                    ),
                    const SizedBox(height: 12.0),
                    Row(
                      children: <Widget>[
                        Expanded(
                          child: TextField(
                            controller: _joinController,
                            maxLength: 24,
                            decoration: InputDecoration(
                              counterText: '',
                              isDense: true,
                              hintText: strings.ltJoinPlaceholder,
                            ),
                            onSubmitted: (_) {
                              unawaited(_submitJoin());
                            },
                          ),
                        ),
                        const SizedBox(width: 8.0),
                        FilledButton.tonal(
                          onPressed: social.togetherBusy
                              ? null
                              : () {
                                  unawaited(_submitJoin());
                                },
                          style: FilledButton.styleFrom(
                            shape: SeaowShapes.pillShape,
                          ),
                          child: Text(strings.ltJoinBtn),
                        ),
                      ],
                    ),
                    if (social.togetherError != null &&
                        social.togetherError!.isNotEmpty) ...<Widget>[
                      const SizedBox(height: 8.0),
                      Text(
                        social.togetherError!,
                        style: SeaowTypography.trackSubtitle.copyWith(
                          color: scheme.error,
                        ),
                      ),
                    ],
                  ],
                ),
        );
      },
    );
  }
}

/// Floating Desktop Devices popover displaying paired remote devices only
/// plus a shortcut to Settings -> Account device pairing.
class DesktopDevicesPopover extends StatelessWidget {
  const DesktopDevicesPopover({
    super.key,
    required this.controller,
    required this.onOpenAccountSettings,
    required this.onClose,
  });

  final AppController controller;
  final VoidCallback onOpenAccountSettings;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.social,
        controller.player,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final remotes = desktopRemoteDevices(controller.social);

        return _PopoverCardShell(
          key: const ValueKey<String>('desktop_devices_popover'),
          width: 320.0,
          title: strings.navDevices,
          onClose: onClose,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              if (remotes.isEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: 12.0),
                  child: Text(
                    strings.devicesPairEmptyHint,
                    style: SeaowTypography.trackSubtitle.copyWith(
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                )
              else
                for (final ConnectDevice device in remotes) ...<Widget>[
                  DesktopRemoteDeviceTile(
                    device: device,
                    isActive:
                        controller.social.activeConnectDeviceId ==
                        device.deviceId,
                    strings: strings,
                    showStatusSubtitle: false,
                    onTransfer: () {
                      final st = controller.player.state;
                      unawaited(
                        controller.social.transferToRemoteDevice(
                          device.deviceId,
                          tracks: st.queue,
                          index: st.currentIndex.clamp(
                            0,
                            st.queue.isEmpty ? 0 : st.queue.length - 1,
                          ),
                          positionSeconds: st.positionSeconds,
                          playing: st.playing,
                          repeat: st.repeatMode,
                        ),
                      );
                      onClose();
                    },
                    onUnlink: () {
                      unawaited(
                        controller.social.unlinkDevice(device.deviceId),
                      );
                    },
                  ),
                  const SizedBox(height: 8.0),
                ],
              OutlinedButton.icon(
                onPressed: () {
                  onClose();
                  onOpenAccountSettings();
                },
                style: OutlinedButton.styleFrom(shape: SeaowShapes.pillShape),
                icon: SeaowIcon(
                  SeaowIcons.plus,
                  size: 15.0,
                  color: scheme.primary,
                ),
                label: Text(strings.devicesAddDevice),
              ),
            ],
          ),
        );
      },
    );
  }
}

/// Shared remote peer tile reused across [DesktopDevicesPopover] and
/// [DesktopAccountSettingsPane] with calibrated active container contrast.
class DesktopRemoteDeviceTile extends StatelessWidget {
  const DesktopRemoteDeviceTile({
    super.key,
    required this.device,
    required this.isActive,
    required this.strings,
    required this.onTransfer,
    required this.onUnlink,
    this.showStatusSubtitle = true,
  });

  final ConnectDevice device;
  final bool isActive;
  final SeaowStrings strings;
  final VoidCallback onTransfer;
  final VoidCallback onUnlink;
  final bool showStatusSubtitle;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final fgColor = isActive ? scheme.onSecondaryContainer : scheme.onSurface;
    final subColor = isActive
        ? scheme.onSecondaryContainer.withValues(alpha: 0.80)
        : scheme.onSurfaceVariant;

    return Opacity(
      opacity: device.online ? 1.0 : 0.56,
      child: Material(
        color: isActive
            ? scheme.secondaryContainer
            : scheme.surfaceContainerHigh,
        borderRadius: SeaowShapes.mdRadius,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: device.online ? onTransfer : null,
          borderRadius: SeaowShapes.mdRadius,
          child: Padding(
            padding: const EdgeInsets.symmetric(
              horizontal: 12.0,
              vertical: 10.0,
            ),
            child: Row(
              children: <Widget>[
                Container(
                  width: 8.0,
                  height: 8.0,
                  decoration: BoxDecoration(
                    color: device.online
                        ? ext.success
                        : scheme.onSurfaceVariant,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: 10.0),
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
                          fontSize: 13.5,
                          color: fgColor,
                        ),
                      ),
                      if (showStatusSubtitle)
                        Text(
                          device.online
                              ? strings.devicesOnlineHint
                              : strings.devicesOfflineLabel,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.timestamp.copyWith(
                            color: subColor,
                          ),
                        ),
                    ],
                  ),
                ),
                IconButton(
                  tooltip: DesktopTooltips.remove(strings),
                  visualDensity: VisualDensity.compact,
                  onPressed: onUnlink,
                  icon: SeaowIcon(SeaowIcons.close, size: 14.0, color: subColor),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _PopoverCardShell extends StatelessWidget {
  const _PopoverCardShell({
    super.key,
    required this.width,
    required this.title,
    required this.onClose,
    required this.child,
  });

  final double width;
  final String title;
  final VoidCallback onClose;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    return Material(
      color: Colors.transparent,
      child: Container(
        width: width,
        padding: const EdgeInsets.all(18.0),
        decoration: BoxDecoration(
          color: scheme.surfaceContainer,
          borderRadius: SeaowShapes.xlRadius,
          border: Border.all(color: ext.borderHairline),
          boxShadow: <BoxShadow>[
            BoxShadow(
              color: isDark ? const Color(0x55000000) : const Color(0x1E211A16),
              blurRadius: 24.0,
              offset: const Offset(0.0, 8.0),
            ),
          ],
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                Expanded(
                  child: Text(
                    title,
                    style: SeaowTypography.sectionTitle.copyWith(
                      fontSize: 16.0,
                      color: scheme.onSurface,
                    ),
                  ),
                ),
                IconButton(
                  visualDensity: VisualDensity.compact,
                  onPressed: onClose,
                  icon: SeaowIcon(
                    SeaowIcons.close,
                    size: 15.0,
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10.0),
            child,
          ],
        ),
      ),
    );
  }
}
