import 'package:material_ui/material_ui.dart';

import '../state/app_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_icons.dart';
import 'desktop_nav_models.dart';
import 'desktop_settings_panes.dart';

/// Centered `780×540` Material 3 Desktop Settings overlay rendered inside the
/// shell stack so active theme overrides and Escape dismissal apply cleanly.
class DesktopSettingsModal extends StatelessWidget {
  const DesktopSettingsModal({
    super.key,
    required this.controller,
    required this.activeTab,
    required this.onSelectTab,
    required this.onClose,
  });

  final AppController controller;
  final DesktopSettingsTab activeTab;
  final ValueChanged<DesktopSettingsTab> onSelectTab;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller.settings,
        controller.auth,
        controller.library,
        controller.social,
        controller.updates,
      ]),
      builder: (BuildContext context, Widget? child) {
        final strings = controller.strings;
        final scheme = Theme.of(context).colorScheme;
        final ext = context.seaowColors;
        final isDark = Theme.of(context).brightness == Brightness.dark;

        final navItems = <(DesktopSettingsTab, String)>[
          (DesktopSettingsTab.appearance, strings.secAppearance),
          (DesktopSettingsTab.sound, strings.secSound),
          (DesktopSettingsTab.account, strings.secAccount),
          (DesktopSettingsTab.application, strings.secApp),
          (DesktopSettingsTab.downloads, strings.secDownloads),
          (DesktopSettingsTab.about, strings.secAbout),
        ];

        return Stack(
          fit: StackFit.expand,
          children: <Widget>[
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: onClose,
              child: ColoredBox(
                color: isDark
                    ? const Color(0x99100D0B)
                    : const Color(0x2E211A16),
              ),
            ),
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(
                  maxWidth: 860.0,
                  maxHeight: 640.0,
                ),
                child: Padding(
                  padding: const EdgeInsets.all(20.0),
                  child: DecoratedBox(
                    key: const ValueKey<String>('desktop_settings_modal'),
                    decoration: BoxDecoration(
                      color: scheme.surface,
                      borderRadius: SeaowShapes.xlRadius,
                      border: Border.all(color: ext.borderHairline),
                      boxShadow: <BoxShadow>[
                        BoxShadow(
                          color: isDark
                              ? const Color(0x66000000)
                              : const Color(0x1E211A16),
                          blurRadius: 32.0,
                          offset: const Offset(0.0, 12.0),
                        ),
                      ],
                    ),
                    child: ClipRRect(
                      borderRadius: SeaowShapes.xlRadius,
                      clipBehavior: Clip.antiAlias,
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: <Widget>[
                          Container(
                            width: 192.0,
                            decoration: BoxDecoration(
                              color: scheme.surfaceContainerLow,
                              border: Border(
                                right: BorderSide(color: ext.borderHairline),
                              ),
                            ),
                            padding: const EdgeInsets.fromLTRB(
                              14.0,
                              20.0,
                              14.0,
                              16.0,
                            ),
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: <Widget>[
                                Padding(
                                  padding: const EdgeInsets.only(
                                    left: 8.0,
                                    bottom: 16.0,
                                  ),
                                  child: Text(
                                    strings.settingsTitle,
                                    style: SeaowTypography.screenTitle.copyWith(
                                      fontSize: 20.0,
                                      color: scheme.onSurface,
                                    ),
                                  ),
                                ),
                                Expanded(
                                  child: ListView.separated(
                                    itemCount: navItems.length,
                                    separatorBuilder: (_, _) =>
                                        const SizedBox(height: 4.0),
                                    itemBuilder: (
                                      BuildContext context,
                                      int index,
                                    ) {
                                      final item = navItems[index];
                                      final selected = activeTab == item.$1;
                                      return Material(
                                        key: ValueKey<String>(
                                          'desktop_settings_tab_${item.$1.name}',
                                        ),
                                        color: selected
                                            ? scheme.secondaryContainer
                                            : Colors.transparent,
                                        shape: SeaowShapes.pillShape,
                                        clipBehavior: Clip.antiAlias,
                                        child: InkWell(
                                          onTap: () => onSelectTab(item.$1),
                                          customBorder: SeaowShapes.pillShape,
                                          child: Padding(
                                            padding: const EdgeInsets.symmetric(
                                              horizontal: 14.0,
                                              vertical: 10.0,
                                            ),
                                            child: Text(
                                              item.$2,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: SeaowTypography.pillButton
                                                  .copyWith(
                                                    fontSize: 13.5,
                                                    fontWeight: selected
                                                        ? FontWeight.w600
                                                        : FontWeight.w500,
                                                    color: selected
                                                        ? scheme
                                                              .onSecondaryContainer
                                                        : scheme
                                                              .onSurfaceVariant,
                                                  ),
                                            ),
                                          ),
                                        ),
                                      );
                                    },
                                  ),
                                ),
                              ],
                            ),
                          ),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: <Widget>[
                                Padding(
                                  padding: const EdgeInsets.fromLTRB(
                                    24.0,
                                    14.0,
                                    14.0,
                                    4.0,
                                  ),
                                  child: Row(
                                    children: <Widget>[
                                      Expanded(
                                        child: Text(
                                          _paneHeading(activeTab),
                                          style: SeaowTypography.sectionTitle
                                              .copyWith(
                                                color: scheme.onSurface,
                                              ),
                                        ),
                                      ),
                                      IconButton(
                                        key: const ValueKey<String>(
                                          'desktop_settings_close_btn',
                                        ),
                                        tooltip: DesktopTooltips.close(strings),
                                        onPressed: onClose,
                                        icon: SeaowIcon(
                                          SeaowIcons.close,
                                          size: 16.0,
                                          color: scheme.onSurfaceVariant,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                                Expanded(
                                  child: SingleChildScrollView(
                                    key: ValueKey<String>(
                                      'desktop_settings_pane_${activeTab.name}',
                                    ),
                                    padding: const EdgeInsets.fromLTRB(
                                      24.0,
                                      8.0,
                                      24.0,
                                      24.0,
                                    ),
                                    child: DesktopSettingsPaneContent(
                                      controller: controller,
                                      tab: activeTab,
                                      onCloseSettings: onClose,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        );
      },
    );
  }

  String _paneHeading(DesktopSettingsTab tab) {
    switch (tab) {
      case DesktopSettingsTab.appearance:
        return controller.strings.secAppearance;
      case DesktopSettingsTab.sound:
        return controller.strings.secSound;
      case DesktopSettingsTab.account:
        return controller.strings.secAccount;
      case DesktopSettingsTab.application:
        return controller.strings.secApp;
      case DesktopSettingsTab.downloads:
        return controller.strings.secDownloads;
      case DesktopSettingsTab.about:
        return controller.strings.secAbout;
    }
  }
}
