import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../models/update_state.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/eq_controls.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_nav_models.dart';
import 'desktop_settings_account_pane.dart';

/// Renders the active content pane inside [DesktopSettingsModal].
class DesktopSettingsPaneContent extends StatelessWidget {
  const DesktopSettingsPaneContent({
    super.key,
    required this.controller,
    required this.tab,
    required this.onCloseSettings,
  });

  final AppController controller;
  final DesktopSettingsTab tab;
  final VoidCallback onCloseSettings;

  @override
  Widget build(BuildContext context) {
    switch (tab) {
      case DesktopSettingsTab.appearance:
        return _AppearancePane(controller: controller);
      case DesktopSettingsTab.sound:
        return _SoundPane(controller: controller);
      case DesktopSettingsTab.account:
        return DesktopAccountSettingsPane(controller: controller);
      case DesktopSettingsTab.application:
        return _ApplicationPane(
          controller: controller,
          onCloseSettings: onCloseSettings,
        );
      case DesktopSettingsTab.downloads:
        return _DownloadsPane(controller: controller);
      case DesktopSettingsTab.about:
        return _AboutPane(controller: controller);
    }
  }
}

class _AppearancePane extends StatelessWidget {
  const _AppearancePane({required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final settings = controller.settings;
    final prefs = settings.settings;
    final scheme = Theme.of(context).colorScheme;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Text(
          strings.appearanceSub,
          style: SeaowTypography.trackSubtitle.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 18.0),
        _SettingSectionLabel(label: strings.appearanceTheme),
        const SizedBox(height: 8.0),
        _PillSegmentRow<SeaowThemePreference>(
          selected: prefs.themePreference,
          options: <(SeaowThemePreference, String)>[
            (SeaowThemePreference.espresso, strings.themeEspresso),
            (SeaowThemePreference.crema, strings.themeCrema),
            (SeaowThemePreference.system, strings.themeSystem),
          ],
          onSelected: (SeaowThemePreference pref) {
            unawaited(settings.setThemePreference(pref));
          },
        ),
        const SizedBox(height: 18.0),
        _SettingSectionLabel(label: strings.appearanceDensity),
        const SizedBox(height: 8.0),
        _PillSegmentRow<UiDensity>(
          selected: prefs.density,
          options: <(UiDensity, String)>[
            (UiDensity.comfortable, strings.densityComfortable),
            (UiDensity.compact, strings.densityCompact),
          ],
          onSelected: (UiDensity density) {
            unawaited(settings.setDensity(density));
          },
        ),
        const SizedBox(height: 18.0),
        _SettingSectionLabel(label: strings.appearanceLanguage),
        const SizedBox(height: 8.0),
        _PillSegmentRow<SeaowLocale>(
          selected: prefs.locale,
          options: <(SeaowLocale, String)>[
            (SeaowLocale.fr, strings.langFr),
            (SeaowLocale.en, strings.langEn),
          ],
          onSelected: (SeaowLocale locale) {
            unawaited(settings.setLocale(locale));
          },
        ),
      ],
    );
  }
}

class _SoundPane extends StatelessWidget {
  const _SoundPane({required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final settings = controller.settings;
    return EqControls(
      strings: controller.strings,
      audio: settings.settings.audio,
      activePreset: settings.activeEqPreset,
      collapsible: false,
      initiallyExpanded: true,
      onQualityChanged: (StreamQuality q) {
        unawaited(settings.setStreamQuality(q));
      },
      onNormalizeChanged: (bool v) {
        unawaited(settings.setNormalize(v));
      },
      onCrossfadeChanged: (bool v) {
        unawaited(settings.setCrossfade(enabled: v));
      },
      onCrossfadeSecondsChanged: (int sec) {
        unawaited(settings.setCrossfade(seconds: sec));
      },
      onPresetSelected: (EqPresetId preset) {
        unawaited(settings.applyEqPreset(preset));
      },
      onBandChanged: (int idx, double gain) {
        unawaited(settings.setEqBand(idx, gain));
      },
      onResetEq: () {
        unawaited(settings.resetEq());
      },
    );
  }
}

class _ApplicationPane extends StatelessWidget {
  const _ApplicationPane({
    required this.controller,
    required this.onCloseSettings,
  });

