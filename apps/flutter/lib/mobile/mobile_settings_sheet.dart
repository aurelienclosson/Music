import 'dart:async';

import 'package:material_ui/material_ui.dart' hide RepeatMode;

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../state/social_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_settings_sections.dart';
import 'mobile_sheet_chrome.dart';

/// Material 3 Mobile Settings modal sheet organizing all 6 consumer sections:
/// Account (profile, switch/sign-out, Last.fm, recommendation reset),
/// Appearance (`Espresso | Crema | Système` & `Français | English`),
/// Sound & Equalizer, Downloads (2-step purge), Linked Devices, and About.
class MobileSettingsSheet extends StatefulWidget {
  const MobileSettingsSheet({
    super.key,
    required this.controller,
    required this.onClose,
    this.onOpenDevices,
  });

  final AppController controller;
  final VoidCallback onClose;
  final VoidCallback? onOpenDevices;

  @override
  State<MobileSettingsSheet> createState() => _MobileSettingsSheetState();
}

class _MobileSettingsSheetState extends State<MobileSettingsSheet> {
  bool _isStoreDistribution = false;

  @override
  void initState() {
    super.initState();
    unawaited(_hydrateAppInfo());
    unawaited(widget.controller.social.refreshLastFmStatus());
  }

  Future<void> _hydrateAppInfo() async {
    final platform = widget.controller.mobilePlatform;
    if (platform == null) {
      return;
    }
    try {
      final info = await platform.getAppInfo();
      if (mounted) {
        setState(() => _isStoreDistribution = info.distribution == 'store');
      }
    } catch (_) {
      // Fall back to UpdateController.state.isStoreManaged.
    }
  }

