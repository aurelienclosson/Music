import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../state/app_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_nav_models.dart';

/// Full-window Desktop sign-in view with warm ambient glow, emblem-only brand
/// identity, single Google CTA, and optional device pairing input.
class DesktopSignInView extends StatefulWidget {
  const DesktopSignInView({
    super.key,
    required this.controller,
    required this.onOpenSettings,
  });

  final AppController controller;
  final VoidCallback onOpenSettings;

  @override
  State<DesktopSignInView> createState() => _DesktopSignInViewState();
}

class _DesktopSignInViewState extends State<DesktopSignInView> {
  final TextEditingController _pairController = TextEditingController();
  bool _showPairInput = false;

  @override
  void dispose() {
    _pairController.dispose();
    super.dispose();
  }

  Future<void> _submitPairCode() async {
    final code = _pairController.text.trim();
    if (code.isEmpty) {
      return;
    }
    final ok = await widget.controller.social.claimPairingCode(code);
    if (ok && mounted) {
      _pairController.clear();
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        widget.controller,
        widget.controller.auth,
        widget.controller.settings,
        widget.controller.social,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = widget.controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final isDark = Theme.of(context).brightness == Brightness.dark;
        final auth = widget.controller.auth;
        final social = widget.controller.social;
        final maximized = widget.controller.isWindowMaximized;

        return Scaffold(
          key: const ValueKey<String>('desktop_sign_in_root'),
          backgroundColor: scheme.surface,
          body: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: RadialGradient(
                      center: const Alignment(0.0, -0.82),
                      radius: 0.92,
                      colors: <Color>[
                        scheme.primary.withValues(alpha: isDark ? 0.16 : 0.14),
                        scheme.surface.withValues(alpha: 0.0),
                      ],
                    ),
                  ),
                ),
              ),
              Column(
                children: <Widget>[
                  _SignInTopBar(
                    controller: widget.controller,
                    maximized: maximized,
                    onOpenSettings: widget.onOpenSettings,
                  ),
                  Expanded(
                    child: Center(
                      child: SingleChildScrollView(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 32.0,
                          vertical: 24.0,
                        ),
                        child: ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 440.0),
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: <Widget>[
                              DecoratedBox(
                                decoration: BoxDecoration(
                                  color: scheme.surfaceContainer,
                                  borderRadius: BorderRadius.circular(22.0),
                                ),
                                child: const SizedBox(
                                  width: 72.0,
                                  height: 72.0,
                                  child: Center(
                                    child: SeaowEmblem(
                                      size: 46.0,
                                      showCircularBackdrop: false,
                                    ),
                                  ),
                                ),
                              ),
                              const SizedBox(height: 24.0),
                              Text(
                                strings.onboardingTitle,
                                textAlign: TextAlign.center,
                                style: SeaowTypography.heroTitle.copyWith(
                                  color: scheme.onSurface,
                                ),
                              ),
                              const SizedBox(height: 10.0),
                              Text(
                                strings.onboardingSubtitle,
                                textAlign: TextAlign.center,
                                style: SeaowTypography.body.copyWith(
                                  color: scheme.onSurfaceVariant,
                                ),
                              ),
                              if (auth.errorMessage != null &&
                                  auth.errorMessage!.isNotEmpty) ...<Widget>[
                                const SizedBox(height: 18.0),
                                Container(
                                  width: double.infinity,
                                  padding: const EdgeInsets.symmetric(
                                    horizontal: 14.0,
                                    vertical: 10.0,
                                  ),
                                  decoration: BoxDecoration(
                                    color: scheme.errorContainer,
                                    borderRadius: SeaowShapes.mdRadius,
                                  ),
                                  child: Text(
                                    auth.errorMessage!,
                                    textAlign: TextAlign.center,
                                    style: SeaowTypography.trackSubtitle
                                        .copyWith(
                                          color: scheme.onErrorContainer,
                                        ),
                                  ),
                                ),
                              ],
                              const SizedBox(height: 28.0),
                              ConstrainedBox(
                                constraints: const BoxConstraints(
                                  minWidth: 260.0,
                                  maxWidth: 360.0,
                                  minHeight: SeaowTypography.primaryCtaHeight,
                                ),
                                child: FilledButton(
                                  key: const ValueKey<String>(
                                    'desktop_sign_in_google_btn',
                                  ),
                                  onPressed: auth.busy
                                      ? null
                                      : () {
                                          unawaited(
                                            auth.signInWithGoogle(
                                              darkTheme: isDark,
                                            ),
                                          );
                                        },
                                  style: FilledButton.styleFrom(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 24.0,
                                      vertical: 12.0,
                                    ),
                                    shape: SeaowShapes.pillShape,
                                  ),
                                  child: Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: <Widget>[
                                      if (auth.busy)
                                        SizedBox(
                                          width: 16.0,
                                          height: 16.0,
                                          child: CircularProgressIndicator(
                                            strokeWidth: 2.0,
                                            color: scheme.onPrimary,
                                          ),
                                        )
                                      else
                                        SeaowIcon(
                                          SeaowIcons.login,
                                          size: 18.0,
                                          color: scheme.onPrimary,
                                        ),
                                      const SizedBox(width: 10.0),
                                      Flexible(
                                        child: Text(
                                          auth.busy
                                              ? strings.onboardingGoogleBusy
                                              : strings.onboardingGoogleCta,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: SeaowTypography.pillButton
                                              .copyWith(
                                                color: scheme.onPrimary,
                                              ),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                              if (auth.busy) ...<Widget>[
                                const SizedBox(height: 12.0),
                                TextButton(
                                  onPressed: () {
                                    unawaited(auth.cancelSignIn());
                                  },
                                  child: Text(strings.commonCancel),
                                ),
                              ],
                              const SizedBox(height: 20.0),
                              TextButton.icon(
                                key: const ValueKey<String>(
                                  'desktop_sign_in_pair_toggle',
                                ),
                                onPressed: () {
                                  setState(() {
                                    _showPairInput = !_showPairInput;
                                  });
                                },
                                icon: SeaowIcon(
                                  SeaowIcons.devices,
                                  size: 16.0,
                                  color: scheme.onSurfaceVariant,
                                ),
                                label: Text(
                                  strings.devicesAddDevice,
                                  style: SeaowTypography.trackSubtitle.copyWith(
                                    color: scheme.onSurfaceVariant,
                                  ),
                                ),
                              ),
                              if (_showPairInput) ...<Widget>[
                                const SizedBox(height: 12.0),
                                Container(
                                  padding: const EdgeInsets.all(14.0),
                                  decoration: BoxDecoration(
                                    color: scheme.surfaceContainer,
                                    borderRadius: SeaowShapes.lgRadius,
                                  ),
                                  child: Column(
                                    mainAxisSize: MainAxisSize.min,
                                    children: <Widget>[
                                      Row(
                                        children: <Widget>[
                                          Expanded(
                                            child: TextField(
                                              controller: _pairController,
                                              maxLength: 64,
                                              decoration: InputDecoration(
                                                counterText: '',
                                                isDense: true,
                                                hintText:
                                                    strings.pairInputPlaceholder,
                                              ),
                                              onSubmitted: (_) {
                                                unawaited(_submitPairCode());
                                              },
                                            ),
                                          ),
                                          const SizedBox(width: 10.0),
                                          FilledButton.tonal(
                                            onPressed: social.connectBusy
                                                ? null
                                                : () {
                                                    unawaited(
                                                      _submitPairCode(),
                                                    );
                                                  },
                                            child: Text(strings.pairSubmit),
                                          ),
                                        ],
                                      ),
                                      if (social.connectError != null &&
                                          social.connectError!.isNotEmpty)
                                        Padding(
                                          padding: const EdgeInsets.only(
                                            top: 8.0,
                                          ),
                                          child: Text(
                                            social.connectError!,
                                            style: SeaowTypography.trackSubtitle
                                                .copyWith(color: scheme.error),
                                          ),
                                        ),
                                    ],
                                  ),
                                ),
                              ],
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ],
          ),
        );
      },
    );
  }
}

class _SignInTopBar extends StatelessWidget {
  const _SignInTopBar({
    required this.controller,
    required this.maximized,
    required this.onOpenSettings,
  });

  final AppController controller;
  final bool maximized;
  final VoidCallback onOpenSettings;

  @override
  Widget build(BuildContext context) {
    final strings = controller.strings;
    final scheme = Theme.of(context).colorScheme;
    return SizedBox(
      height: 52.0,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Positioned.fill(
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onPanStart: (_) {
                unawaited(
                  controller.desktopWindow?.startDrag() ?? Future<void>.value(),
                );
              },
              onDoubleTap: () {
                unawaited(
                  controller.desktopWindow?.toggleMaximize() ??
                      Future<void>.value(),
                );
              },
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16.0),
            child: Row(
            children: <Widget>[
              const SeaowEmblem(size: 30.0),
              const Spacer(),
              IconButton(
                tooltip: strings.settingsTitle,
                onPressed: onOpenSettings,
                icon: SeaowIcon(
                  SeaowIcons.settings,
                  size: 18.0,
                  color: scheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(width: 4.0),
              _SignInWindowButton(
                tooltip: DesktopTooltips.minimize(strings),
                glyph: SeaowIcons.minimize,
                onPressed: () {
                  unawaited(
                    controller.desktopWindow?.minimize() ?? Future<void>.value(),
                  );
                },
              ),
              _SignInWindowButton(
                tooltip: DesktopTooltips.maximize(strings, maximized: maximized),
                glyph: maximized ? SeaowIcons.restore : SeaowIcons.maximize,
                onPressed: () {
                  unawaited(
                    controller.desktopWindow?.toggleMaximize() ??
                        Future<void>.value(),
                  );
                },
              ),
              _SignInWindowButton(
                tooltip: DesktopTooltips.close(strings),
                glyph: SeaowIcons.close,
                onPressed: () {
                  unawaited(controller.handleDesktopCloseRequested());
                },
              ),
            ],
          ),
        ),
        ],
      ),
    );
  }
}

class _SignInWindowButton extends StatelessWidget {
  const _SignInWindowButton({
    required this.tooltip,
    required this.glyph,
    required this.onPressed,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return IconButton(
      tooltip: tooltip,
      visualDensity: VisualDensity.compact,
      onPressed: onPressed,
      icon: SeaowIcon(glyph, size: 15.0, color: scheme.onSurfaceVariant),
    );
  }
}
