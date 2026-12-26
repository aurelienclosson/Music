import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../models/update_state.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../state/social_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/eq_controls.dart';
import '../widgets/seaow_icons.dart';

/// Rounded tonal card with uppercase eyebrow label used across Mobile Settings.
class MobileSettingsCardSection extends StatelessWidget {
  const MobileSettingsCardSection({
    super.key,
    required this.eyebrow,
    required this.child,
    this.sectionKey,
    this.padding = const EdgeInsets.all(14.0),
  });

  final String eyebrow;
  final Widget child;
  final Key? sectionKey;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      key: sectionKey,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Padding(
          padding: const EdgeInsets.only(left: 4.0, bottom: 8.0),
          child: Text(
            eyebrow,
            style: SeaowTypography.sectionEyebrow.copyWith(
              color: scheme.outline,
            ),
          ),
        ),
        Container(
          padding: padding,
          decoration: BoxDecoration(
            color: scheme.surfaceContainer,
            borderRadius: SeaowShapes.lgRadius,
          ),
          child: child,
        ),
      ],
    );
  }
}

/// Embedded Last.fm sign-in / connected status block inside Account settings.
class MobileSettingsLastFmBlock extends StatefulWidget {
  const MobileSettingsLastFmBlock({super.key, required this.controller});

  final AppController controller;

  @override
  State<MobileSettingsLastFmBlock> createState() =>
      _MobileSettingsLastFmBlockState();
}

class _MobileSettingsLastFmBlockState extends State<MobileSettingsLastFmBlock> {
  final TextEditingController _userController = TextEditingController();
  final TextEditingController _passController = TextEditingController();

