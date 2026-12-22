import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/player_controller.dart';
import '../state/settings_controller.dart';
import '../theme/seaow_theme.dart';
import 'desktop_mini_player.dart';
import 'desktop_nav_models.dart';
import 'desktop_popovers.dart';
import 'desktop_qa_harness.dart';
import 'desktop_sanctuary_view.dart';
import 'desktop_settings_modal.dart';
import 'desktop_shell_layout.dart';
import 'desktop_shell_shortcuts.dart';
import 'desktop_sign_in_view.dart';

/// Canonical Desktop shell entry required by `apps/flutter/lib/main.dart`.
Widget buildDesktopShell(AppController controller) {
  return DesktopShell(controller: controller);
}

/// Complete Desktop shell managing navigation history, resizable sidebar,
/// debounced live search, global keyboard shortcuts, opt-in QA launch harness,
/// and routing across Sign-In, Mini-Player, Sanctuary, and Main Desktop views.
class DesktopShell extends StatefulWidget {
  const DesktopShell({
    super.key,
    required this.controller,
    this.initialEntry,
    this.initialSettingsTab,
    this.enableQaEnvHook = true,
    this.currentHourOverride,
  });

  final AppController controller;
  final DesktopNavEntry? initialEntry;
  final DesktopSettingsTab? initialSettingsTab;
  final bool enableQaEnvHook;
  final int? currentHourOverride;

  @override
  State<DesktopShell> createState() => _DesktopShellState();
}

class _DesktopShellState extends State<DesktopShell> {
  static const Duration _liveSearchDebounce = Duration(milliseconds: 420);

  final TextEditingController _searchController = TextEditingController();
  final FocusNode _searchFocusNode = FocusNode();
  Timer? _searchDebounceTimer;

  final List<DesktopNavEntry> _history = <DesktopNavEntry>[
    const DesktopNavEntry(section: DesktopSection.home),
  ];
  int _historyIndex = 0;

  double _sidebarWidth = 220.0;
  bool _sidebarCollapsed = false;
  double _expandedSidebarWidth = 220.0;
  bool _sidebarHydrated = false;
  bool _userAdjustedSidebar = false;

  bool _settingsOpen = false;
  DesktopSettingsTab _settingsTab = DesktopSettingsTab.appearance;
  bool _togetherPopoverOpen = false;
  bool _devicesPopoverOpen = false;

  AppController? _qaController;
  bool _qaLoading = false;

  AppController get _activeController => _qaController ?? widget.controller;

  DesktopNavEntry get _currentEntry => _history[_historyIndex];
  bool get _canGoBack => _historyIndex > 0;
  bool get _canGoForward => _historyIndex + 1 < _history.length;

  @override
  void initState() {
    super.initState();
    _applySidebarWidthFromSettings(widget.controller.settings);
    widget.controller.settings.addListener(_onSettingsHydrated);

    if (widget.initialEntry != null) {
      _history
        ..clear()
        ..add(widget.initialEntry!);
      _historyIndex = 0;
      if (widget.initialEntry!.section == DesktopSection.search) {
        final q = widget.initialEntry!.searchQuery ?? '';
        _searchController.value = TextEditingValue(
          text: q,
          selection: TextSelection.collapsed(offset: q.length),
        );
      }
    }
    if (widget.initialSettingsTab != null) {
      _settingsOpen = true;
      _settingsTab = widget.initialSettingsTab!;
    }

    HardwareKeyboard.instance.addHandler(_handleGlobalKeyEvent);

    if (widget.enableQaEnvHook) {
      final qaConfig = DesktopQaConfig.fromEnvironment();
      if (qaConfig.isActive) {
        _qaLoading = true;
        unawaited(_bootQaController(qaConfig));
      }
    }
  }

