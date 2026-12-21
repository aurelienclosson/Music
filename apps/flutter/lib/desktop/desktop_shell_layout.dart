import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../theme/seaow_colors.dart';
import 'desktop_mini_player.dart';
import 'desktop_nav_models.dart';
import 'desktop_player_bar.dart';
import 'desktop_popovers.dart';
import 'desktop_right_dock.dart';
import 'desktop_settings_modal.dart';
import 'desktop_shell_shortcuts.dart';
import 'desktop_sidebar.dart';
import 'desktop_top_bar.dart';

/// Main Desktop window layout hoisting [DesktopTopBar] across the full content
/// width, clamping sidebar width on narrow windows, switching [DesktopRightDock]
/// cleanly between side-by-side and overlay drawer modes, and preserving the
/// exact floating [DesktopPlayerBar] geometry.
class DesktopShellMainScaffold extends StatelessWidget {
  const DesktopShellMainScaffold({
    super.key,
    required this.controller,
    required this.searchController,
    required this.searchFocusNode,
    required this.sidebarWidth,
    required this.sidebarCollapsed,
    required this.currentEntry,
    required this.canGoBack,
    required this.canGoForward,
    required this.togetherPopoverOpen,
    required this.devicesPopoverOpen,
    required this.settingsOpen,
    required this.settingsTab,
    required this.actions,
    required this.onToggleSidebarCollapse,
    required this.onSidebarDrag,
    required this.onSidebarDragEnd,
    required this.onCloseTogetherPopover,
    required this.onCloseDevicesPopover,
    required this.onSelectSettingsTab,
    required this.onCloseSettings,
    this.currentHourOverride,
  });

  final AppController controller;
  final TextEditingController searchController;
  final FocusNode searchFocusNode;
  final double sidebarWidth;
  final bool sidebarCollapsed;
  final DesktopNavEntry currentEntry;
  final bool canGoBack;
  final bool canGoForward;
  final bool togetherPopoverOpen;
  final bool devicesPopoverOpen;
  final bool settingsOpen;
  final DesktopSettingsTab settingsTab;
  final DesktopShellActions actions;
  final VoidCallback onToggleSidebarCollapse;
  final GestureDragUpdateCallback onSidebarDrag;
  final GestureDragEndCallback onSidebarDragEnd;
  final VoidCallback onCloseTogetherPopover;
  final VoidCallback onCloseDevicesPopover;
  final ValueChanged<DesktopSettingsTab> onSelectSettingsTab;
  final VoidCallback onCloseSettings;
  final int? currentHourOverride;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final isDark = Theme.of(context).brightness == Brightness.dark;

