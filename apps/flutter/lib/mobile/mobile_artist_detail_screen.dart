import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/media_card.dart';
import '../widgets/seaow_icons.dart';
import 'mobile_browse_widgets.dart';
import 'mobile_detail_hero.dart';

/// Mobile Artist Detail screen with full-bleed 1:1 cover dissolve, subscribe
/// toggle, expandable top songs preview, and borderless discography shelves.
class MobileArtistDetailScreen extends StatefulWidget {
  const MobileArtistDetailScreen({
    super.key,
    required this.controller,
    required this.state,
    required this.bottomContentPadding,
    required this.actions,
    required this.onBack,
    required this.onToggleSubscribe,
  });

  final AppController controller;
  final ArtistDetailState state;
  final double bottomContentPadding;
  final MobileBrowseActions actions;
  final VoidCallback onBack;
  final VoidCallback onToggleSubscribe;

  @override
  State<MobileArtistDetailScreen> createState() =>
      _MobileArtistDetailScreenState();
}

class _MobileArtistDetailScreenState extends State<MobileArtistDetailScreen> {
  bool _showAllTracks = false;
  bool _bioExpanded = false;

  Future<void> _showOverflowSheet(BuildContext context, String displayName) {
    final strings = widget.controller.strings;
    final scheme = Theme.of(context).colorScheme;
    final ext = context.seaowColors;
    final state = widget.state;

    return showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      backgroundColor: Colors.transparent,
      barrierColor: ext.modalScrim,
      builder: (BuildContext ctx) {
        return SafeArea(
          top: false,
          child: ConstrainedBox(
            constraints: BoxConstraints(
              maxHeight: MediaQuery.sizeOf(ctx).height * 0.85,
            ),
            child: Container(
              key: const ValueKey<String>('mobile_artist_overflow_sheet'),
              decoration: BoxDecoration(
                color: scheme.surfaceContainerHigh,
                borderRadius: SeaowShapes.sheetTopRadius,
              ),
              child: ScrollConfiguration(
                behavior: ScrollConfiguration.of(
                  ctx,
                ).copyWith(scrollbars: false),
                child: SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(16.0, 12.0, 16.0, 18.0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      Center(
                        child: Container(
                          width: 36.0,
                          height: 4.0,
                          margin: const EdgeInsets.only(bottom: 14.0),
                          decoration: BoxDecoration(
                            color: scheme.outlineVariant,
                            borderRadius: SeaowShapes.fullRadius,
                          ),
                        ),
                      ),
                      Padding(
                        padding: const EdgeInsets.fromLTRB(4.0, 0.0, 4.0, 12.0),
                        child: Text(
                          displayName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.sectionTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                      ),
                      if (state.tracks.isNotEmpty) ...<Widget>[
                        MobileDetailSheetActionTile(
                          icon: SeaowIcons.play,
                          label: strings.playAll,
                          onTap: () {
                            Navigator.of(ctx).pop();
                            widget.actions.onPlayTracks(state.tracks, 0);
                          },
                        ),
                        const SizedBox(height: 8.0),
                      ],
                      MobileDetailSheetActionTile(
                        icon: state.subscribed
                            ? SeaowIcons.check
                            : SeaowIcons.plus,
                        iconColor: state.subscribed ? ext.success : null,
                        label: state.subscribed
                            ? strings.artistSubscribed
                            : strings.artistSubscribe,
                        onTap: () {
                          Navigator.of(ctx).pop();
                          widget.onToggleSubscribe();
                        },
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final strings = controller.strings;
    final state = widget.state;
    final scheme = Theme.of(context).colorScheme;
    final isDark = Theme.of(context).brightness == Brightness.dark;
    final tint = resolveDetailAmbientTint(state.id, isDark: isDark);
    final displayName = sanitizeDisplayText(state.name).trim().isNotEmpty
        ? sanitizeDisplayText(state.name).trim()
        : strings.fallbackArtistTitle;
    final cleanSub = sanitizeDisplayText(state.subtitle).trim();
    final cleanBio = sanitizeDisplayText(state.description).trim();
    final visibleTracks = _showAllTracks
        ? state.tracks
        : state.tracks.take(5).toList(growable: false);

    return ColoredBox(
      key: const ValueKey<String>('mobile_artist_detail_screen'),
      color: scheme.surface,
      child: Stack(
        fit: StackFit.expand,
        children: <Widget>[
          Positioned.fill(
            child: MobileDetailRadialAura(tint: tint, isDark: isDark),
          ),
          CustomScrollView(
            key: const ValueKey<String>('mobile_artist_detail_scroll'),
            slivers: <Widget>[
              SliverToBoxAdapter(
                child: MobileDetailFullBleedHero(
                  seedId: state.id,
                  title: displayName,
                  coverUrl: state.cover,
                  coverTint: tint,
                  bridge: controller.bridge,
                ),
              ),
              SliverToBoxAdapter(
                child: Transform.translate(
                  offset: const Offset(0.0, -18.0),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 20.0),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.center,
                      children: <Widget>[
                        Text(
                          displayName,
                          key: const ValueKey<String>('mobile_artist_name'),
                          textAlign: TextAlign.center,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.nowPlayingTitle.copyWith(
                            color: scheme.onSurface,
                          ),
                        ),
                        const SizedBox(height: 4.0),
                        Text(
                          cleanSub.isNotEmpty
                              ? cleanSub
                              : strings.fallbackArtistTitle,
                          textAlign: TextAlign.center,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: SeaowTypography.trackSubtitle.copyWith(
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                        const SizedBox(height: 16.0),
                        MobileDetailOpticalTriptych(
                          strings: strings,
                          saved: state.subscribed,
                          canPlay: state.tracks.isNotEmpty,
                          saveTooltip: state.subscribed
                              ? strings.artistSubscribed
                              : strings.artistSubscribe,
                          onPlay: () => widget.actions.onPlayTracks(
                            state.tracks,
                            0,
                            shuffle: false,
                          ),
                          onShuffle: () => widget.actions.onPlayTracks(
                            state.tracks,
                            0,
                            shuffle: true,
                          ),
                          onToggleSave: widget.onToggleSubscribe,
                        ),
                        const SizedBox(height: 12.0),
                        OutlinedButton(
                          key: const ValueKey<String>(
                            'mobile_artist_subscribe_btn',
                          ),
                          onPressed: widget.onToggleSubscribe,
                          style: OutlinedButton.styleFrom(
                            minimumSize: const Size(0.0, 40.0),
                            shape: SeaowShapes.pillShape,
                            backgroundColor: state.subscribed
                                ? scheme.secondaryContainer
                                : Colors.transparent,
                            foregroundColor: state.subscribed
                                ? scheme.onSecondaryContainer
                                : scheme.onSurface,
                            side: BorderSide(
                              color: state.subscribed
                                  ? Colors.transparent
                                  : scheme.outlineVariant,
                            ),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 18.0,
                              vertical: 8.0,
                            ),
                          ),
                          child: Text(
                            state.subscribed
                                ? strings.artistSubscribed
                                : strings.artistSubscribe,
                          ),
                        ),
                        if (cleanBio.isNotEmpty) ...<Widget>[
                          const SizedBox(height: 12.0),
                          GestureDetector(
                            onTap: () {
                              setState(() => _bioExpanded = !_bioExpanded);
                            },
                            child: Text(
                              cleanBio,
                              textAlign: TextAlign.center,
                              maxLines: _bioExpanded ? 24 : 2,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.trackSubtitle.copyWith(
                                fontSize: 12.5,
                                color: scheme.onSurfaceVariant,
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                ),
              ),
              if (state.loading &&
                  state.tracks.isEmpty &&
                  state.shelves.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 32.0),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: <Widget>[
                        CircularProgressIndicator(color: scheme.primary),
                        const SizedBox(height: 12.0),
                        Text(
                          strings.artistLoading,
                          style: SeaowTypography.body.copyWith(
                            color: scheme.onSurfaceVariant,
                          ),
                        ),
                      ],
                    ),
                  ),
                )
              else if (state.error != null &&
                  state.tracks.isEmpty &&
                  state.shelves.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 24.0,
                      vertical: 28.0,
                    ),
                    child: Text(
                      sanitizeDisplayText(state.error!),
                      key: const ValueKey<String>('mobile_artist_error_text'),
                      textAlign: TextAlign.center,
                      style: SeaowTypography.body.copyWith(color: scheme.error),
                    ),
                  ),
                )
              else if (!state.loading &&
                  state.tracks.isEmpty &&
                  state.shelves.isEmpty)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 24.0,
                      vertical: 28.0,
                    ),
                    child: Text(
                      strings.commonNothingHere,
                      key: const ValueKey<String>('mobile_artist_empty_text'),
                      textAlign: TextAlign.center,
                      style: SeaowTypography.body.copyWith(
                        color: scheme.onSurfaceVariant,
                      ),
                    ),
                  ),
                )
              else ...<Widget>[
                if (visibleTracks.isNotEmpty)
                  SliverToBoxAdapter(
                    child: Padding(
                      padding: const EdgeInsets.only(bottom: 22.0),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: <Widget>[
                          Padding(
                            padding: const EdgeInsets.fromLTRB(
                              16.0,
                              0.0,
                              12.0,
                              8.0,
                            ),
                            child: Row(
                              children: <Widget>[
                                Expanded(
                                  child: Text(
                                    strings.artistTopSongs,
                                    style: SeaowTypography.sectionTitle
                                        .copyWith(color: scheme.onSurface),
                                  ),
                                ),
                                if (state.tracks.length > 5 && !_showAllTracks)
                                  TextButton(
                                    key: const ValueKey<String>(
                                      'mobile_artist_top_songs_toggle',
                                    ),
                                    onPressed: () {
                                      setState(() => _showAllTracks = true);
                                    },
                                    child: Text(strings.actionLoadMore),
                                  ),
                              ],
                            ),
                          ),
                          ...List<Widget>.generate(
                            visibleTracks.length,
                            (int i) => buildMobileTrackRow(
                              controller: controller,
                              actions: widget.actions,
                              track: visibleTracks[i],
                              queueTracks: state.tracks,
                              index: i,
                              rankNumber: i + 1,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                for (final shelf in state.shelves)
                  if (shelf.entries.isNotEmpty)
                    SliverToBoxAdapter(
                      child: Padding(
                        padding: const EdgeInsets.only(bottom: 22.0),
                        child: SeaowMediaShelf(
                          title: shelf.title,
                          spacing: 14.0,
                          padding: const EdgeInsets.symmetric(horizontal: 16.0),
                          children: shelf.entries
                              .take(12)
                              .map(
                                (TrackItem entry) => buildMobileMediaCard(
                                  controller: controller,
                                  actions: widget.actions,
                                  entry: entry,
                                  siblings: shelf.entries,
                                ),
                              )
                              .toList(growable: false),
                        ),
                      ),
                    ),
              ],
              SliverToBoxAdapter(
                child: SizedBox(height: widget.bottomContentPadding),
              ),
            ],
          ),
          Positioned(
            top: 0.0,
            left: 0.0,
            right: 0.0,
            child: MobileDetailFloatingTopBar(
              onBack: widget.onBack,
              onMore: () {
                unawaited(_showOverflowSheet(context, displayName));
              },
            ),
          ),
        ],
      ),
    );
  }
}
