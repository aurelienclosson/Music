import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../l10n/seaow_strings.dart';
import '../models/track.dart';

/// Minimum content width for horizontal 58%/42% Hero + Rotation split.
const double kDesktopSplitBreakpoint = 760.0;

/// Minimum window width to render the right Lyrics/Queue dock side-by-side.
const double kDesktopRightDockSideBySideWindowMinWidth = 1120.0;

/// Minimum main body width to render the right Lyrics/Queue dock side-by-side.
const double kDesktopRightDockSideBySideBodyMinWidth = 880.0;

/// Computes a text-scale-aware grid delegate matching [SeaowMediaCard]'s exact
/// geometry (1:1 cover + 8px gap + 2-line 14/18 title + 2px gap + 1-line 12/16
/// subtitle + 6px glyph headroom) with zero bottom overflow at 1.0x..1.5x.
SliverGridDelegateWithMaxCrossAxisExtent buildDesktopMediaCardGridDelegate({
  required BuildContext context,
  required double availableWidth,
  double maxCrossAxisExtent = 200.0,
  double crossAxisSpacing = 20.0,
  double mainAxisSpacing = 24.0,
  int titleMaxLines = 2,
  int subtitleMaxLines = 1,
}) {
  final safeWidth = availableWidth.isFinite && availableWidth > 0.0
      ? availableWidth
      : maxCrossAxisExtent;
  final crossAxisCount = math.max(
    1,
    (safeWidth / (maxCrossAxisExtent + crossAxisSpacing)).ceil(),
  );
  final usableWidth = math.max(
    0.0,
    safeWidth - crossAxisSpacing * (crossAxisCount - 1),
  );
  final cellWidth = usableWidth / crossAxisCount;
  final scaler = MediaQuery.textScalerOf(context);
  final titleLineHeight = scaler.scale(14.0) * (18.0 / 14.0);
  final subtitleLineHeight = scaler.scale(12.0) * (16.0 / 12.0);
  final textBlockHeight =
      8.0 +
      (titleLineHeight * titleMaxLines).ceilToDouble() +
      (subtitleMaxLines > 0
          ? 2.0 + (subtitleLineHeight * subtitleMaxLines).ceilToDouble()
          : 0.0) +
      6.0;
  return SliverGridDelegateWithMaxCrossAxisExtent(
    maxCrossAxisExtent: maxCrossAxisExtent,
    crossAxisSpacing: crossAxisSpacing,
    mainAxisSpacing: mainAxisSpacing,
    mainAxisExtent: cellWidth + textBlockHeight,
  );
}

/// Primary navigation sections in the Desktop shell.
enum DesktopSection {
  home,
  explore,
  search,
  library,
  liked,
  downloads,
  podcasts,
  collection,
  artist,
}

/// Immutable navigation history entry for Desktop `<` / `>` navigation.
class DesktopNavEntry {
  const DesktopNavEntry({
    required this.section,
    this.targetId,
    this.targetKind,
    this.seedTitle,
    this.seedSubtitle,
    this.seedCover,
    this.searchQuery,
  });

  final DesktopSection section;
  final String? targetId;
  final String? targetKind;
  final String? seedTitle;
  final String? seedSubtitle;
  final String? seedCover;
  final String? searchQuery;

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is DesktopNavEntry &&
            section == other.section &&
            targetId == other.targetId &&
            targetKind == other.targetKind &&
            searchQuery == other.searchQuery;
  }

  @override
  int get hashCode => Object.hash(section, targetId, targetKind, searchQuery);
}

/// Six navigation panes inside Desktop Settings.
enum DesktopSettingsTab {
  appearance,
  sound,
  account,
  application,
  downloads,
  about,
}

/// Action callbacks threaded from [DesktopShell] to child chrome and views.
class DesktopShellActions {
  const DesktopShellActions({
    required this.onNavigateSection,
    required this.onOpenCollection,
    required this.onOpenArtist,
    required this.onGoBack,
    required this.onGoForward,
    required this.onSearchChanged,
    required this.onSearchSubmitted,
    required this.onClearSearch,
    required this.onOpenSettings,
    required this.onToggleTogetherPopover,
    required this.onToggleDevicesPopover,
    required this.onOpenCreatePlaylist,
    required this.onOpenEditPlaylist,
    required this.onOpenDeletePlaylist,
    required this.onOpenPlaylistPicker,
    required this.onOpenTrackMenu,
    required this.onPlayCollection,
  });

