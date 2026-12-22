import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../models/update_state.dart';
import '../state/app_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_nav_models.dart';

/// Frameless Desktop TopBar with window drag region, history buttons, clean
/// pill search field (no magnifying glass and no keyboard hint), icon-only
/// Listen Together button, mini-player trigger, settings, account chip, and
/// native window controls.
class DesktopTopBar extends StatelessWidget {
  const DesktopTopBar({
    super.key,
    required this.controller,
    required this.searchController,
    required this.searchFocusNode,
    required this.canGoBack,
    required this.canGoForward,
    required this.togetherPopoverOpen,
    required this.actions,
  });

  final AppController controller;
  final TextEditingController searchController;
  final FocusNode searchFocusNode;
  final bool canGoBack;
  final bool canGoForward;
  final bool togetherPopoverOpen;
  final DesktopShellActions actions;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller,
        controller.auth,
        controller.settings,
        controller.social,
        controller.updates,
        searchController,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final auth = controller.auth;
        final togetherActive =
            togetherPopoverOpen || controller.social.togetherSession != null;
        final updateReady =
            controller.updates.state.stage == UpdateStage.ready;
        final maximized = controller.isWindowMaximized;
        final hasQuery = searchController.text.isNotEmpty;
        final displayName = compactAccountName(
          auth.snapshot.fullName,
          fallback: strings.accountFallbackName,
        );

