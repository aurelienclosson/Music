import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/track.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/seaow_artwork.dart';
import '../widgets/seaow_icons.dart';

/// Immutable slide data rendered inside [MobileHomeHeroPager].
@immutable
class MobileHomeHeroSlide {
  const MobileHomeHeroSlide({
    required this.item,
    required this.eyebrow,
    required this.title,
    required this.subtitle,
  });

  final TrackItem item;
  final String eyebrow;
  final String title;
  final String subtitle;
}

/// Synthesizes up to 4 Hero Spotlight slides from Home shelves and personalized
/// recommendations without ever leaking internal recommendation labels.
List<MobileHomeHeroSlide> buildMobileHomeHeroSlides({
  required List<CatalogShelf> shelves,
  required List<TrackItem> forYouNow,
  required SeaowStrings strings,
  required int hour,
}) {
  final slides = <MobileHomeHeroSlide>[];
  final seenIds = <String>{};
  final collectionEyebrow = hour >= 18
      ? strings.heroKickerTonight
      : strings.heroKickerNow;

  for (final shelf in shelves) {
    for (final item in shelf.entries) {
      if (slides.length >= 2) {
        break;
      }
      final isCol =
          item.kind == CatalogItemKind.album ||
          item.kind == CatalogItemKind.playlist ||
          item.kind == CatalogItemKind.podcast;
      if (isCol && seenIds.add(item.id)) {
        slides.add(
          MobileHomeHeroSlide(
            item: item,
            eyebrow: collectionEyebrow,
            title: item.title,
            subtitle: item.subtitle.isNotEmpty ? item.subtitle : item.artist,
          ),
        );
      }
    }
    if (slides.length >= 2) {
      break;
    }
  }

  for (final item in forYouNow) {
    if (slides.length >= 4) {
      break;
    }
    if (seenIds.add(item.id)) {
      slides.add(
        MobileHomeHeroSlide(
          item: item,
          eyebrow: strings.heroKickerNow,
          title: item.title,
          subtitle: item.artist.isNotEmpty ? item.artist : item.subtitle,
        ),
      );
    }
  }

  if (slides.isEmpty) {
    for (final shelf in shelves) {
      for (final item in shelf.entries) {
        if (slides.length >= 4) {
          break;
        }
        if (seenIds.add(item.id)) {
          slides.add(
            MobileHomeHeroSlide(
              item: item,
              eyebrow: strings.heroKickerNow,
              title: item.title,
              subtitle: item.subtitle.isNotEmpty ? item.subtitle : item.artist,
            ),
          );
        }
      }
      if (slides.length >= 4) {
        break;
      }
    }
  }
  return slides;
}

/// Full-bleed 276dp 28dp-rounded Hero Spotlight pager with smooth bottom
/// vignette, primary Listen pill, frosted circular shuffle CTA, and animated
/// pagination dots.
class MobileHomeHeroPager extends StatefulWidget {
  const MobileHomeHeroPager({
    super.key,
    required this.slides,
    required this.strings,
    required this.bridge,
    required this.onTapSlide,
    required this.onPlaySlide,
  });

  final List<MobileHomeHeroSlide> slides;
  final SeaowStrings strings;
  final SeaowCoreBridge bridge;
  final ValueChanged<MobileHomeHeroSlide> onTapSlide;
  final void Function(MobileHomeHeroSlide slide, {required bool shuffle})
  onPlaySlide;

  @override
  State<MobileHomeHeroPager> createState() => _MobileHomeHeroPagerState();
}

class _MobileHomeHeroPagerState extends State<MobileHomeHeroPager> {
  final PageController _pageController = PageController();
  int _activeIndex = 0;

  bool _slidesChanged(
    List<MobileHomeHeroSlide> previous,
    List<MobileHomeHeroSlide> current,
  ) {
    if (previous.length != current.length) {
      return true;
    }
    for (var i = 0; i < previous.length; i++) {
      if (previous[i].item.id != current[i].item.id) {
        return true;
      }
    }
    return false;
  }