  final void Function(DesktopSection section) onNavigateSection;
  final void Function({
    required String id,
    required String kind,
    String? seedTitle,
    String? seedSubtitle,
    String? seedCover,
  })
  onOpenCollection;
  final void Function({
    required String id,
    String? seedName,
    String? seedCover,
  })
  onOpenArtist;
  final VoidCallback onGoBack;
  final VoidCallback onGoForward;
  final void Function(String value) onSearchChanged;
  final void Function(String value) onSearchSubmitted;
  final VoidCallback onClearSearch;
  final void Function([DesktopSettingsTab tab]) onOpenSettings;
  final VoidCallback onToggleTogetherPopover;
  final VoidCallback onToggleDevicesPopover;
  final VoidCallback onOpenCreatePlaylist;
  final void Function({
    required String playlistId,
    required String currentTitle,
    required String currentDescription,
  })
  onOpenEditPlaylist;
  final void Function({
    required String playlistId,
    required String playlistTitle,
  })
  onOpenDeletePlaylist;
  final void Function(TrackItem track) onOpenPlaylistPicker;
  final void Function(TrackItem track, Offset globalPosition) onOpenTrackMenu;
  final void Function(TrackItem collection, {bool shuffle}) onPlayCollection;
}

/// Formats account display name compactly for the Desktop TopBar chip.
String compactAccountName(String fullName, {required String fallback}) {
  final trimmed = fullName.trim();
  if (trimmed.isEmpty) {
    return fallback;
  }
  if (trimmed.length <= 14) {
    return trimmed;
  }
  final first = trimmed.split(RegExp(r'\s+')).first;
  if (first.length <= 14) {
    return first;
  }
  return '${first.substring(0, 13)}\u2026';
}

/// Localized tooltips for icon-only chrome controls not duplicated in
/// [SeaowStrings]. Contains strictly plain consumer language.
class DesktopTooltips {
  const DesktopTooltips._();

  static bool _isEn(SeaowStrings s) => s.locale == SeaowLocale.en;

  static String back(SeaowStrings s) => _isEn(s) ? 'Back' : 'Précédent';
  static String forward(SeaowStrings s) => _isEn(s) ? 'Forward' : 'Suivant';
  static String clearSearch(SeaowStrings s) =>
      _isEn(s) ? 'Clear search' : 'Effacer la recherche';
  static String toggleSidebar(SeaowStrings s, {required bool collapsed}) {
    if (_isEn(s)) {
      return collapsed ? 'Expand sidebar' : 'Collapse sidebar';
    }
    return collapsed
        ? 'Déplier le panneau latéral'
        : 'Réduire le panneau latéral';
  }

  static String minimize(SeaowStrings s) => _isEn(s) ? 'Minimize' : 'Réduire';
  static String maximize(SeaowStrings s, {required bool maximized}) {
    if (_isEn(s)) {
      return maximized ? 'Restore window' : 'Maximize';
    }
    return maximized ? 'Restaurer' : 'Agrandir';
  }

  static String close(SeaowStrings s) => _isEn(s) ? 'Close' : 'Fermer';
  static String play(SeaowStrings s) => _isEn(s) ? 'Play' : 'Lecture';
  static String pause(SeaowStrings s) => 'Pause';
  static String previous(SeaowStrings s) => _isEn(s) ? 'Previous' : 'Précédent';
  static String next(SeaowStrings s) => _isEn(s) ? 'Next' : 'Suivant';
  static String shuffle(SeaowStrings s) => _isEn(s) ? 'Shuffle' : 'Aléatoire';
  static String repeat(SeaowStrings s) => _isEn(s) ? 'Repeat' : 'Répéter';
  static String mute(SeaowStrings s, {required bool muted}) {
    if (_isEn(s)) {
      return muted ? 'Unmute' : 'Mute';
    }
    return muted ? 'Réactiver le son' : 'Couper le son';
  }

  static String expandPlayer(SeaowStrings s) =>
      _isEn(s) ? 'Expand player' : 'Agrandir le lecteur';
  static String collapsePlayer(SeaowStrings s) =>
      _isEn(s) ? 'Collapse player' : 'Réduire le lecteur';
  static String pinWindow(SeaowStrings s, {required bool pinned}) {
    if (_isEn(s)) {
      return pinned ? 'Unpin window' : 'Always on top';
    }
    return pinned ? 'Détacher la fenêtre' : 'Toujours au premier plan';
  }

  static String restoreWindow(SeaowStrings s) =>
      _isEn(s) ? 'Back to full player' : 'Revenir au lecteur complet';
  static String remove(SeaowStrings s) => _isEn(s) ? 'Remove' : 'Retirer';
  static String moreOptions(SeaowStrings s) =>
      _isEn(s) ? 'More options' : 'Plus d\u2019options';
  static String recentSearches(SeaowStrings s) =>
      _isEn(s) ? 'Recent searches' : 'Recherches récentes';
}