  @override
  void dispose() {
    _userController.dispose();
    _passController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final user = _userController.text.trim();
    final pass = _passController.text;
    if (user.isEmpty || pass.isEmpty) {
      return;
    }
    var ok = false;
    try {
      ok = await widget.controller.social.signInLastFm(
        username: user,
        password: pass,
      );
    } finally {
      if (mounted) {
        _passController.clear();
        if (ok) {
          _userController.clear();
        }
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final strings = controller.strings;
    final social = controller.social;
    final status = social.lastFmStatus;
    if (!status.configured) {
      return const SizedBox.shrink();
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Divider(height: 24.0, thickness: 1.0, color: scheme.outlineVariant),
        Text(
          strings.lastFmTitle,
          style: SeaowTypography.trackTitle.copyWith(color: scheme.onSurface),
        ),
        const SizedBox(height: 8.0),
        if (status.connected) ...<Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  '${strings.lastFmConnectedAs} '
                  '${sanitizeDisplayText(status.username ?? '')}',
                  key: const ValueKey<String>('mobile_settings_lastfm_connected'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: ext.success,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              TextButton(
                key: const ValueKey<String>('mobile_settings_lastfm_signout_btn'),
                onPressed: social.lastFmBusy
                    ? null
                    : () => unawaited(social.signOutLastFm()),
                style: TextButton.styleFrom(
                  minimumSize: const Size(40.0, 40.0),
                  foregroundColor: scheme.error,
                ),
                child: Text(strings.lastFmSignOut),
              ),
            ],
          ),
        ] else ...<Widget>[
          TextField(
            key: const ValueKey<String>('mobile_settings_lastfm_user'),
            controller: _userController,
            decoration: InputDecoration(
              hintText: strings.lastFmUsername,
              isDense: true,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 12.0,
                vertical: 11.0,
              ),
              border: const OutlineInputBorder(
                borderRadius: SeaowShapes.mdRadius,
              ),
            ),
          ),
          const SizedBox(height: 8.0),
          TextField(
            key: const ValueKey<String>('mobile_settings_lastfm_pass'),
            controller: _passController,
            obscureText: true,
            decoration: InputDecoration(
              hintText: strings.lastFmPassword,
              isDense: true,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 12.0,
                vertical: 11.0,
              ),
              border: const OutlineInputBorder(
                borderRadius: SeaowShapes.mdRadius,
              ),
            ),
            onSubmitted: (_) => unawaited(_submit()),
          ),
          if (social.lastFmError != null &&
              social.lastFmError!.trim().isNotEmpty) ...<Widget>[
            const SizedBox(height: 6.0),
            Text(
              sanitizeDisplayText(social.lastFmError!),
              style: SeaowTypography.timestamp.copyWith(color: scheme.error),
            ),
          ],
          const SizedBox(height: 8.0),
          Align(
            alignment: Alignment.centerLeft,
            child: FilledButton.tonal(
              key: const ValueKey<String>('mobile_settings_lastfm_signin_btn'),
              onPressed: social.lastFmBusy ? null : () => unawaited(_submit()),
              style: FilledButton.styleFrom(
                minimumSize: const Size(44.0, 42.0),
                shape: SeaowShapes.pillShape,
              ),
              child: Text(
                social.lastFmBusy
                    ? strings.lastFmSigningIn
                    : strings.lastFmSignIn,
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// Section 3: Sound quality, volume balance, crossfade, and 10-band EQ.
class MobileSettingsSoundSection extends StatelessWidget {
  const MobileSettingsSoundSection({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final settings = controller.settings;
    final strings = controller.strings;
    return MobileSettingsCardSection(
      sectionKey: const ValueKey<String>('mobile_settings_sec_sound'),
      eyebrow: strings.secSoundUpper,
      child: LayoutBuilder(
        builder: (BuildContext context, BoxConstraints constraints) {
          final baseTheme = Theme.of(context);
          final scaledSize = MediaQuery.textScalerOf(context).scale(14.0);
          final compactSeg = constraints.maxWidth < 340.0 || scaledSize > 15.5;
          final segFontSize = constraints.maxWidth < 290.0
              ? 9.5
              : (compactSeg ? 11.0 : 13.0);

          return Theme(
            data: baseTheme.copyWith(
              segmentedButtonTheme: SegmentedButtonThemeData(
                style: ButtonStyle(
                  padding: const WidgetStatePropertyAll<EdgeInsetsGeometry>(
                    EdgeInsets.symmetric(horizontal: 4.0),
                  ),
                  minimumSize: const WidgetStatePropertyAll<Size>(
                    Size(0.0, 40.0),
                  ),
                  textStyle: WidgetStatePropertyAll<TextStyle>(
                    SeaowTypography.trackTitle.copyWith(
                      fontSize: segFontSize,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                ),
              ),
            ),
            child: EqControls(
              strings: strings,
              audio: settings.settings.audio,
              activePreset: settings.activeEqPreset,
              collapsible: true,
              initiallyExpanded: false,
              preferVerticalSliders: false,
              onQualityChanged: (StreamQuality quality) {
                unawaited(settings.setStreamQuality(quality));
              },
              onNormalizeChanged: (bool enabled) {
                unawaited(settings.setNormalize(enabled));
              },
              onCrossfadeChanged: (bool enabled) {
                unawaited(settings.setCrossfade(enabled: enabled));
              },
              onCrossfadeSecondsChanged: (int seconds) {
                unawaited(settings.setCrossfade(seconds: seconds));
              },
              onPresetSelected: (EqPresetId preset) {
                unawaited(settings.applyEqPreset(preset));
              },
              onBandChanged: (int index, double gainDb) {
                unawaited(settings.setEqBand(index, gainDb));
              },
              onResetEq: () => unawaited(settings.resetEq()),
            ),
          );
        },
      ),
    );
  }
}

/// Section 4: Offline downloads summary with strict 2-step purge confirmation.
class MobileSettingsDownloadsSection extends StatelessWidget {
  const MobileSettingsDownloadsSection({super.key, required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final strings = controller.strings;
    final library = controller.library;
    final offline = library.offlineSnapshot;
    final mbRaw = (offline.totalBytes / (1024.0 * 1024.0)).toStringAsFixed(1);
    final mbText = strings.locale == SeaowLocale.fr
        ? mbRaw.replaceAll('.', ',')
        : mbRaw;
    final hasDownloads =
        offline.tracks.isNotEmpty || offline.collections.isNotEmpty;

    return MobileSettingsCardSection(
      sectionKey: const ValueKey<String>('mobile_settings_sec_downloads'),
      eyebrow: strings.secDownloadsUpper,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              const SeaowIcon(SeaowIcons.downloadDone, size: 19.0),
              const SizedBox(width: 10.0),
              Expanded(
                child: Text(
                  '${offline.tracks.length} ${strings.downloadsTracksSuffix} '
                  '\u00B7 $mbText ${strings.sizeUnitMb}',
                  style: SeaowTypography.trackTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
              ),
            ],
          ),
          if (hasDownloads) ...<Widget>[
            const SizedBox(height: 12.0),
            if (!library.confirmPurgePending)
              FilledButton.tonal(
                key: const ValueKey<String>('mobile_settings_purge_step1_btn'),
                onPressed: library.requestPurgeDownloads,
                style: FilledButton.styleFrom(
                  minimumSize: const Size.fromHeight(44.0),
                  backgroundColor: scheme.errorContainer,
                  foregroundColor: scheme.onErrorContainer,
                  shape: SeaowShapes.pillShape,
                ),
                child: Text(strings.downloadsPurge),
              )
            else ...<Widget>[
              Text(
                strings.downloadsPurgeConfirm,
                style: SeaowTypography.trackSubtitle.copyWith(
                  color: scheme.error,
                  fontWeight: FontWeight.w600,
                ),
              ),
              const SizedBox(height: 8.0),
              Row(
                children: <Widget>[
                  Expanded(
                    child: FilledButton.tonal(
                      key: const ValueKey<String>(
                        'mobile_settings_purge_confirm_btn',
                      ),
                      onPressed: () {
                        unawaited(library.confirmPurgeDownloads());
                      },
                      style: FilledButton.styleFrom(
                        minimumSize: const Size(44.0, 44.0),
                        backgroundColor: scheme.errorContainer,
                        foregroundColor: scheme.onErrorContainer,
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Text(strings.downloadsPurgeConfirmCta),
                    ),
                  ),
                  const SizedBox(width: 8.0),
                  TextButton(
                    key: const ValueKey<String>(
                      'mobile_settings_purge_cancel_btn',
                    ),
                    onPressed: library.cancelPurgeDownloads,
                    style: TextButton.styleFrom(
                      minimumSize: const Size(44.0, 44.0),
                    ),
                    child: Text(strings.commonCancel),
                  ),
                ],
              ),
            ],
          ],
        ],
      ),
    );
  }
}

/// Section 6: SOLE consumer surface displaying the brand name (`strings.aboutAppName`),
/// version, direct-only OTA update controls, copyright, and legal disclaimer.
class MobileSettingsAboutSection extends StatelessWidget {
  const MobileSettingsAboutSection({
    super.key,
    required this.controller,
    required this.isStoreDistribution,
  });

  final AppController controller;
  final bool isStoreDistribution;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final strings = controller.strings;
    final settings = controller.settings;
    final updates = controller.updates;
    final state = updates.state;
    final hideOta = state.isStoreManaged || isStoreDistribution;

    final String otaLabel;
    final VoidCallback? otaOnPressed;
    final bool primaryCta;
    if (state.stage == UpdateStage.confirmation) {
      otaLabel = strings.aboutInstallUpdate;
      otaOnPressed = () => unawaited(updates.retryConfirmation());
      primaryCta = true;
    } else if (state.stage == UpdateStage.ready ||
        state.stage == UpdateStage.permission) {
      otaLabel = strings.aboutInstallUpdate;
      otaOnPressed = () => unawaited(updates.startOrInstallUpdate());
      primaryCta = true;
    } else if (state.stage == UpdateStage.available && state.canStart) {
      final ver = state.availableVersion?.trim() ?? '';
      otaLabel = ver.isNotEmpty
          ? '${strings.aboutUpdateCta} ($ver)'
          : strings.aboutUpdateCta;
      otaOnPressed = () => unawaited(updates.startOrInstallUpdate());
      primaryCta = true;
    } else if (state.isBusy || state.checking) {
      otaLabel = strings.aboutUpdateChecking;
      otaOnPressed = null;
      primaryCta = false;
    } else {
      otaLabel = state.stage == UpdateStage.error
          ? strings.aboutRetry
          : strings.aboutCheckUpdates;
      otaOnPressed = () => unawaited(updates.checkForUpdates());
      primaryCta = false;
    }

    final showProgress =
        state.stage == UpdateStage.preparing ||
        state.stage == UpdateStage.downloading ||
        state.stage == UpdateStage.installing;
    final String? progressText;
    if (state.stage == UpdateStage.downloading) {
      progressText = state.percent > 0
          ? '${strings.aboutDownloadingPrefix} ${state.percent}%'
          : strings.aboutDownloadingPrefix;
    } else if (state.stage == UpdateStage.installing ||
        state.stage == UpdateStage.preparing) {
      progressText = strings.aboutInstallingPrefix;
    } else {
      progressText = null;
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        MobileSettingsCardSection(
          sectionKey: const ValueKey<String>('mobile_settings_sec_about'),
          eyebrow: strings.secAboutUpper,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  SeaowEmblem(
                    size: 38.0,
                    channelOverride: settings.updateChannel,
                  ),
                  const SizedBox(width: 12.0),
                  Expanded(
                    child: Text(
                      strings.aboutAppName,
                      style: SeaowTypography.sectionTitle.copyWith(
                        fontSize: 16.0,
                        color: scheme.onSurface,
                      ),
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 11.0,
                      vertical: 5.0,
                    ),
                    decoration: BoxDecoration(
                      color: scheme.primaryContainer,
                      borderRadius: SeaowShapes.fullRadius,
                    ),
                    child: Text(
                      'v${updates.currentVersion}',
                      style: SeaowTypography.timestamp.copyWith(
                        fontWeight: FontWeight.w700,
                        color: scheme.onPrimaryContainer,
                      ),
                    ),
                  ),
                ],
              ),
              if (!hideOta) ...<Widget>[
                const SizedBox(height: 14.0),
                Text(
                  strings.aboutUpdateChannel,
                  style: SeaowTypography.trackTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
                const SizedBox(height: 8.0),
                SegmentedButton<SeaowAppChannel>(
                  key: const ValueKey<String>(
                    'mobile_settings_channel_segmented',
                  ),
                  showSelectedIcon: false,
                  style: const ButtonStyle(
                    padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(
                      EdgeInsets.symmetric(horizontal: 6.0),
                    ),
                    minimumSize: WidgetStatePropertyAll<Size>(Size(0.0, 40.0)),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                  segments: <ButtonSegment<SeaowAppChannel>>[
                    ButtonSegment<SeaowAppChannel>(
                      value: SeaowAppChannel.release,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.channelProduction, maxLines: 1),
                      ),
                    ),
                    ButtonSegment<SeaowAppChannel>(
                      value: SeaowAppChannel.beta,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.channelBeta, maxLines: 1),
                      ),
                    ),
                    ButtonSegment<SeaowAppChannel>(
                      value: SeaowAppChannel.nightly,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.channelNightly, maxLines: 1),
                      ),
                    ),
                  ],
                  selected: <SeaowAppChannel>{settings.updateChannel},
                  onSelectionChanged: (Set<SeaowAppChannel> next) {
                    if (next.isNotEmpty) {
                      unawaited(settings.setUpdateChannel(next.first));
                    }
                  },
                ),
                const SizedBox(height: 12.0),
                if (showProgress) ...<Widget>[
                  ClipRRect(
                    borderRadius: SeaowShapes.fullRadius,
                    child: LinearProgressIndicator(
                      minHeight: 6.0,
                      value: state.stage == UpdateStage.downloading &&
                              state.percent > 0
                          ? (state.percent / 100.0).clamp(0.0, 1.0)
                          : null,
                    ),
                  ),
                  if (progressText != null) ...<Widget>[
                    const SizedBox(height: 6.0),
                    Text(
                      progressText,
                      style: SeaowTypography.timestamp.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                  const SizedBox(height: 8.0),
                ],
                if (primaryCta)
                  FilledButton(
                    key: const ValueKey<String>('mobile_settings_ota_btn'),
                    onPressed: otaOnPressed,
                    style: FilledButton.styleFrom(
                      minimumSize: const Size.fromHeight(44.0),
                      shape: SeaowShapes.pillShape,
                    ),
                    child: Text(otaLabel),
                  )
                else
                  FilledButton.tonal(
                    key: const ValueKey<String>('mobile_settings_ota_btn'),
                    onPressed: otaOnPressed,
                    style: FilledButton.styleFrom(
                      minimumSize: const Size.fromHeight(44.0),
                      backgroundColor: scheme.surfaceContainerHighest,
                      foregroundColor: scheme.onSurface,
                      shape: SeaowShapes.pillShape,
                    ),
                    child: Text(otaLabel),
                  ),
                if (state.upToDate) ...<Widget>[
                  const SizedBox(height: 6.0),
                  Text(
                    strings.aboutUpToDate,
                    style: SeaowTypography.timestamp.copyWith(
                      color: ext.success,
                    ),
                  ),
                ] else if (state.stage == UpdateStage.error) ...<Widget>[
                  const SizedBox(height: 6.0),
                  Text(
                    state.reason == 'channel_downgrade_reinstall'
                        ? strings.aboutChannelDowngradeAndroid
                        : strings.aboutUpdateError,
                    style: SeaowTypography.timestamp.copyWith(
                      color: scheme.error,
                    ),
                  ),
                ],
              ],
            ],
          ),
        ),
        const SizedBox(height: 12.0),
        Text(
          strings.aboutCopyright,
          textAlign: TextAlign.center,
          style: SeaowTypography.timestamp.copyWith(
            fontWeight: FontWeight.w600,
            color: scheme.outline,
          ),
        ),
        const SizedBox(height: 4.0),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8.0),
          child: Text(
            strings.aboutLegalDisclaimer,
            textAlign: TextAlign.center,
            style: SeaowTypography.timestamp.copyWith(
              fontSize: 11.5,
              height: 1.45,
              color: scheme.outline,
            ),
          ),
        ),
      ],
    );
  }
}