    return LayoutBuilder(
      builder: (BuildContext context, BoxConstraints constraints) {
        if (constraints.maxWidth < 520.0 || constraints.maxHeight < 240.0) {
          return KeyedSubtree(
            key: const ValueKey<String>('desktop_shell_root'),
            child: DesktopMiniPlayer(controller: controller),
          );
        }

        final effectiveSidebarWidth = sidebarCollapsed
            ? 68.0
            : sidebarWidth
                  .clamp(188.0, math.max(188.0, constraints.maxWidth * 0.34))
                  .toDouble();
        final bodyWidth = math.max(
          0.0,
          constraints.maxWidth - effectiveSidebarWidth - 5.0,
        );
        final rightDockOpen = controller.player.state.rightDockOpen;
        final dockSideBySide =
            constraints.maxWidth >= kDesktopRightDockSideBySideWindowMinWidth &&
            bodyWidth >= kDesktopRightDockSideBySideBodyMinWidth;

        final routeAnimKey = ValueKey<String>(
          'desktop_route_${currentEntry.section.name}_${currentEntry.targetId ?? ''}',
        );
        final mainContent = TweenAnimationBuilder<double>(
          key: routeAnimKey,
          tween: Tween<double>(begin: 0.0, end: 1.0),
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeOutCubic,
          builder: (BuildContext ctx, double t, Widget? built) {
            return Opacity(
              opacity: t.clamp(0.0, 1.0),
              child: FractionalTranslation(
                translation: Offset(0.0, 0.012 * (1.0 - t)),
                child: built,
              ),
            );
          },
          child: buildDesktopMainContent(
            controller: controller,
            entry: currentEntry,
            actions: actions,
            currentHourOverride: currentHourOverride,
          ),
        );

        final Widget bodyRegion;
        if (dockSideBySide) {
          bodyRegion = Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Expanded(child: mainContent),
              if (rightDockOpen)
                DesktopRightDock(controller: controller, actions: actions),
            ],
          );
        } else {
          final overlayWidth = math.min(340.0, bodyWidth);
          bodyRegion = Stack(
            fit: StackFit.expand,
            children: <Widget>[
              mainContent,
              if (rightDockOpen) ...<Widget>[
                Positioned.fill(
                  child: GestureDetector(
                    key: const ValueKey<String>('desktop_right_dock_scrim'),
                    behavior: HitTestBehavior.opaque,
                    onTap: () => controller.player.setRightDockOpen(false),
                    child: ColoredBox(
                      color: Color.fromARGB(
                        isDark ? 92 : 46,
                        0x10,
                        0x0D,
                        0x0B,
                      ),
                    ),
                  ),
                ),
                Positioned(
                  top: 0.0,
                  bottom: 0.0,
                  right: 0.0,
                  width: overlayWidth,
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      boxShadow: <BoxShadow>[
                        BoxShadow(
                          color: isDark
                              ? const Color(0x66000000)
                              : const Color(0x26211A16),
                          blurRadius: 24.0,
                          offset: const Offset(-6.0, 0.0),
                        ),
                      ],
                    ),
                    child: DesktopRightDock(
                      controller: controller,
                      actions: actions,
                      width: overlayWidth,
                    ),
                  ),
                ),
              ],
            ],
          );
        }

        return Scaffold(
          key: const ValueKey<String>('desktop_shell_root'),
          backgroundColor: scheme.surface,
          body: Stack(
            fit: StackFit.expand,
            children: <Widget>[
              Column(
                children: <Widget>[
                  Expanded(
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: <Widget>[
                        DesktopSidebar(
                          controller: controller,
                          width: effectiveSidebarWidth,
                          collapsed: sidebarCollapsed,
                          currentEntry: currentEntry,
                          onToggleCollapse: onToggleSidebarCollapse,
                          actions: actions,
                        ),
                        MouseRegion(
                          cursor: SystemMouseCursors.resizeColumn,
                          child: GestureDetector(
                            key: const ValueKey<String>(
                              'desktop_sidebar_resize_rail',
                            ),
                            behavior: HitTestBehavior.translucent,
                            onHorizontalDragUpdate: onSidebarDrag,
                            onHorizontalDragEnd: onSidebarDragEnd,
                            child: SizedBox(
                              width: 5.0,
                              child: Center(
                                child: Container(
                                  width: 1.0,
                                  color: ext.borderHairline,
                                ),
                              ),
                            ),
                          ),
                        ),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: <Widget>[
                              DesktopTopBar(
                                controller: controller,
                                searchController: searchController,
                                searchFocusNode: searchFocusNode,
                                canGoBack: canGoBack,
                                canGoForward: canGoForward,
                                togetherPopoverOpen: togetherPopoverOpen,
                                actions: actions,
                              ),
                              Expanded(child: bodyRegion),
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                  ColoredBox(
                    color: scheme.surface,
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(
                        12.0,
                        6.0,
                        12.0,
                        12.0,
                      ),
                      child: SizedBox(
                        height: 84.0,
                        child: DesktopPlayerBar(
                          controller: controller,
                          actions: actions,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              if (togetherPopoverOpen) ...<Widget>[
                Positioned.fill(
                  child: GestureDetector(
                    behavior: HitTestBehavior.translucent,
                    onTap: onCloseTogetherPopover,
                  ),
                ),
                Positioned(
                  top: 58.0,
                  right: constraints.maxWidth < 960.0 ? 108.0 : 170.0,
                  child: DesktopTogetherPopover(
                    controller: controller,
                    onClose: onCloseTogetherPopover,
                  ),
                ),
              ],
              if (devicesPopoverOpen) ...<Widget>[
                Positioned.fill(
                  child: GestureDetector(
                    behavior: HitTestBehavior.translucent,
                    onTap: onCloseDevicesPopover,
                  ),
                ),
                Positioned(
                  bottom: 104.0,
                  right: 28.0,
                  child: DesktopDevicesPopover(
                    controller: controller,
                    onOpenAccountSettings: () =>
                        actions.onOpenSettings(DesktopSettingsTab.account),
                    onClose: onCloseDevicesPopover,
                  ),
                ),
              ],
              if (settingsOpen)
                DesktopSettingsModal(
                  controller: controller,
                  activeTab: settingsTab,
                  onSelectTab: onSelectSettingsTab,
                  onClose: onCloseSettings,
                ),
            ],
          ),
        );
      },
    );
  }
}
