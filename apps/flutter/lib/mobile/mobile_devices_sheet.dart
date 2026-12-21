import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/protocol_constants.dart';
import '../core/text_sanitizer.dart';
import '../models/player_state.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../state/social_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/qr_code_widget.dart';
import 'mobile_devices_sections.dart';
import 'mobile_sheet_chrome.dart';

/// Material 3 Devices sheet covering local audio outputs (`SORTIE AUDIO` —
/// strictly zero software volume slider), paired remote devices + QR/6-char
/// Connect pairing (`AUTRES APPAREILS`), and Listen Together (`ÉCOUTE PARTAGÉE`).
class MobileDevicesSheet extends StatefulWidget {
  const MobileDevicesSheet({
    super.key,
    required this.controller,
    required this.onClose,
  });

  final AppController controller;
  final VoidCallback onClose;

  @override
  State<MobileDevicesSheet> createState() => _MobileDevicesSheetState();
}

class _MobileDevicesSheetState extends State<MobileDevicesSheet> {
  final TextEditingController _pairCodeController = TextEditingController();
  final TextEditingController _togetherCodeController = TextEditingController();

  @override
  void initState() {
    super.initState();
    unawaited(widget.controller.player.refreshAudioOutputs());
    unawaited(widget.controller.social.refreshDevices());
    _togetherCodeController.addListener(_onInputChanged);
  }

  @override
  void dispose() {
    _togetherCodeController.removeListener(_onInputChanged);
    _pairCodeController.dispose();
    _togetherCodeController.dispose();
    super.dispose();
  }

  void _onInputChanged() {
    if (mounted) {
      setState(() {});
    }
  }

  Future<void> _claimPairingCode() async {
    final raw = _pairCodeController.text.trim();
    if (raw.isEmpty) {
      return;
    }
    final ok = await widget.controller.social.claimPairingCode(raw);
    if (ok && mounted) {
      _pairCodeController.clear();
    }
  }

  Future<void> _hostTogetherRoom() async {
    final custom = _togetherCodeController.text.trim();
    final name = widget.controller.auth.firstName.trim();
    final session = await widget.controller.social.hostRoom(
      customCode: custom.isEmpty ? null : custom,
      displayName: name.isEmpty ? null : name,
    );
    if (session != null && mounted) {
      _togetherCodeController.clear();
    }
  }

  Future<void> _joinTogetherRoom() async {
    final code = _togetherCodeController.text.trim();
    if (code.isEmpty) {
      return;
    }
    final name = widget.controller.auth.firstName.trim();
    final session = await widget.controller.social.joinRoom(
      rawCode: code,
      displayName: name.isEmpty ? null : name,
    );
    if (session != null && mounted) {
      _togetherCodeController.clear();
    }
  }

