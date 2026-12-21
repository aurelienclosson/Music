import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';

/// Minimalist mobile onboarding screen with warm top ambient glow,
/// 72dp rounded waveform emblem, localized headline/subtitle, and a single
/// rounded Google Sign-In action.
class MobileSignInScreen extends StatelessWidget {
  const MobileSignInScreen({
    super.key,
    required this.strings,
    required this.busy,
    required this.onStartSignIn,
    this.errorMessage,
  });

  final SeaowStrings strings;
  final bool busy;
  final String? errorMessage;
  final VoidCallback onStartSignIn;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final cleanError = sanitizeNullableDisplayText(errorMessage)?.trim();

    return ColoredBox(
      key: const ValueKey<String>('mobile_sign_in_screen'),
      color: scheme.surface,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Positioned.fill(
            child: IgnorePointer(
              child: CustomPaint(
                painter: _SignInRadialGlowPainter(
                  glowColor: scheme.primary.withValues(alpha: 0.18),
                ),
              ),
            ),
          ),
          SafeArea(
            child: Center(
              child: SingleChildScrollView(
                padding: const EdgeInsets.symmetric(
                  horizontal: 28.0,
                  vertical: 24.0,
                ),
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 420.0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.center,
                    children: <Widget>[
                      Container(
                        key: const ValueKey<String>('mobile_signin_emblem'),
                        width: 72.0,
                        height: 72.0,
                        decoration: BoxDecoration(
                          color: scheme.primary.withValues(alpha: 0.14),
                          borderRadius: SeaowShapes.dockRadius,
                          border: Border.all(
                            color: scheme.primary.withValues(alpha: 0.28),
                            width: 1.0,
                          ),
                        ),
                        child: const Center(
                          child: SeaowEmblem(
                            size: 46.0,
                            showCircularBackdrop: false,
                          ),
                        ),
                      ),
                      const SizedBox(height: 24.0),
                      Text(
                        strings.onboardingTitle,
                        textAlign: TextAlign.center,
                        style: const TextStyle(
                          fontFamily: SeaowTypography.fontFamily,
                          fontSize: 30.0,
                          height: 36.0 / 30.0,
                          fontWeight: FontWeight.w700,
                          letterSpacing: -0.90,
                        ).copyWith(color: scheme.onSurface),
                      ),
                      const SizedBox(height: 10.0),
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 356.0),
                        child: Text(
                          strings.onboardingSubtitle,
                          textAlign: TextAlign.center,
                          maxLines: 3,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.body.copyWith(
                            fontSize: 15.0,
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ),
                      if (cleanError != null &&
                          cleanError.isNotEmpty) ...<Widget>[
                        const SizedBox(height: 20.0),
                        ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 356.0),
                          child: Container(
                            key: const ValueKey<String>(
                              'mobile_signin_error_banner',
                            ),
                            width: double.infinity,
                            padding: const EdgeInsets.symmetric(
                              horizontal: 16.0,
                              vertical: 10.0,
                            ),
                            decoration: BoxDecoration(
                              color: scheme.errorContainer.withValues(
                                alpha: 0.85,
                              ),
                              borderRadius: BorderRadius.circular(14.0),
                              border: Border.all(
                                color: scheme.error.withValues(alpha: 0.32),
                                width: 1.0,
                              ),
                            ),
                            child: Text(
                              cleanError,
                              textAlign: TextAlign.center,
                              style: SeaowTypography.trackSubtitle.copyWith(
                                color: scheme.onErrorContainer,
                              ),
                            ),
                          ),
                        ),
                      ],
                      const SizedBox(height: 32.0),
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 300.0),
                        child: SizedBox(
                          width: double.infinity,
                          height: 52.0,
                          child: FilledButton(
                            key: const ValueKey<String>(
                              'mobile_signin_google_cta',
                            ),
                            onPressed: busy ? null : onStartSignIn,
                            style: FilledButton.styleFrom(
                              shape: SeaowShapes.pillShape,
                              backgroundColor: scheme.primary,
                              foregroundColor: scheme.onPrimary,
                              disabledBackgroundColor: scheme.primary
                                  .withValues(alpha: 0.72),
                              disabledForegroundColor: scheme.onPrimary,
                              padding: const EdgeInsets.symmetric(
                                horizontal: 24.0,
                                vertical: 12.0,
                              ),
                            ),
                            child: busy
                                ? Row(
                                    mainAxisSize: MainAxisSize.min,
                                    mainAxisAlignment: MainAxisAlignment.center,
                                    children: <Widget>[
                                      SizedBox(
                                        width: 18.0,
                                        height: 18.0,
                                        child: CircularProgressIndicator(
                                          strokeWidth: 2.2,
                                          color: scheme.onPrimary,
                                        ),
                                      ),
                                      const SizedBox(width: 10.0),
                                      Flexible(
                                        child: Text(
                                          strings.onboardingGoogleBusy,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: SeaowTypography.pillButton
                                              .copyWith(
                                                fontWeight: FontWeight.w700,
                                                color: scheme.onPrimary,
                                              ),
                                        ),
                                      ),
                                    ],
                                  )
                                : Row(
                                    mainAxisSize: MainAxisSize.min,
                                    mainAxisAlignment: MainAxisAlignment.center,
                                    children: <Widget>[
                                      SeaowIcon(
                                        SeaowIcons.login,
                                        size: 18.0,
                                        color: scheme.onPrimary,
                                      ),
                                      const SizedBox(width: 10.0),
                                      Flexible(
                                        child: Text(
                                          strings.onboardingGoogleCta,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: SeaowTypography.pillButton
                                              .copyWith(
                                                fontWeight: FontWeight.w700,
                                                color: scheme.onPrimary,
                                              ),
                                        ),
                                      ),
                                    ],
                                  ),
                          ),
                        ),
                      ),
                    ],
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

class _SignInRadialGlowPainter extends CustomPainter {
  const _SignInRadialGlowPainter({required this.glowColor});

  final Color glowColor;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width * 0.5, -size.height * 0.04);
    final radius = math.max(1.0, size.width * 0.92);
    final paint = Paint()
      ..shader = RadialGradient(
        colors: <Color>[glowColor, glowColor.withValues(alpha: 0.0)],
      ).createShader(Rect.fromCircle(center: center, radius: radius));
    canvas.drawRect(Offset.zero & size, paint);
  }

  @override
  bool shouldRepaint(covariant _SignInRadialGlowPainter oldDelegate) {
    return oldDelegate.glowColor != glowColor;
  }
}