  void _handleClose() {
    widget.controller.library.cancelPurgeDownloads();
    widget.onClose();
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final strings = controller.strings;
    final auth = controller.auth;
    final settings = controller.settings;
    final remoteCount = controller.social.remoteDevices.length;

    final planText = switch (auth.snapshot.plan) {
      SubscriptionPlan.premium => strings.accountPlanPremium,
      SubscriptionPlan.free => strings.accountPlanFree,
      SubscriptionPlan.unknown =>
        auth.signedIn ? strings.accountPlanSignedIn : strings.accountSignedOut,
    };
    final handle = auth.snapshot.handle?.trim() ?? '';
    final subtitleText = handle.isNotEmpty
        ? '${sanitizeDisplayText(handle)} \u00B7 $planText'
        : planText;

    return MobileSheetBackdrop(
      sheetKey: const ValueKey<String>('mobile_settings_sheet'),
      onClose: _handleClose,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          MobileSheetHeader(
            title: strings.settingsTitle,
            closeTooltip: MobileTooltips.close(strings),
            closeButtonKey: const ValueKey<String>('mobile_settings_close_btn'),
            onClose: _handleClose,
          ),
          const SizedBox(height: 16.0),
          MobileSettingsCardSection(
            sectionKey: const ValueKey<String>('mobile_settings_sec_account'),
            eyebrow: strings.secAccountUpper,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    MobileAccountAvatarButton(
                      size: 44.0,
                      avatarUrl: auth.snapshot.avatarUrl,
                      initials: auth.initials,
                      tooltip: strings.accountFallbackName,
                      onTap: () {},
                    ),
                    const SizedBox(width: 12.0),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text(
                            auth.snapshot.fullName.trim().isNotEmpty
                                ? sanitizeDisplayText(auth.snapshot.fullName)
                                : strings.accountFallbackName,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.trackTitle.copyWith(
                              fontSize: 15.5,
                              color: scheme.onSurface,
                            ),
                          ),
                          const SizedBox(height: 2.0),
                          Text(
                            subtitleText,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: SeaowTypography.trackSubtitle.copyWith(
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12.0),
                Row(
                  children: <Widget>[
                    Expanded(
                      child: FilledButton.tonal(
                        key: const ValueKey<String>(
                          'mobile_settings_switch_account_btn',
                        ),
                        onPressed: auth.busy
                            ? null
                            : () {
                                unawaited(
                                  auth.signInWithGoogle(
                                    switchAccount: true,
                                    darkTheme: isDark,
                                  ),
                                );
                              },
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(44.0, 42.0),
                          backgroundColor: scheme.surfaceContainerHighest,
                          foregroundColor: scheme.onSurface,
                          shape: SeaowShapes.pillShape,
                          padding: const EdgeInsets.symmetric(horizontal: 10.0),
                        ),
                        child: Text(
                          strings.accountSwitch,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8.0),
                    Expanded(
                      child: FilledButton.tonal(
                        key: const ValueKey<String>(
                          'mobile_settings_sign_out_btn',
                        ),
                        onPressed: auth.busy
                            ? null
                            : () => unawaited(auth.signOut()),
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(44.0, 42.0),
                          backgroundColor: scheme.errorContainer,
                          foregroundColor: scheme.onErrorContainer,
                          shape: SeaowShapes.pillShape,
                          padding: const EdgeInsets.symmetric(horizontal: 10.0),
                        ),
                        child: Text(
                          strings.accountSignOut,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ),
                  ],
                ),
                MobileSettingsLastFmBlock(controller: controller),
                Divider(
                  height: 24.0,
                  thickness: 1.0,
                  color: scheme.outlineVariant,
                ),
                Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton(
                    key: const ValueKey<String>(
                      'mobile_settings_reset_reco_btn',
                    ),
                    onPressed: () {
                      unawaited(settings.resetRecommendations());
                    },
                    style: TextButton.styleFrom(
                      minimumSize: const Size(40.0, 40.0),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 6.0,
                        vertical: 4.0,
                      ),
                      foregroundColor: scheme.onSurfaceVariant,
                    ),
                    child: Text(strings.accountResetReco),
                  ),
                ),
                if (settings.recommendationsResetDone)
                  Padding(
                    padding: const EdgeInsets.only(left: 6.0, top: 2.0),
                    child: Text(
                      strings.accountResetDone,
                      key: const ValueKey<String>(
                        'mobile_settings_reset_reco_done',
                      ),
                      style: SeaowTypography.timestamp.copyWith(
                        color: ext.success,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
              ],
            ),
          ),
          const SizedBox(height: 16.0),
          MobileSettingsCardSection(
            sectionKey: const ValueKey<String>(
              'mobile_settings_sec_appearance',
            ),
            eyebrow: strings.secAppearanceUpper,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Text(
                  strings.appearanceTheme,
                  style: SeaowTypography.trackTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
                const SizedBox(height: 8.0),
                SegmentedButton<SeaowThemePreference>(
                  key: const ValueKey<String>(
                    'mobile_settings_theme_segmented',
                  ),
                  showSelectedIcon: false,
                  style: const ButtonStyle(
                    padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(
                      EdgeInsets.symmetric(horizontal: 6.0),
                    ),
                    minimumSize: WidgetStatePropertyAll<Size>(Size(0.0, 40.0)),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                  segments: <ButtonSegment<SeaowThemePreference>>[
                    ButtonSegment<SeaowThemePreference>(
                      value: SeaowThemePreference.espresso,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.themeEspresso, maxLines: 1),
                      ),
                    ),
                    ButtonSegment<SeaowThemePreference>(
                      value: SeaowThemePreference.crema,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.themeCrema, maxLines: 1),
                      ),
                    ),
                    ButtonSegment<SeaowThemePreference>(
                      value: SeaowThemePreference.system,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.themeSystem, maxLines: 1),
                      ),
                    ),
                  ],
                  selected: <SeaowThemePreference>{settings.themePreference},
                  onSelectionChanged: (Set<SeaowThemePreference> next) {
                    if (next.isNotEmpty) {
                      unawaited(settings.setThemePreference(next.first));
                    }
                  },
                ),
                const SizedBox(height: 14.0),
                Text(
                  strings.appearanceLanguage,
                  style: SeaowTypography.trackTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
                const SizedBox(height: 8.0),
                SegmentedButton<SeaowLocale>(
                  key: const ValueKey<String>('mobile_settings_lang_segmented'),
                  showSelectedIcon: false,
                  style: const ButtonStyle(
                    padding: WidgetStatePropertyAll<EdgeInsetsGeometry>(
                      EdgeInsets.symmetric(horizontal: 8.0),
                    ),
                    minimumSize: WidgetStatePropertyAll<Size>(Size(0.0, 40.0)),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  ),
                  segments: <ButtonSegment<SeaowLocale>>[
                    ButtonSegment<SeaowLocale>(
                      value: SeaowLocale.fr,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.langFr, maxLines: 1),
                      ),
                    ),
                    ButtonSegment<SeaowLocale>(
                      value: SeaowLocale.en,
                      label: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(strings.langEn, maxLines: 1),
                      ),
                    ),
                  ],
                  selected: <SeaowLocale>{settings.locale},
                  onSelectionChanged: (Set<SeaowLocale> next) {
                    if (next.isNotEmpty) {
                      unawaited(settings.setLocale(next.first));
                    }
                  },
                ),
              ],
            ),
          ),
          const SizedBox(height: 16.0),
          MobileSettingsSoundSection(controller: controller),
          const SizedBox(height: 16.0),
          MobileSettingsDownloadsSection(controller: controller),
          const SizedBox(height: 16.0),
          MobileSettingsCardSection(
            sectionKey: const ValueKey<String>('mobile_settings_sec_devices'),
            eyebrow: strings.devicesLinkedEyebrow,
            padding: EdgeInsets.zero,
            child: InkWell(
              key: const ValueKey<String>('mobile_settings_linked_devices_row'),
              borderRadius: SeaowShapes.lgRadius,
              onTap: widget.onOpenDevices,
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 52.0),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 14.0,
                    vertical: 12.0,
                  ),
                  child: Row(
                    children: <Widget>[
                      SeaowIcon(
                        SeaowIcons.devices,
                        size: 20.0,
                        color: scheme.primary,
                      ),
                      const SizedBox(width: 12.0),
                      Expanded(
                        child: Text(
                          remoteCount == 0
                              ? strings.devicesAddDevice
                              : '$remoteCount ${strings.navDevices.toLowerCase()}',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.trackTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                      ),
                      SeaowIcon(
                        SeaowIcons.chevronRight,
                        size: 18.0,
                        color: scheme.onSurfaceVariant,
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(height: 16.0),
          MobileSettingsAboutSection(
            controller: controller,
            isStoreDistribution: _isStoreDistribution,
          ),
        ],
      ),
    );
  }
}