  String _formatSixCharCode(String raw) {
    final clean = raw.replaceAll(RegExp(r'\s+'), '').toUpperCase();
    if (clean.length == 6) {
      return '${clean.substring(0, 3)} ${clean.substring(3)}';
    }
    return clean;
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final playerState = controller.player.state;
    final social = controller.social;

    final outputs = playerState.localOutputs.isNotEmpty
        ? playerState.localOutputs
        : <AudioOutputDevice>[
            AudioOutputDevice(
              id: 'speaker',
              name: strings.devicesThisPhone,
              kind: AudioOutputKind.speaker,
              active: true,
            ),
          ];
    final activeRemoteId =
        social.activeConnectDeviceId ?? playerState.activeRemoteDeviceId;
    final isRemoteActive =
        activeRemoteId != null &&
        activeRemoteId.isNotEmpty &&
        activeRemoteId != social.localDeviceId;
    final errorBanner = social.connectError ?? social.togetherError;

    return MobileSheetBackdrop(
      sheetKey: const ValueKey<String>('mobile_devices_sheet'),
      onClose: widget.onClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          MobileSheetHeader(
            title: strings.navDevices,
            closeTooltip: MobileTooltips.close(strings),
            closeButtonKey: const ValueKey<String>('mobile_devices_close_btn'),
            onClose: widget.onClose,
          ),
          const SizedBox(height: 18.0),
          Row(
            children: <Widget>[
              Expanded(
                child: MobileDevicesEyebrow(
                  text: strings.devicesAudioOutputUpper,
                ),
              ),
              TextButton(
                key: const ValueKey<String>(
                  'mobile_audio_system_switcher_btn',
                ),
                onPressed: () {
                  unawaited(controller.player.showSystemOutputSwitcher());
                },
                style: TextButton.styleFrom(
                  minimumSize: const Size(40.0, 40.0),
                  padding: const EdgeInsets.symmetric(horizontal: 10.0),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
                child: Text(
                  MobileTooltips.systemOutputSwitcher(strings),
                  style: SeaowTypography.timestamp.copyWith(
                    color: scheme.primary,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8.0),
          for (var i = 0; i < outputs.length; i++) ...<Widget>[
            MobileAudioOutputRow(
              output: outputs[i],
              strings: strings,
              isSelected: !isRemoteActive && outputs[i].active,
              isRemoteActive: isRemoteActive,
              onTap: () {
                unawaited(controller.player.selectAudioOutput(outputs[i].id));
              },
            ),
            if (i < outputs.length - 1) const SizedBox(height: 8.0),
          ],
          Divider(height: 32.0, thickness: 1.0, color: scheme.outlineVariant),
          MobileDevicesEyebrow(text: strings.devicesOtherDevicesUpper),
          const SizedBox(height: 10.0),
          if (social.remoteDevices.isEmpty)
            Container(
              padding: const EdgeInsets.all(14.0),
              decoration: BoxDecoration(
                color: scheme.surfaceContainer,
                borderRadius: SeaowShapes.lgRadius,
              ),
              child: Text(
                social.connectCreds != null
                    ? strings.devicesNoneOnline
                    : strings.devicesPairEmptyHint,
                style: SeaowTypography.trackSubtitle.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            )
          else
            for (var i = 0; i < social.remoteDevices.length; i++) ...<Widget>[
              MobileRemoteDeviceRow(
                device: social.remoteDevices[i],
                strings: strings,
                isSelected:
                    isRemoteActive &&
                    activeRemoteId == social.remoteDevices[i].deviceId,
                onTap: social.remoteDevices[i].online
                    ? () {
                        unawaited(
                          social.transferToRemoteDevice(
                            social.remoteDevices[i].deviceId,
                            tracks: playerState.queue,
                            index: playerState.currentIndex < 0
                                ? 0
                                : playerState.currentIndex,
                            positionSeconds: playerState.positionSeconds,
                            playing: playerState.playing,
                            repeat: playerState.repeatMode,
                          ),
                        );
                      }
                    : null,
                onUnlink: () {
                  unawaited(
                    social.unlinkDevice(social.remoteDevices[i].deviceId),
                  );
                },
              ),
              if (i < social.remoteDevices.length - 1)
                const SizedBox(height: 8.0),
            ],
          const SizedBox(height: 12.0),
          _buildPairingCard(context),
          Divider(height: 32.0, thickness: 1.0, color: scheme.outlineVariant),
          MobileDevicesEyebrow(text: strings.ltSectionUpper),
          const SizedBox(height: 10.0),
          _buildListenTogetherCard(context),
          if (errorBanner != null && errorBanner.trim().isNotEmpty) ...<Widget>[
            const SizedBox(height: 12.0),
            Text(
              sanitizeDisplayText(errorBanner),
              style: SeaowTypography.trackSubtitle.copyWith(
                color: scheme.error,
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildPairingCard(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = widget.controller.strings;
    final social = widget.controller.social;
    final pair = social.activePairCode;

    return Container(
      key: const ValueKey<String>('mobile_pair_device_card'),
      padding: const EdgeInsets.all(14.0),
      decoration: BoxDecoration(
        color: scheme.surfaceContainer,
        borderRadius: SeaowShapes.lgRadius,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Wrap(
            spacing: 8.0,
            runSpacing: 8.0,
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: <Widget>[
              Text(
                strings.pairHeading,
                style: SeaowTypography.trackTitle.copyWith(
                  color: scheme.onSurface,
                ),
              ),
              FilledButton.tonal(
                key: const ValueKey<String>('mobile_pair_generate_btn'),
                onPressed: social.connectBusy
                    ? null
                    : () => unawaited(social.createPairingCode()),
                style: FilledButton.styleFrom(
                  minimumSize: const Size(40.0, 40.0),
                  padding: const EdgeInsets.symmetric(horizontal: 14.0),
                  backgroundColor: scheme.primaryContainer,
                  foregroundColor: scheme.onPrimaryContainer,
                  shape: SeaowShapes.pillShape,
                ),
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: Text(
                    social.connectBusy
                        ? strings.pairGenerating
                        : strings.pairGenerateBtn,
                    maxLines: 1,
                  ),
                ),
              ),
            ],
          ),
          if (pair != null) ...<Widget>[
            const SizedBox(height: 14.0),
            Center(
              child: QrCodeWidget(
                key: const ValueKey<String>('mobile_pair_qr_code'),
                data: pair.qrUri.trim().isNotEmpty
                    ? pair.qrUri.trim()
                    : '${ProtocolConstants.connectDeeplinkPrefix}'
                          '?code=${pair.code}',
                size: 148.0,
              ),
            ),
            const SizedBox(height: 10.0),
            Text(
              '${strings.pairActiveCodePrefix} ${_formatSixCharCode(pair.code)}',
              key: const ValueKey<String>('mobile_pair_active_code'),
              textAlign: TextAlign.center,
              style: SeaowTypography.sectionTitle.copyWith(
                fontSize: 16.0,
                color: scheme.primary,
              ),
            ),
            const SizedBox(height: 4.0),
            Text(
              '${strings.pairScanHint} \u00B7 ${strings.pairExpires}',
              textAlign: TextAlign.center,
              style: SeaowTypography.timestamp.copyWith(
                color: scheme.onSurfaceVariant,
              ),
            ),
          ],
          const SizedBox(height: 12.0),
          Row(
            children: <Widget>[
              Expanded(
                child: TextField(
                  key: const ValueKey<String>('mobile_pair_code_input'),
                  controller: _pairCodeController,
                  textCapitalization: TextCapitalization.characters,
                  decoration: InputDecoration(
                    hintText: strings.pairInputPlaceholder,
                    isDense: true,
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: 14.0,
                      vertical: 12.0,
                    ),
                    border: const OutlineInputBorder(
                      borderRadius: SeaowShapes.mdRadius,
                    ),
                  ),
                  onSubmitted: (_) => unawaited(_claimPairingCode()),
                ),
              ),
              const SizedBox(width: 8.0),
              FilledButton(
                key: const ValueKey<String>('mobile_pair_claim_btn'),
                onPressed: social.connectBusy
                    ? null
                    : () => unawaited(_claimPairingCode()),
                style: FilledButton.styleFrom(
                  minimumSize: const Size(48.0, 44.0),
                  padding: const EdgeInsets.symmetric(horizontal: 14.0),
                  shape: SeaowShapes.pillShape,
                ),
                child: FittedBox(
                  fit: BoxFit.scaleDown,
                  child: Text(strings.pairSubmit, maxLines: 1),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildListenTogetherCard(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final strings = widget.controller.strings;
    final social = widget.controller.social;
    final session = social.togetherSession;

    return Container(
      key: const ValueKey<String>('mobile_together_card'),
      padding: const EdgeInsets.all(14.0),
      decoration: BoxDecoration(
        color: scheme.surfaceContainer,
        borderRadius: SeaowShapes.lgRadius,
      ),
      child: session != null
          ? Row(
              children: <Widget>[
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: <Widget>[
                      Text(
                        '${strings.ltRoomPrefix} ${session.canonicalCode}',
                        key: const ValueKey<String>(
                          'mobile_together_active_code',
                        ),
                        style: SeaowTypography.trackTitle.copyWith(
                          fontWeight: FontWeight.w700,
                          color: ext.success,
                        ),
                      ),
                      const SizedBox(height: 3.0),
                      Text(
                        '${session.participantCount} '
                        '${strings.ltParticipantsSuffix} \u00B7 '
                        '${session.connected ? strings.ltRelayConnected : strings.ltRelayConnecting}',
                        style: SeaowTypography.timestamp.copyWith(
                          color: scheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 10.0),
                FilledButton.tonal(
                  key: const ValueKey<String>('mobile_together_leave_btn'),
                  onPressed: () => unawaited(social.leaveRoom()),
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(44.0, 42.0),
                    padding: const EdgeInsets.symmetric(horizontal: 14.0),
                    backgroundColor: scheme.errorContainer,
                    foregroundColor: scheme.onErrorContainer,
                    shape: SeaowShapes.pillShape,
                  ),
                  child: FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(strings.ltLeaveShort, maxLines: 1),
                  ),
                ),
              ],
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                TextField(
                  key: const ValueKey<String>('mobile_together_code_input'),
                  controller: _togetherCodeController,
                  textCapitalization: TextCapitalization.characters,
                  decoration: InputDecoration(
                    hintText: strings.ltRoomCodePlaceholder,
                    isDense: true,
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: 14.0,
                      vertical: 12.0,
                    ),
                    border: const OutlineInputBorder(
                      borderRadius: SeaowShapes.mdRadius,
                    ),
                  ),
                  onSubmitted: (_) => unawaited(_joinTogetherRoom()),
                ),
                const SizedBox(height: 10.0),
                Row(
                  children: <Widget>[
                    Expanded(
                      child: FilledButton(
                        key: const ValueKey<String>('mobile_together_host_btn'),
                        onPressed: social.togetherBusy
                            ? null
                            : () => unawaited(_hostTogetherRoom()),
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(44.0, 44.0),
                          padding: const EdgeInsets.symmetric(horizontal: 10.0),
                          shape: SeaowShapes.pillShape,
                        ),
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          child: Text(strings.ltHostBtn, maxLines: 1),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8.0),
                    Expanded(
                      child: FilledButton.tonal(
                        key: const ValueKey<String>('mobile_together_join_btn'),
                        onPressed:
                            social.togetherBusy ||
                                _togetherCodeController.text.trim().isEmpty
                            ? null
                            : () => unawaited(_joinTogetherRoom()),
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(44.0, 44.0),
                          padding: const EdgeInsets.symmetric(horizontal: 10.0),
                          backgroundColor: scheme.secondaryContainer,
                          foregroundColor: scheme.onSecondaryContainer,
                          shape: SeaowShapes.pillShape,
                        ),
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          child: Text(strings.ltJoinBtn, maxLines: 1),
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
    );
  }
}