  final AppController controller;
  final VoidCallback onCloseSettings;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final settings = controller.settings;
    final prefs = settings.settings;
    final scheme = Theme.of(context).colorScheme;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Text(
          strings.sysSub,
          style: SeaowTypography.trackSubtitle.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 16.0),
        _SettingsCard(
          child: Column(
            children: <Widget>[
              Row(
                children: <Widget>[
                  Expanded(
                    child: Text(
                      strings.sysAutostart,
                      style: SeaowTypography.trackTitle.copyWith(
                        fontSize: 14.0,
                        color: scheme.onSurface,
                      ),
                    ),
                  ),
                  Switch(
                    value: prefs.launchAtStartup,
                    onChanged: (bool value) {
                      unawaited(settings.setLaunchAtStartup(value));
                    },
                  ),
                ],
              ),
              const SizedBox(height: 8.0),
              Row(
                children: <Widget>[
                  Expanded(
                    child: Text(
                      strings.sysCloseTray,
                      style: SeaowTypography.trackTitle.copyWith(
                        fontSize: 14.0,
                        color: scheme.onSurface,
                      ),
                    ),
                  ),
                  Switch(
                    value: prefs.closeToTray,
                    onChanged: (bool value) {
                      unawaited(settings.setCloseToTray(value));
                    },
                  ),
                ],
              ),
            ],
          ),
        ),
        const SizedBox(height: 16.0),
        Wrap(
          spacing: 10.0,
          runSpacing: 10.0,
          children: <Widget>[
            FilledButton.tonal(
              onPressed: () {
                onCloseSettings();
                unawaited(controller.toggleMiniMode(enabled: true));
              },
              style: FilledButton.styleFrom(shape: SeaowShapes.pillShape),
              child: Text(strings.sysMiniPlayer),
            ),
            OutlinedButton(
              onPressed: () {
                unawaited(controller.quitApplication());
              },
              style: OutlinedButton.styleFrom(shape: SeaowShapes.pillShape),
              child: Text(
                strings.sysQuit,
                style: TextStyle(color: scheme.error),
              ),
            ),
          ],
        ),
        const SizedBox(height: 18.0),
        Text(
          strings.sysShortcutsHint,
          style: SeaowTypography.timestamp.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
      ],
    );
  }
}