        return SizedBox(
          key: const ValueKey<String>('desktop_top_bar'),
          height: 56.0,
          child: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              Positioned.fill(
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onPanStart: (_) {
                    unawaited(
                      controller.desktopWindow?.startDrag() ??
                          Future<void>.value(),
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
              LayoutBuilder(
                builder: (BuildContext context, BoxConstraints barBox) {
                  final barWidth = barBox.maxWidth;
                  final showAccountName =
                      barWidth >= (updateReady ? 840.0 : 720.0);
                  final compactBar = barWidth < 680.0;
                  final updateIconOnly = barWidth < 520.0;

                  final accountChip = Material(
                    color: Colors.transparent,
                    shape: SeaowShapes.pillShape,
                    clipBehavior: Clip.antiAlias,
                    child: InkWell(
                      key: const ValueKey<String>('desktop_account_btn'),
                      onTap: () =>
                          actions.onOpenSettings(DesktopSettingsTab.account),
                      customBorder: SeaowShapes.pillShape,
                      child: Padding(
                        padding: showAccountName
                            ? const EdgeInsets.fromLTRB(4.0, 4.0, 10.0, 4.0)
                            : const EdgeInsets.all(4.0),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: <Widget>[
                            _AccountAvatar(
                              avatarUrl: auth.snapshot.avatarUrl,
                              initials: auth.initials,
                              bridge: controller.bridge,
                            ),
                            if (showAccountName) ...<Widget>[
                              const SizedBox(width: 8.0),
                              ConstrainedBox(
                                constraints: const BoxConstraints(
                                  maxWidth: 112.0,
                                ),
                                child: Text(
                                  displayName,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.trackSubtitle.copyWith(
                                    fontWeight: FontWeight.w600,
                                    color: scheme.onSurface,
                                  ),
                                ),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                  );

                  return Padding(
                    padding: EdgeInsets.fromLTRB(
                      compactBar ? 10.0 : 16.0,
                      0.0,
                      compactBar ? 8.0 : 12.0,
                      0.0,
                    ),
                    child: Row(
                      children: <Widget>[
                        _TopBarCircleButton(
                          key: const ValueKey<String>('desktop_nav_back_btn'),
                          tooltip: DesktopTooltips.back(strings),
                          glyph: SeaowIcons.chevronLeft,
                          enabled: canGoBack,
                          onPressed: canGoBack ? actions.onGoBack : null,
                        ),
                        const SizedBox(width: 4.0),
                        _TopBarCircleButton(
                          key: const ValueKey<String>(
                            'desktop_nav_forward_btn',
                          ),
                          tooltip: DesktopTooltips.forward(strings),
                          glyph: SeaowIcons.chevronRight,
                          enabled: canGoForward,
                          onPressed: canGoForward ? actions.onGoForward : null,
                        ),
                        SizedBox(width: compactBar ? 8.0 : 12.0),
                        Expanded(
                          child: Center(
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(
                                maxWidth: 360.0,
                              ),
                              child: Container(
                                height: 38.0,
                                decoration: BoxDecoration(
                                  color: ext.desktopSearchBg,
                                  borderRadius: SeaowShapes.fullRadius,
                                ),
                                padding: EdgeInsets.symmetric(
                                  horizontal: compactBar ? 12.0 : 16.0,
                                ),
                                alignment: Alignment.center,
                                child: Row(
                                  children: <Widget>[
                                    Expanded(
                                      child: TextField(
                                        key: const ValueKey<String>(
                                          'desktop_search_input',
                                        ),
                                        controller: searchController,
                                        focusNode: searchFocusNode,
                                        style: SeaowTypography.body.copyWith(
                                          fontSize: 13.5,
                                          color: scheme.onSurface,
                                        ),
                                        cursorColor: scheme.primary,
                                        decoration: InputDecoration(
                                          isCollapsed: true,
                                          border: InputBorder.none,
                                          enabledBorder: InputBorder.none,
                                          focusedBorder: InputBorder.none,
                                          filled: false,
                                          contentPadding: EdgeInsets.zero,
                                          hintText: strings.searchPlaceholder,
                                          hintStyle: SeaowTypography.body
                                              .copyWith(
                                                fontSize: 13.5,
                                                color: scheme.onSurfaceVariant,
                                              ),
                                        ),
                                        onChanged: actions.onSearchChanged,
                                        onSubmitted: actions.onSearchSubmitted,
                                      ),
                                    ),
                                    if (hasQuery)
                                      IconButton(
                                        key: const ValueKey<String>(
                                          'desktop_search_clear_btn',
                                        ),
                                        tooltip: DesktopTooltips.clearSearch(
                                          strings,
                                        ),
                                        padding: EdgeInsets.zero,
                                        constraints:
                                            const BoxConstraints.tightFor(
                                              width: 24.0,
                                              height: 24.0,
                                            ),
                                        onPressed: actions.onClearSearch,
                                        icon: SeaowIcon(
                                          SeaowIcons.close,
                                          size: 14.0,
                                          color: scheme.onSurfaceVariant,
                                        ),
                                      ),
                                  ],
                                ),
                              ),
                            ),
                          ),
                        ),
                        SizedBox(width: compactBar ? 8.0 : 12.0),
                        if (updateReady) ...<Widget>[
                          if (updateIconOnly)
                            Tooltip(
                              message: strings.aboutUpdateCta,
                              child: Material(
                                color: scheme.primary,
                                shape: SeaowShapes.circleShape,
                                clipBehavior: Clip.antiAlias,
                                child: InkWell(
                                  key: const ValueKey<String>(
                                    'desktop_update_pill_btn',
                                  ),
                                  onTap: () {
                                    unawaited(
                                      controller.updates.startOrInstallUpdate(),
                                    );
                                  },
                                  customBorder: SeaowShapes.circleShape,
                                  child: SizedBox(
                                    width: 32.0,
                                    height: 32.0,
                                    child: Center(
                                      child: SeaowIcon(
                                        SeaowIcons.download,
                                        size: 16.0,
                                        color: scheme.onPrimary,
                                      ),
                                    ),
                                  ),
                                ),
                              ),
                            )
                          else
                            ConstrainedBox(
                              constraints: BoxConstraints(
                                maxWidth: compactBar ? 112.0 : 180.0,
                                minHeight: 32.0,
                              ),
                              child: FilledButton(
                                key: const ValueKey<String>(
                                  'desktop_update_pill_btn',
                                ),
                                onPressed: () {
                                  unawaited(
                                    controller.updates.startOrInstallUpdate(),
                                  );
                                },
                                style: FilledButton.styleFrom(
                                  padding: EdgeInsets.symmetric(
                                    horizontal: compactBar ? 10.0 : 14.0,
                                  ),
                                  minimumSize: const Size(0.0, 32.0),
                                  tapTargetSize:
                                      MaterialTapTargetSize.shrinkWrap,
                                  shape: SeaowShapes.pillShape,
                                ),
                                child: Text(
                                  strings.aboutUpdateCta,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: SeaowTypography.pillButton.copyWith(
                                    fontSize: 12.5,
                                    color: scheme.onPrimary,
                                  ),
                                ),
                              ),
                            ),
                          const SizedBox(width: 6.0),
                        ],
                        Tooltip(
                          message: strings.listenTogether,
                          child: Material(
                            color: togetherActive
                                ? scheme.secondaryContainer
                                : Colors.transparent,
                            shape: SeaowShapes.circleShape,
                            clipBehavior: Clip.antiAlias,
                            child: InkWell(
                              key: const ValueKey<String>(
                                'desktop_together_btn',
                              ),
                              onTap: actions.onToggleTogetherPopover,
                              customBorder: SeaowShapes.circleShape,
                              child: SizedBox(
                                width: 34.0,
                                height: 34.0,
                                child: Center(
                                  child: SeaowIcon(
                                    SeaowIcons.listenTogether,
                                    size: 18.0,
                                    color: togetherActive
                                        ? scheme.primary
                                        : scheme.onSurfaceVariant,
                                    semanticLabel: strings.listenTogether,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 2.0),
                        _TopBarCircleButton(
                          key: const ValueKey<String>(
                            'desktop_mini_toggle_btn',
                          ),
                          tooltip: strings.sysMiniPlayer,
                          glyph: SeaowIcons.miniPlayer,
                          onPressed: () {
                            unawaited(controller.toggleMiniMode(enabled: true));
                          },
                        ),
                        const SizedBox(width: 2.0),
                        _TopBarCircleButton(
                          key: const ValueKey<String>('desktop_settings_btn'),
                          tooltip: strings.settingsTitle,
                          glyph: SeaowIcons.settings,
                          onPressed: () => actions.onOpenSettings(
                            DesktopSettingsTab.appearance,
                          ),
                        ),
                        SizedBox(width: compactBar ? 4.0 : 6.0),
                        if (showAccountName)
                          accountChip
                        else
                          Tooltip(message: displayName, child: accountChip),
                        Container(
                          width: 1.0,
                          height: 18.0,
                          margin: EdgeInsets.symmetric(
                            horizontal: compactBar ? 4.0 : 8.0,
                          ),
                          color: ext.borderHairline,
                        ),
                        _WindowControlButton(
                          key: const ValueKey<String>('desktop_win_min_btn'),
                          tooltip: DesktopTooltips.minimize(strings),
                          glyph: SeaowIcons.minimize,
                          onPressed: () {
                            unawaited(
                              controller.desktopWindow?.minimize() ??
                                  Future<void>.value(),
                            );
                          },
                        ),
                        _WindowControlButton(
                          key: const ValueKey<String>('desktop_win_max_btn'),
                          tooltip: DesktopTooltips.maximize(
                            strings,
                            maximized: maximized,
                          ),
                          glyph: maximized
                              ? SeaowIcons.restore
                              : SeaowIcons.maximize,
                          onPressed: () {
                            unawaited(
                              controller.desktopWindow?.toggleMaximize() ??
                                  Future<void>.value(),
                            );
                          },
                        ),
                        _WindowControlButton(
                          key: const ValueKey<String>('desktop_win_close_btn'),
                          tooltip: DesktopTooltips.close(strings),
                          glyph: SeaowIcons.close,
                          onPressed: () {
                            unawaited(controller.handleDesktopCloseRequested());
                          },
                        ),
                      ],
                    ),
                  );
                },
              ),
            ],
          ),
        );
      },
    );
  }
}

class _AccountAvatar extends StatelessWidget {
  const _AccountAvatar({
    required this.avatarUrl,
    required this.initials,
    required this.bridge,
  });

  final String? avatarUrl;
  final String initials;
  final SeaowCoreBridge bridge;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    if (avatarUrl != null && avatarUrl!.trim().isNotEmpty) {
      return SeaowArtwork(
        coverUrl: avatarUrl,
        bridge: bridge,
        size: 30.0,
        targetPixels: 256,
        circular: true,
        showFallbackGlyph: false,
      );
    }
    return Container(
      width: 30.0,
      height: 30.0,
      decoration: BoxDecoration(
        color: scheme.primaryContainer,
        shape: BoxShape.circle,
      ),
      alignment: Alignment.center,
      child: Text(
        initials.isEmpty ? '?' : initials,
        style: SeaowTypography.pillTabLabel.copyWith(
          fontSize: 11.5,
          fontWeight: FontWeight.w700,
          color: scheme.onPrimaryContainer,
        ),
      ),
    );
  }
}

class _TopBarCircleButton extends StatelessWidget {
  const _TopBarCircleButton({
    super.key,
    required this.tooltip,
    required this.glyph,
    required this.onPressed,
    this.enabled = true,
  });

  final String tooltip;
  final SeaowIconGlyph glyph;
  final VoidCallback? onPressed;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = enabled
        ? scheme.onSurfaceVariant
        : scheme.onSurfaceVariant.withValues(alpha: 0.34);
    return Tooltip(
      message: tooltip,
      child: Material(
        color: Colors.transparent,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: enabled ? onPressed : null,
          customBorder: SeaowShapes.circleShape,
          child: SizedBox(
            width: 34.0,
            height: 34.0,
            child: Center(
              child: SeaowIcon(glyph, size: 17.0, color: color),
            ),
          ),
        ),
      ),
    );
  }
}

class _WindowControlButton extends StatelessWidget {
  const _WindowControlButton({
    super.key,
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
    return Tooltip(
      message: tooltip,
      child: Material(
        color: Colors.transparent,
        shape: SeaowShapes.circleShape,
        clipBehavior: Clip.antiAlias,
        child: InkWell(
          onTap: onPressed,
          customBorder: SeaowShapes.circleShape,
          child: SizedBox(
            width: 32.0,
            height: 32.0,
            child: Center(
              child: SeaowIcon(
                glyph,
                size: 14.0,
                color: scheme.onSurfaceVariant,
              ),
            ),
          ),
        ),
      ),
    );
  }
}
