import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/social.dart';
import '../state/app_controller.dart';
import '../state/social_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/qr_code_widget.dart';
import '../widgets/seaow_artwork.dart';
import 'desktop_helpers.dart';
import 'desktop_popovers.dart';

/// Account & Devices pane inside Desktop Settings. Strictly omits redundant
/// local device rows and renders "Add a device" pairing plus paired remote
/// devices only, Discord RPC, Last.fm, and recommendation reset.
class DesktopAccountSettingsPane extends StatefulWidget {
  const DesktopAccountSettingsPane({super.key, required this.controller});

  final AppController controller;

  @override
  State<DesktopAccountSettingsPane> createState() =>
      _DesktopAccountSettingsPaneState();
}

class _DesktopAccountSettingsPaneState
    extends State<DesktopAccountSettingsPane> {
  final TextEditingController _pairController = TextEditingController();
  final TextEditingController _lastFmUser = TextEditingController();
  final TextEditingController _lastFmPass = TextEditingController();

  @override
  void dispose() {
    _pairController.dispose();
    _lastFmUser.dispose();
    _lastFmPass.dispose();
    super.dispose();
  }

  Future<void> _claimPair() async {
    final raw = _pairController.text.trim();
    if (raw.isEmpty) {
      return;
    }
    final ok = await widget.controller.social.claimPairingCode(raw);
    if (ok && mounted) {
      _pairController.clear();
    }
  }

  Future<void> _submitLastFm() async {
    final user = _lastFmUser.text.trim();
    final pass = _lastFmPass.text;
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
        _lastFmPass.clear();
        if (ok) {
          _lastFmUser.clear();
        }
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final auth = controller.auth;
    final social = controller.social;
    final settings = controller.settings;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final remotes = desktopRemoteDevices(social);
    final pair = social.activePairCode;

    final planText = switch (auth.snapshot.plan) {
      SubscriptionPlan.premium => strings.accountPlanPremium,
      SubscriptionPlan.free => strings.accountPlanFree,
      SubscriptionPlan.unknown =>
        auth.signedIn ? strings.accountPlanSignedIn : strings.accountSignedOut,
    };

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _AccountCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  if (auth.snapshot.avatarUrl != null &&
                      auth.snapshot.avatarUrl!.trim().isNotEmpty)
                    SeaowArtwork(
                      coverUrl: auth.snapshot.avatarUrl,
                      bridge: controller.bridge,
                      size: 42.0,
                      targetPixels: 256,
                      circular: true,
                      showFallbackGlyph: false,
                    )
                  else
                    Container(
                      width: 42.0,
                      height: 42.0,
                      decoration: BoxDecoration(
                        color: scheme.primaryContainer,
                        shape: BoxShape.circle,
                      ),
                      alignment: Alignment.center,
                      child: Text(
                        auth.initials.isEmpty ? '?' : auth.initials,
                        style: SeaowTypography.trackTitle.copyWith(
                          color: scheme.onPrimaryContainer,
                        ),
                      ),
                    ),
                  const SizedBox(width: 12.0),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          auth.snapshot.fullName.isNotEmpty
                              ? sanitizeDisplayText(auth.snapshot.fullName)
                              : strings.accountFallbackName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.trackTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                        const SizedBox(height: 2.0),
                        Text(
                          planText,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (auth.busy)
                    TextButton(
                      onPressed: () {
                        unawaited(auth.cancelSignIn());
                      },
                      child: Text(strings.commonCancel),
                    )
                  else
                    OutlinedButton(
                      onPressed: () {
                        unawaited(
                          auth.signInWithGoogle(
                            switchAccount: true,
                            darkTheme: isDark,
                          ),
                        );
                      },
                      style: OutlinedButton.styleFrom(
                        shape: SeaowShapes.pillShape,
                      ),
                      child: Text(strings.accountSwitch),
                    ),
                  if (auth.signedIn) ...<Widget>[
                    const SizedBox(width: 8.0),
                    TextButton(
                      onPressed: () {
                        unawaited(auth.signOut());
                      },
                      child: Text(
                        strings.accountSignOut,
                        style: TextStyle(color: scheme.error),
                      ),
                    ),
                  ],
                ],
              ),
              if (auth.errorMessage != null &&
                  auth.errorMessage!.isNotEmpty) ...<Widget>[
                const SizedBox(height: 10.0),
                Text(
                  auth.errorMessage!,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: scheme.error,
                  ),
                ),
              ],
            ],
          ),
        ),
        const SizedBox(height: 16.0),
        _AccountCard(
          key: const ValueKey<String>('desktop_settings_add_device_card'),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Row(
                children: <Widget>[
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          strings.devicesAddDevice,
                          style: SeaowTypography.trackTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                        const SizedBox(height: 2.0),
                        Text(
                          strings.pairDesc,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 12.0),
                  FilledButton.tonal(
                    key: const ValueKey<String>(
                      'desktop_settings_pair_generate_btn',
                    ),
                    onPressed: social.connectBusy
                        ? null
                        : () {
                            unawaited(social.createPairingCode());
                          },
                    style: FilledButton.styleFrom(
                      shape: SeaowShapes.pillShape,
                    ),
                    child: Text(
                      social.connectBusy
                          ? strings.pairGenerating
                          : strings.pairGenerateBtn,
                    ),
                  ),
                ],
              ),
              if (pair != null) ...<Widget>[
                const SizedBox(height: 14.0),
                Row(
                  children: <Widget>[
                    QrCodeWidget(data: pair.qrUri, size: 120.0),
                    const SizedBox(width: 16.0),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Text(
                            strings.pairActiveCodePrefix,
                            style: SeaowTypography.trackSubtitle.copyWith(
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                          const SizedBox(height: 4.0),
                          SelectableText(
                            pair.code,
                            style: SeaowTypography.screenTitle.copyWith(
                              letterSpacing: 2.0,
                              color: scheme.primary,
                            ),
                          ),
                          const SizedBox(height: 4.0),
                          Text(
                            strings.pairExpires,
                            style: SeaowTypography.timestamp.copyWith(
                              color: scheme.onSurfaceVariant,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ],
              const SizedBox(height: 14.0),
              Row(
                children: <Widget>[
                  Expanded(
                    child: TextField(
                      controller: _pairController,
                      maxLength: 64,
                      decoration: InputDecoration(
                        counterText: '',
                        isDense: true,
                        hintText: strings.pairInputPlaceholder,
                      ),
                      onSubmitted: (_) {
                        unawaited(_claimPair());
                      },
                    ),
                  ),
                  const SizedBox(width: 10.0),
                  FilledButton(
                    onPressed: social.connectBusy
                        ? null
                        : () {
                            unawaited(_claimPair());
                          },
                    style: FilledButton.styleFrom(
                      shape: SeaowShapes.pillShape,
                    ),
                    child: Text(strings.pairSubmit),
                  ),
                ],
              ),
              if (social.connectCreds != null) ...<Widget>[
                const SizedBox(height: 8.0),
                Text(
                  social.connectConnected
                      ? strings.pairLinkedLive
                      : strings.pairLinked,
                  style: SeaowTypography.timestamp.copyWith(
                    color: ext.success,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
              if (social.connectError != null &&
                  social.connectError!.isNotEmpty) ...<Widget>[
                const SizedBox(height: 8.0),
                Text(
                  social.connectError!,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: scheme.error,
                  ),
                ),
              ],
              const SizedBox(height: 16.0),
              Text(
                strings.devicesOtherDevicesUpper,
                style: SeaowTypography.sectionEyebrow.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(height: 8.0),
              if (remotes.isEmpty)
                Text(
                  strings.devicesPairEmptyHint,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                )
              else
                for (final device in remotes) ...<Widget>[
                  DesktopRemoteDeviceTile(
                    device: device,
                    isActive: social.activeConnectDeviceId == device.deviceId,
                    strings: strings,
                    showStatusSubtitle: true,
                    onTransfer: () {
                      final st = controller.player.state;
                      unawaited(
                        social.transferToRemoteDevice(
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
                    },
                    onUnlink: () {
                      unawaited(social.unlinkDevice(device.deviceId));
                    },
                  ),
                  const SizedBox(height: 6.0),
                ],
            ],
          ),
        ),
        const SizedBox(height: 16.0),
        _AccountCard(
          child: Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  strings.accountDiscord,
                  style: SeaowTypography.trackTitle.copyWith(
                    fontSize: 14.0,
                    color: scheme.onSurface,
                  ),
                ),
              ),
              Switch(
                value: settings.settings.discordPresence,
                onChanged: (bool value) {
                  unawaited(settings.setDiscordPresence(value));
                },
              ),
            ],
          ),
        ),
        if (social.lastFmStatus.configured) ...<Widget>[
          const SizedBox(height: 16.0),
          _AccountCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  strings.lastFmTitle,
                  style: SeaowTypography.trackTitle.copyWith(
                    color: scheme.onSurface,
                  ),
                ),
                const SizedBox(height: 8.0),
                if (social.lastFmStatus.connected) ...<Widget>[
                  Row(
                    children: <Widget>[
                      Expanded(
                        child: Text(
                          '${strings.lastFmConnectedAs} ${social.lastFmStatus.username ?? settings.settings.lastfmUsername}',
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: ext.success,
                          ),
                        ),
                      ),
                      Switch(
                        value: settings.settings.lastfmScrobbling,
                        onChanged: (bool value) {
                          unawaited(settings.setLastFmScrobbling(value));
                        },
                      ),
                      const SizedBox(width: 8.0),
                      TextButton(
                        onPressed: () {
                          unawaited(social.signOutLastFm());
                        },
                        child: Text(strings.lastFmSignOut),
                      ),
                    ],
                  ),
                ] else ...<Widget>[
                  Row(
                    children: <Widget>[
                      Expanded(
                        child: TextField(
                          controller: _lastFmUser,
                          maxLength: 64,
                          decoration: InputDecoration(
                            counterText: '',
                            isDense: true,
                            hintText: strings.lastFmUsername,
                          ),
                        ),
                      ),
                      const SizedBox(width: 10.0),
                      Expanded(
                        child: TextField(
                          controller: _lastFmPass,
                          maxLength: 128,
                          obscureText: true,
                          decoration: InputDecoration(
                            counterText: '',
                            isDense: true,
                            hintText: strings.lastFmPassword,
                          ),
                          onSubmitted: (_) {
                            unawaited(_submitLastFm());
                          },
                        ),
                      ),
                      const SizedBox(width: 10.0),
                      FilledButton.tonal(
                        onPressed: social.lastFmBusy
                            ? null
                            : () {
                                unawaited(_submitLastFm());
                              },
                        style: FilledButton.styleFrom(
                          shape: SeaowShapes.pillShape,
                        ),
                        child: Text(
                          social.lastFmBusy
                              ? strings.lastFmSigningIn
                              : strings.lastFmSignIn,
                        ),
                      ),
                    ],
                  ),
                  if (social.lastFmError != null &&
                      social.lastFmError!.isNotEmpty) ...<Widget>[
                    const SizedBox(height: 8.0),
                    Text(
                      social.lastFmError!,
                      style: SeaowTypography.trackSubtitle.copyWith(
                        color: scheme.error,
                      ),
                    ),
                  ],
                ],
              ],
            ),
          ),
        ],
        const SizedBox(height: 16.0),
        Row(
          children: <Widget>[
            TextButton(
              onPressed: () {
                unawaited(settings.resetRecommendations());
              },
              child: Text(
                strings.accountResetReco,
                style: SeaowTypography.trackSubtitle.copyWith(
                  color: scheme.onSurfaceVariant,
                ),
              ),
            ),
            if (settings.recommendationsResetDone) ...<Widget>[
              const SizedBox(width: 10.0),
              Flexible(
                child: Text(
                  strings.accountResetDone,
                  style: SeaowTypography.timestamp.copyWith(color: ext.success),
                ),
              ),
            ],
          ],
        ),
      ],
    );
  }
}

class _AccountCard extends StatelessWidget {
  const _AccountCard({super.key, required this.child});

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