class _DownloadsPane extends StatelessWidget {
  const _DownloadsPane({required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final library = controller.library;
    final scheme = Theme.of(context).colorScheme;
    final count = library.downloadedTracks.length;
    final sizeMb = (library.offlineSnapshot.totalBytes / (1024 * 1024))
        .toStringAsFixed(1);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        Text(
          strings.downloadsSub,
          style: SeaowTypography.trackSubtitle.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 16.0),
        _SettingsCard(
          child: Row(
            children: <Widget>[
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      '$count ${strings.downloadsTracksSuffix}',
                      style: SeaowTypography.trackTitle.copyWith(
                        color: scheme.onSurface,
                      ),
                    ),
                    const SizedBox(height: 2.0),
                    Text(
                      '$sizeMb ${strings.sizeUnitMb}',
                      style: SeaowTypography.timestamp.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              if (!library.confirmPurgePending)
                OutlinedButton(
                  key: const ValueKey<String>(
                    'desktop_settings_purge_request_btn',
                  ),
                  onPressed: count == 0
                      ? null
                      : () => library.requestPurgeDownloads(),
                  style: OutlinedButton.styleFrom(
                    shape: SeaowShapes.pillShape,
                  ),
                  child: Text(strings.downloadsPurge),
                ),
            ],
          ),
        ),
        if (library.confirmPurgePending) ...<Widget>[
          const SizedBox(height: 12.0),
          _SettingsCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  strings.downloadsPurgeConfirm,
                  style: SeaowTypography.body.copyWith(color: scheme.onSurface),
                ),
                const SizedBox(height: 12.0),
                Row(
                  children: <Widget>[
                    TextButton(
                      onPressed: () => library.cancelPurgeDownloads(),
                      child: Text(strings.commonCancel),
                    ),
                    const SizedBox(width: 8.0),
                    FilledButton(
                      key: const ValueKey<String>(
                        'desktop_settings_purge_confirm_btn',
                      ),
                      onPressed: () {
                        unawaited(library.confirmPurgeDownloads());
                      },
                      style: FilledButton.styleFrom(
                        backgroundColor: scheme.error,
                        foregroundColor: scheme.onError,
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Text(strings.downloadsPurgeConfirmCta),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ],
    );
  }
}

class _AboutPane extends StatelessWidget {
  const _AboutPane({required this.controller});

  final AppController controller;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final settings = controller.settings;
    final updates = controller.updates;
    final state = updates.state;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;

    final String statusText;
    if (state.stage == UpdateStage.downloading) {
      statusText = state.percent > 0
          ? '${strings.aboutDownloadingPrefix} ${state.percent}%'
          : strings.aboutDownloadingPrefix;
    } else if (state.stage == UpdateStage.installing) {
      statusText = strings.aboutInstallingPrefix;
    } else if (state.isBusy) {
      statusText = strings.aboutUpdateChecking;
    } else if (state.stage == UpdateStage.ready ||
        state.stage == UpdateStage.available) {
      final ver = state.availableVersion ?? '';
      statusText = ver.isNotEmpty
          ? '${strings.aboutUpdateAvailable} \u00B7 $ver'
          : strings.aboutUpdateAvailable;
    } else if (state.stage == UpdateStage.error) {
      statusText = state.reason == 'channel_downgrade_reinstall'
          ? strings.aboutChannelDowngradeAndroid
          : strings.aboutUpdateError;
    } else {
      statusText = strings.aboutUpToDate;
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        _SettingsCard(
          child: Row(
            children: <Widget>[
              SeaowEmblem(
                size: 46.0,
                channelOverride: settings.updateChannel,
              ),
              const SizedBox(width: 14.0),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: <Widget>[
                    Text(
                      strings.aboutAppName,
                      style: SeaowTypography.sectionTitle.copyWith(
                        color: scheme.onSurface,
                      ),
                    ),
                    const SizedBox(height: 2.0),
                    Text(
                      strings.formatVersion(updates.currentVersion),
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ],
                ),
              ),
              if (state.canStart)
                FilledButton(
                  onPressed: () {
                    unawaited(updates.startOrInstallUpdate());
                  },
                  style: FilledButton.styleFrom(shape: SeaowShapes.pillShape),
                  child: Text(strings.aboutInstallRestart),
                )
              else
                OutlinedButton(
                  onPressed: state.isBusy
                      ? null
                      : () {
                          unawaited(updates.checkForUpdates());
                        },
                  style: OutlinedButton.styleFrom(
                    shape: SeaowShapes.pillShape,
                  ),
                  child: Text(
                    state.stage == UpdateStage.error
                        ? strings.aboutRetry
                        : strings.aboutCheckUpdates,
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: 16.0),
        _SettingSectionLabel(label: strings.aboutUpdateChannel),
        const SizedBox(height: 8.0),
        _PillSegmentRow<SeaowAppChannel>(
          key: const ValueKey<String>('desktop_settings_channel_selector'),
          selected: settings.updateChannel,
          options: <(SeaowAppChannel, String)>[
            (SeaowAppChannel.release, strings.channelProduction),
            (SeaowAppChannel.beta, strings.channelBeta),
            (SeaowAppChannel.nightly, strings.channelNightly),
          ],
          onSelected: (SeaowAppChannel ch) {
            unawaited(settings.setUpdateChannel(ch));
          },
        ),
        const SizedBox(height: 12.0),
        Text(
          statusText,
          style: SeaowTypography.trackSubtitle.copyWith(
            color: state.stage == UpdateStage.error
                ? scheme.error
                : (state.canStart ? ext.success : scheme.onSurfaceVariant),
          ),
        ),
        const SizedBox(height: 18.0),
        Text(
          strings.aboutCopyright,
          style: SeaowTypography.trackSubtitle.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
        const SizedBox(height: 6.0),
        Text(
          strings.aboutLegalDisclaimer,
          style: SeaowTypography.timestamp.copyWith(
            color: scheme.onSurfaceVariant,
          ),
        ),
      ],
    );
  }
}

class _SettingsCard extends StatelessWidget {
  const _SettingsCard({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(16.0),
      decoration: BoxDecoration(
        color: scheme.surfaceContainer,
        borderRadius: SeaowShapes.lgRadius,
      ),
      child: child,
    );
  }
}

class _SettingSectionLabel extends StatelessWidget {
  const _SettingSectionLabel({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Text(
      label,
      style: SeaowTypography.trackTitle.copyWith(
        fontSize: 14.0,
        color: Theme.of(context).colorScheme.onSurface,
      ),
    );
  }
}

class _PillSegmentRow<T> extends StatelessWidget {
  const _PillSegmentRow({
    super.key,
    required this.selected,
    required this.options,
    required this.onSelected,
  });

  final T selected;
  final List<(T, String)> options;
  final ValueChanged<T> onSelected;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(4.0),
      decoration: BoxDecoration(
        color: scheme.surfaceContainer,
        borderRadius: SeaowShapes.fullRadius,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          for (final opt in options)
            Material(
              color: opt.$1 == selected
                  ? scheme.secondaryContainer
                  : Colors.transparent,
              shape: SeaowShapes.pillShape,
              clipBehavior: Clip.antiAlias,
              child: InkWell(
                onTap: () => onSelected(opt.$1),
                customBorder: SeaowShapes.pillShape,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 18.0,
                    vertical: 9.0,
                  ),
                  child: Text(
                    opt.$2,
                    style: SeaowTypography.pillButton.copyWith(
                      fontSize: 13.0,
                      color: opt.$1 == selected
                          ? scheme.onSecondaryContainer
                          : scheme.onSurfaceVariant,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}