  @override
  void didUpdateWidget(covariant MobileHomeHeroPager oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_slidesChanged(oldWidget.slides, widget.slides)) {
      _activeIndex = 0;
      if (widget.slides.isNotEmpty && _pageController.hasClients) {
        _pageController.jumpToPage(0);
      }
    }
  }

  @override
  void dispose() {
    _pageController.dispose();
    super.dispose();
  }

  Widget _buildPaginationDots(int activeIndex, {required bool attachKey}) {
    return Row(
      key: attachKey ? const ValueKey<String>('mobile_hero_dots') : null,
      mainAxisSize: MainAxisSize.min,
      children: List<Widget>.generate(widget.slides.length, (int i) {
        final selected = i == activeIndex;
        return GestureDetector(
          onTap: () => unawaited(
            _pageController.animateToPage(
              i,
              duration: const Duration(milliseconds: 240),
              curve: Curves.easeOutCubic,
            ),
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 3.0),
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 200),
              width: selected ? 20.0 : 6.0,
              height: 6.0,
              decoration: BoxDecoration(
                color: selected
                    ? Colors.white
                    : Colors.white.withValues(alpha: 0.42),
                borderRadius: SeaowShapes.fullRadius,
              ),
            ),
          ),
        );
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (widget.slides.isEmpty) {
      return const SizedBox.shrink();
    }
    final scheme = Theme.of(context).colorScheme;
    final activeIndex = _activeIndex.clamp(0, widget.slides.length - 1);

    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16.0),
      child: ClipRRect(
        borderRadius: SeaowShapes.xlRadius,
        clipBehavior: Clip.antiAlias,
        child: SizedBox(
          height: 276.0,
          child: PageView.builder(
            key: const ValueKey<String>('mobile_home_hero_pager'),
            controller: _pageController,
            itemCount: widget.slides.length,
            onPageChanged: (int idx) => setState(() => _activeIndex = idx),
            itemBuilder: (BuildContext context, int index) {
              final slide = widget.slides[index];
              final cleanTitle = sanitizeDisplayText(slide.title);
              final cleanSub = sanitizeDisplayText(slide.subtitle).trim();
              return GestureDetector(
                onTap: () => widget.onTapSlide(slide),
                child: Stack(
                  fit: StackFit.expand,
                  children: <Widget>[
                    SeaowArtwork(
                      coverUrl: slide.item.cover,
                      bridge: widget.bridge,
                      targetPixels: SeaowArtwork.cardBucketPx,
                      borderRadius: 0.0,
                      seedId: slide.item.id,
                      hue: slide.item.hue.toDouble(),
                      fit: BoxFit.cover,
                      semanticLabel: cleanTitle,
                    ),
                    const DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: LinearGradient(
                          begin: Alignment.topCenter,
                          end: Alignment.bottomCenter,
                          colors: <Color>[
                            Color(0x180C0A09),
                            Color(0x400C0A09),
                            Color(0xB8110D0B),
                            Color(0xEE120E0C),
                          ],
                          stops: <double>[0.0, 0.38, 0.68, 1.0],
                        ),
                      ),
                    ),
                    Align(
                      alignment: Alignment.bottomLeft,
                      child: Padding(
                        padding: const EdgeInsets.all(20.0),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Text(
                              sanitizeDisplayText(slide.eyebrow),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.sectionEyebrow.copyWith(
                                letterSpacing: 1.2,
                                color: Colors.white.withValues(alpha: 0.82),
                              ),
                            ),
                            const SizedBox(height: 4.0),
                            Text(
                              cleanTitle,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: SeaowTypography.heroTitle.copyWith(
                                color: Colors.white,
                              ),
                            ),
                            if (cleanSub.isNotEmpty) ...<Widget>[
                              const SizedBox(height: 4.0),
                              Text(
                                cleanSub,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: SeaowTypography.trackSubtitle.copyWith(
                                  fontWeight: FontWeight.w500,
                                  color: Colors.white.withValues(alpha: 0.84),
                                ),
                              ),
                            ],
                            const SizedBox(height: 14.0),
                            Row(
                              children: <Widget>[
                                Expanded(
                                  child: Row(
                                    children: <Widget>[
                                      Flexible(
                                        child: FilledButton(
                                          key: index == activeIndex
                                              ? const ValueKey<String>(
                                                  'mobile_hero_play_btn',
                                                )
                                              : null,
                                          onPressed: () => widget.onPlaySlide(
                                            slide,
                                            shuffle: false,
                                          ),
                                          style: FilledButton.styleFrom(
                                            minimumSize: const Size(0.0, 42.0),
                                            backgroundColor: scheme.primary,
                                            foregroundColor: scheme.onPrimary,
                                            shape: SeaowShapes.pillShape,
                                            padding: const EdgeInsets.symmetric(
                                              horizontal: 16.0,
                                              vertical: 10.0,
                                            ),
                                          ),
                                          child: Row(
                                            mainAxisSize: MainAxisSize.min,
                                            children: <Widget>[
                                              SeaowIcon(
                                                SeaowIcons.play,
                                                size: 18.0,
                                                color: scheme.onPrimary,
                                              ),
                                              const SizedBox(width: 8.0),
                                              Flexible(
                                                child: Text(
                                                  widget.strings.heroListenCta,
                                                  maxLines: 1,
                                                  overflow:
                                                      TextOverflow.ellipsis,
                                                  style: SeaowTypography
                                                      .pillButton
                                                      .copyWith(
                                                        fontWeight:
                                                            FontWeight.w700,
                                                        color: scheme.onPrimary,
                                                      ),
                                                ),
                                              ),
                                            ],
                                          ),
                                        ),
                                      ),
                                      const SizedBox(width: 10.0),
                                      Material(
                                        color: const Color(0x73161210),
                                        shape: CircleBorder(
                                          side: BorderSide(
                                            color: Colors.white.withValues(
                                              alpha: 0.24,
                                            ),
                                          ),
                                        ),
                                        clipBehavior: Clip.antiAlias,
                                        child: InkWell(
                                          key: index == activeIndex
                                              ? const ValueKey<String>(
                                                  'mobile_hero_shuffle_btn',
                                                )
                                              : null,
                                          customBorder: SeaowShapes.circleShape,
                                          onTap: () => widget.onPlaySlide(
                                            slide,
                                            shuffle: true,
                                          ),
                                          child: const SizedBox(
                                            width: 42.0,
                                            height: 42.0,
                                            child: Center(
                                              child: SeaowIcon(
                                                SeaowIcons.shuffle,
                                                size: 18.0,
                                                color: Colors.white,
                                              ),
                                            ),
                                          ),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                                if (widget.slides.length > 1) ...<Widget>[
                                  const SizedBox(width: 8.0),
                                  _buildPaginationDots(
                                    activeIndex,
                                    attachKey: index == activeIndex,
                                  ),
                                ],
                              ],
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}