  @override
  void didUpdateWidget(covariant DesktopShell oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller.settings != widget.controller.settings) {
      oldWidget.controller.settings.removeListener(_onSettingsHydrated);
      _sidebarHydrated = false;
      if (!_userAdjustedSidebar) {
        _applySidebarWidthFromSettings(widget.controller.settings);
      }
      widget.controller.settings.addListener(_onSettingsHydrated);
    }
  }

  void _applySidebarWidthFromSettings(SettingsController settings) {
    final savedWidth = settings.settings.sidebarWidth.toDouble();
    if (savedWidth <= 80.0) {
      _sidebarCollapsed = true;
      _sidebarWidth = 68.0;
      _expandedSidebarWidth = 220.0;
    } else {
      _sidebarCollapsed = false;
      _sidebarWidth = savedWidth.clamp(188.0, 360.0);
      _expandedSidebarWidth = _sidebarWidth;
    }
    if (settings.loaded) {
      _sidebarHydrated = true;
    }
  }

  void _onSettingsHydrated() {
    if (!mounted || _userAdjustedSidebar || _sidebarHydrated) {
      return;
    }
    final settings = widget.controller.settings;
    if (!settings.loaded) {
      return;
    }
    setState(() {
      _applySidebarWidthFromSettings(settings);
    });
  }

  void _cancelSearchDebounce() {
    _searchDebounceTimer?.cancel();
    _searchDebounceTimer = null;
  }

  Future<void> _bootQaController(DesktopQaConfig config) async {
    final bootstrap = await createDesktopQaBootstrap(
      config: config,
      parentWindow: widget.controller.desktopWindow,
    );
    if (!mounted) {
      await bootstrap.controller.shutdown();
      bootstrap.controller.dispose();
      return;
    }
    setState(() {
      _qaController = bootstrap.controller;
      _qaLoading = false;
      _history
        ..clear()
        ..add(bootstrap.initialEntry);
      _historyIndex = 0;
      if (bootstrap.initialSettingsTab != null) {
        _settingsOpen = true;
        _settingsTab = bootstrap.initialSettingsTab!;
      }
    });
  }

  @override
  void dispose() {
    widget.controller.settings.removeListener(_onSettingsHydrated);
    _cancelSearchDebounce();
    HardwareKeyboard.instance.removeHandler(_handleGlobalKeyEvent);
    _searchController.dispose();
    _searchFocusNode.dispose();
    final qa = _qaController;
    if (qa != null) {
      unawaited(qa.shutdown().whenComplete(qa.dispose));
    }
    super.dispose();
  }

  bool _handleGlobalKeyEvent(KeyEvent event) {
    if (!mounted) {
      return false;
    }
    return handleDesktopGlobalShortcut(
      event: event,
      context: context,
      controller: _activeController,
      searchFocusNode: _searchFocusNode,
      settingsOpen: _settingsOpen,
      popoverOpen: _togetherPopoverOpen || _devicesPopoverOpen,
      closeOverlays: () {
        setState(() {
          _settingsOpen = false;
          _togetherPopoverOpen = false;
          _devicesPopoverOpen = false;
        });
      },
      closeSettings: () => setState(() => _settingsOpen = false),
      closePopovers: () {
        setState(() {
          _togetherPopoverOpen = false;
          _devicesPopoverOpen = false;
        });
      },
    );
  }

  void _pushEntry(DesktopNavEntry entry) {
    if (entry.section != DesktopSection.search) {
      _cancelSearchDebounce();
    }
    setState(() {
      _togetherPopoverOpen = false;
      _devicesPopoverOpen = false;
      if (_currentEntry == entry) {
        return;
      }
      if (_historyIndex + 1 < _history.length) {
        _history.removeRange(_historyIndex + 1, _history.length);
      }
      _history.add(entry);
      _historyIndex = _history.length - 1;
    });
    activateDesktopEntrySideEffects(_activeController, entry);
  }

  void _syncSearchBarForEntry(DesktopNavEntry entry) {
    _cancelSearchDebounce();
    final nextQuery = entry.section == DesktopSection.search
        ? (entry.searchQuery ?? '')
        : '';
    if (_searchController.text != nextQuery) {
      _searchController.value = TextEditingValue(
        text: nextQuery,
        selection: TextSelection.collapsed(offset: nextQuery.length),
      );
    }
    if (nextQuery.isEmpty) {
      if (_activeController.catalog.searchQuery.isNotEmpty) {
        _activeController.catalog.updateSearchQuery('');
      }
    } else if (_activeController.catalog.searchQuery.trim() != nextQuery) {
      unawaited(_activeController.catalog.submitSearch(nextQuery));
    }
  }

  void _goBack() {
    if (!_canGoBack) {
      return;
    }
    setState(() => _historyIndex--);
    _syncSearchBarForEntry(_currentEntry);
    activateDesktopEntrySideEffects(_activeController, _currentEntry);
  }

  void _goForward() {
    if (!_canGoForward) {
      return;
    }
    setState(() => _historyIndex++);
    _syncSearchBarForEntry(_currentEntry);
    activateDesktopEntrySideEffects(_activeController, _currentEntry);
  }

  void _toggleSidebarCollapsed() {
    _userAdjustedSidebar = true;
    setState(() {
      _sidebarCollapsed = !_sidebarCollapsed;
      _sidebarWidth = _sidebarCollapsed
          ? 68.0
          : _expandedSidebarWidth.clamp(188.0, 360.0);
    });
    unawaited(
      _activeController.settings.setSidebarWidth(_sidebarWidth.round()),
    );
  }

  void _handleSidebarDrag(DragUpdateDetails details) {
    _userAdjustedSidebar = true;
    final raw = _sidebarWidth + details.delta.dx;
    setState(() {
      if (raw < 112.0) {
        _sidebarCollapsed = true;
        _sidebarWidth = 68.0;
      } else {
        _sidebarCollapsed = false;
        _sidebarWidth = raw.clamp(188.0, 360.0);
        _expandedSidebarWidth = _sidebarWidth;
      }
    });
  }

  void _handleSidebarDragEnd(DragEndDetails details) {
    unawaited(
      _activeController.settings.setSidebarWidth(_sidebarWidth.round()),
    );
  }

  DesktopShellActions _buildActions(BuildContext context) {
    final controller = _activeController;
    return DesktopShellActions(
      onNavigateSection: (DesktopSection section) {
        if (section != DesktopSection.search) {
          _cancelSearchDebounce();
          if (_searchController.text.isNotEmpty) {
            _searchController.clear();
            controller.catalog.updateSearchQuery('');
          }
        }
        _pushEntry(DesktopNavEntry(section: section));
      },
      onOpenCollection: ({
        required String id,
        required String kind,
        String? seedTitle,
        String? seedSubtitle,
        String? seedCover,
      }) {
        _pushEntry(
          DesktopNavEntry(
            section: DesktopSection.collection,
            targetId: normalizeCollectionId(id),
            targetKind: kind,
            seedTitle: seedTitle,
            seedSubtitle: seedSubtitle,
            seedCover: seedCover,
          ),
        );
      },
      onOpenArtist: ({required String id, String? seedName, String? seedCover}) {
        _pushEntry(
          DesktopNavEntry(
            section: DesktopSection.artist,
            targetId: id,
            targetKind: 'artist',
            seedTitle: seedName,
            seedCover: seedCover,
          ),
        );
      },
      onGoBack: _goBack,
      onGoForward: _goForward,
      onSearchChanged: (String value) {
        if (controller.player.state.expandedSanctuary) {
          controller.player.setExpandedSanctuary(false);
        }
        _cancelSearchDebounce();
        controller.catalog.updateSearchQuery(value);
        final trimmed = value.trim();
        if (trimmed.isEmpty) {
          if (_currentEntry.section == DesktopSection.search) {
            _pushEntry(const DesktopNavEntry(section: DesktopSection.home));
          }
          return;
        }
        final searchEntry = DesktopNavEntry(
          section: DesktopSection.search,
          searchQuery: trimmed,
        );
        if (_currentEntry.section == DesktopSection.search) {
          setState(() => _history[_historyIndex] = searchEntry);
        } else {
          _pushEntry(searchEntry);
        }
        _searchDebounceTimer = Timer(_liveSearchDebounce, () {
          if (!mounted) {
            return;
          }
          if (_searchController.text.trim() != trimmed) {
            return;
          }
          unawaited(_activeController.catalog.submitSearch(trimmed));
        });
      },
      onSearchSubmitted: (String value) {
        _cancelSearchDebounce();
        final trimmed = value.trim();
        if (trimmed.isEmpty) {
          return;
        }
        if (_searchController.text != trimmed) {
          _searchController.value = TextEditingValue(
            text: trimmed,
            selection: TextSelection.collapsed(offset: trimmed.length),
          );
        }
        _pushEntry(
          DesktopNavEntry(
            section: DesktopSection.search,
            searchQuery: trimmed,
          ),
        );
        unawaited(controller.catalog.submitSearch(trimmed));
      },
      onClearSearch: () {
        _cancelSearchDebounce();
        _searchController.clear();
        controller.catalog.updateSearchQuery('');
        if (_currentEntry.section == DesktopSection.search) {
          _pushEntry(const DesktopNavEntry(section: DesktopSection.home));
        }
      },
      onOpenSettings: ([DesktopSettingsTab tab = DesktopSettingsTab.appearance]) {
        setState(() {
          _settingsTab = tab;
          _settingsOpen = true;
          _togetherPopoverOpen = false;
          _devicesPopoverOpen = false;
        });
      },
      onToggleTogetherPopover: () {
        setState(() {
          _togetherPopoverOpen = !_togetherPopoverOpen;
          _devicesPopoverOpen = false;
        });
      },
      onToggleDevicesPopover: () {
        setState(() {
          _devicesPopoverOpen = !_devicesPopoverOpen;
          _togetherPopoverOpen = false;
        });
      },
      onOpenCreatePlaylist: () {
        unawaited(
          showDesktopPlaylistFormDialog(
            context: context,
            controller: controller,
          ),
        );
      },
      onOpenEditPlaylist: ({
        required String playlistId,
        required String currentTitle,
        required String currentDescription,
      }) {
        unawaited(
          showDesktopPlaylistFormDialog(
            context: context,
            controller: controller,
            playlistId: playlistId,
            initialTitle: currentTitle,
            initialDescription: currentDescription,
          ),
        );
      },
      onOpenDeletePlaylist: ({
        required String playlistId,
        required String playlistTitle,
      }) {
        unawaited(
          showDesktopDeletePlaylistDialog(
            context: context,
            controller: controller,
            playlistId: playlistId,
            playlistTitle: playlistTitle,
          ).then((bool deleted) {
            if (deleted &&
                mounted &&
                _currentEntry.section == DesktopSection.collection &&
                normalizeCollectionId(_currentEntry.targetId ?? '') ==
                    normalizeCollectionId(playlistId)) {
              _pushEntry(
                const DesktopNavEntry(section: DesktopSection.library),
              );
            }
          }),
        );
      },
      onOpenPlaylistPicker: (TrackItem track) {
        unawaited(
          showDesktopPlaylistPicker(
            context: context,
            controller: controller,
            track: track,
          ),
        );
      },
      onOpenTrackMenu: (TrackItem track, Offset globalPosition) {
        unawaited(
          showDesktopTrackOverflowMenu(
            context: context,
            controller: controller,
            track: track,
            globalPosition: globalPosition,
            actions: _buildActions(context),
          ),
        );
      },
      onPlayCollection: (TrackItem collection, {bool shuffle = false}) {
        unawaited(
          playDesktopCollectionItem(
            controller: controller,
            collection: collection,
            shuffle: shuffle,
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    if (_qaLoading) {
      return Scaffold(
        key: const ValueKey<String>('desktop_shell_root'),
        backgroundColor: Theme.of(context).colorScheme.surface,
        body: const SizedBox.shrink(),
      );
    }

    final controller = _activeController;
    final qaOverride = _qaController != null;

    final content = ListenableBuilder(
      listenable: Listenable.merge(<Listenable>[
        controller,
        controller.auth,
        controller.player,
        controller.settings,
      ]),
      builder: (BuildContext context, Widget? child) {
        final actions = _buildActions(context);

        if (controller.auth.initialized && !controller.auth.signedIn) {
          return Stack(
            key: const ValueKey<String>('desktop_shell_root'),
            fit: StackFit.expand,
            children: <Widget>[
              DesktopSignInView(
                controller: controller,
                onOpenSettings: () =>
                    actions.onOpenSettings(DesktopSettingsTab.appearance),
              ),
              if (_settingsOpen)
                DesktopSettingsModal(
                  controller: controller,
                  activeTab: _settingsTab,
                  onSelectTab: (DesktopSettingsTab tab) {
                    setState(() => _settingsTab = tab);
                  },
                  onClose: () => setState(() => _settingsOpen = false),
                ),
            ],
          );
        }

        if (controller.isMiniMode) {
          return KeyedSubtree(
            key: const ValueKey<String>('desktop_shell_root'),
            child: DesktopMiniPlayer(controller: controller),
          );
        }

        final Widget mainOrSanctuary = controller.player.state.expandedSanctuary
            ? Stack(
                key: const ValueKey<String>('desktop_shell_root'),
                fit: StackFit.expand,
                children: <Widget>[
                  DesktopSanctuaryView(controller: controller, actions: actions),
                  if (_devicesPopoverOpen) ...<Widget>[
                    Positioned.fill(
                      child: GestureDetector(
                        key: const ValueKey<String>(
                          'desktop_sanctuary_devices_backdrop',
                        ),
                        behavior: HitTestBehavior.translucent,
                        onTap: () => setState(() => _devicesPopoverOpen = false),
                      ),
                    ),
                    Positioned(
                      top: 60.0,
                      right: 24.0,
                      child: DesktopDevicesPopover(
                        controller: controller,
                        onOpenAccountSettings: () {
                          controller.player.setExpandedSanctuary(false);
                          actions.onOpenSettings(DesktopSettingsTab.account);
                        },
                        onClose: () =>
                            setState(() => _devicesPopoverOpen = false),
                      ),
                    ),
                  ],
                ],
              )
            : DesktopShellMainScaffold(
                key: const ValueKey<String>('desktop_main_scaffold_mode'),
                controller: controller,
                searchController: _searchController,
                searchFocusNode: _searchFocusNode,
                sidebarWidth: _sidebarWidth,
                sidebarCollapsed: _sidebarCollapsed,
                currentEntry: _currentEntry,
                canGoBack: _canGoBack,
                canGoForward: _canGoForward,
                togetherPopoverOpen: _togetherPopoverOpen,
                devicesPopoverOpen: _devicesPopoverOpen,
                settingsOpen: _settingsOpen,
                settingsTab: _settingsTab,
                actions: actions,
                onToggleSidebarCollapse: _toggleSidebarCollapsed,
                onSidebarDrag: _handleSidebarDrag,
                onSidebarDragEnd: _handleSidebarDragEnd,
                onCloseTogetherPopover: () =>
                    setState(() => _togetherPopoverOpen = false),
                onCloseDevicesPopover: () =>
                    setState(() => _devicesPopoverOpen = false),
                onSelectSettingsTab: (DesktopSettingsTab tab) {
                  setState(() => _settingsTab = tab);
                },
                onCloseSettings: () => setState(() => _settingsOpen = false),
                currentHourOverride: widget.currentHourOverride,
              );

        return TweenAnimationBuilder<double>(
          key: ValueKey<String>(
            'desktop_shell_mode_${controller.player.state.expandedSanctuary}',
          ),
          tween: Tween<double>(begin: 0.0, end: 1.0),
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOutCubic,
          builder: (BuildContext ctx, double opacity, Widget? child) {
            return Opacity(opacity: opacity, child: child);
          },
          child: mainOrSanctuary,
        );
      },
    );

    if (qaOverride) {
      return ListenableBuilder(
        listenable: controller.settings,
        builder: (BuildContext context, Widget? child) {
          final qaTheme = resolveThemeData(controller.settings.themePreference);
          return Theme(data: qaTheme, child: content);
        },
      );
    }

    return content;
  }
}
