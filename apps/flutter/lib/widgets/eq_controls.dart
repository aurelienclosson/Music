import 'package:material_ui/material_ui.dart';

import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';

/// Shared sound quality, volume normalization, crossfade, and 10-band equalizer
/// control panel reusable across Mobile and Desktop settings.
class EqControls extends StatefulWidget {
  const EqControls({
    super.key,
    required this.strings,
    required this.audio,
    required this.activePreset,
    required this.onQualityChanged,
    required this.onNormalizeChanged,
    required this.onCrossfadeChanged,
    required this.onCrossfadeSecondsChanged,
    required this.onPresetSelected,
    required this.onBandChanged,
    required this.onResetEq,
    this.initiallyExpanded = true,
    this.collapsible = false,
    this.preferVerticalSliders,
  });

  static const Key qualitySegmentedKey = ValueKey<String>(
    'eq_quality_segmented',
  );
  static const Key normalizeSwitchKey = ValueKey<String>(
    'eq_normalize_switch',
  );
  static const Key crossfadeSwitchKey = ValueKey<String>(
    'eq_crossfade_switch',
  );
  static const Key crossfadeSliderKey = ValueKey<String>(
    'eq_crossfade_slider',
  );
  static const Key resetButtonKey = ValueKey<String>('eq_reset_button');
  static const Key expandToggleKey = ValueKey<String>('eq_expand_toggle');

  final SeaowStrings strings;
  final AudioSettings audio;
  final EqPresetId activePreset;
  final ValueChanged<StreamQuality> onQualityChanged;
  final ValueChanged<bool> onNormalizeChanged;
  final ValueChanged<bool> onCrossfadeChanged;
  final ValueChanged<int> onCrossfadeSecondsChanged;
  final ValueChanged<EqPresetId> onPresetSelected;
  final void Function(int bandIndex, double gainDb) onBandChanged;
  final VoidCallback onResetEq;
  final bool initiallyExpanded;
  final bool collapsible;
  final bool? preferVerticalSliders;

  /// Canonical compact frequency label (`31`, `62`, ..., `16k`).
  static String formatFrequencyLabel(int hz) =>
      hz >= 1000 ? '${hz ~/ 1000}k' : '$hz';

  /// Formatted integer gain label (`+6`, `0`, `-4`).
  static String formatGainLabel(double gainDb) {
    final rounded = gainDb.isFinite ? gainDb.clamp(-12.0, 12.0).round() : 0;
    return rounded > 0 ? '+$rounded' : '$rounded';
  }

  @override
  State<EqControls> createState() => _EqControlsState();
}

class _EqControlsState extends State<EqControls> {
  late bool _expanded = widget.initiallyExpanded;

  @override
  void didUpdateWidget(covariant EqControls oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!widget.collapsible && !_expanded) {
      _expanded = true;
    }
  }

  Widget _buildToggleRow(
    BuildContext context, {
    required Key switchKey,
    required String title,
    required String subtitle,
    required bool value,
    required ValueChanged<bool> onChanged,
  }) {
    final textTheme = Theme.of(context).textTheme;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: <Widget>[
        Expanded(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: <Widget>[
              Text(title, style: textTheme.titleSmall),
              const SizedBox(height: 2.0),
              Text(subtitle, style: textTheme.bodyMedium),
            ],
          ),
        ),
        const SizedBox(width: 12.0),
        Switch(key: switchKey, value: value, onChanged: onChanged),
      ],
    );
  }

  Widget _buildPresetChip(
    BuildContext context, {
    required Key chipKey,
    required EqPresetId preset,
    required String label,
  }) {
    final scheme = Theme.of(context).colorScheme;
    final selected = widget.activePreset == preset;
    return FilterChip(
      key: chipKey,
      selected: selected,
      showCheckmark: false,
      shape: SeaowShapes.pillShape,
      backgroundColor: scheme.surfaceContainerHigh,
      selectedColor: scheme.secondaryContainer,
      side: BorderSide(
        color: selected ? Colors.transparent : scheme.outlineVariant,
      ),
      labelStyle: SeaowTypography.pillButton.copyWith(
        fontSize: 13.0,
        color: selected ? scheme.onSecondaryContainer : scheme.onSurface,
      ),
      label: Text(label),
      onSelected: (_) => widget.onPresetSelected(preset),
    );
  }

  Widget _buildVerticalBands(BuildContext context, List<double> bands) {
    final scheme = Theme.of(context).colorScheme;
    final labelStyle = SeaowTypography.timestamp.copyWith(
      color: scheme.onSurfaceVariant,
    );
    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: List<Widget>.generate(AudioSettings.bandCount, (int i) {
        final hz = AudioSettings.bandFrequenciesHz[i];
        final rawGain = i < bands.length ? bands[i] : 0.0;
        final gain = rawGain.isFinite ? rawGain.clamp(-12.0, 12.0) : 0.0;
        return Expanded(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              Text(
                EqControls.formatGainLabel(gain),
                maxLines: 1,
                softWrap: false,
                style: labelStyle,
              ),
              SizedBox(
                height: 112.0,
                child: RotatedBox(
                  quarterTurns: 3,
                  child: Slider(
                    key: ValueKey<String>('eq_band_$i'),
                    value: gain,
                    min: -12.0,
                    max: 12.0,
                    divisions: 48,
                    onChanged: (double v) => widget.onBandChanged(i, v),
                  ),
                ),
              ),
              Text(
                EqControls.formatFrequencyLabel(hz),
                maxLines: 1,
                softWrap: false,
                style: labelStyle,
              ),
            ],
          ),
        );
      }),
    );
  }

  Widget _buildHorizontalBands(BuildContext context, List<double> bands) {
    final scheme = Theme.of(context).colorScheme;
    final labelStyle = SeaowTypography.timestamp.copyWith(
      color: scheme.onSurfaceVariant,
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: List<Widget>.generate(AudioSettings.bandCount, (int i) {
        final hz = AudioSettings.bandFrequenciesHz[i];
        final rawGain = i < bands.length ? bands[i] : 0.0;
        final gain = rawGain.isFinite ? rawGain.clamp(-12.0, 12.0) : 0.0;
        return Row(
          children: <Widget>[
            SizedBox(
              width: 46.0,
              child: Text(
                EqControls.formatFrequencyLabel(hz),
                maxLines: 1,
                overflow: TextOverflow.fade,
                softWrap: false,
                style: labelStyle,
              ),
            ),
            Expanded(
              child: Slider(
                key: ValueKey<String>('eq_band_$i'),
                value: gain,
                min: -12.0,
                max: 12.0,
                divisions: 48,
                onChanged: (double v) => widget.onBandChanged(i, v),
              ),
            ),
            SizedBox(
              width: 42.0,
              child: Text(
                EqControls.formatGainLabel(gain),
                textAlign: TextAlign.end,
                maxLines: 1,
                softWrap: false,
                style: labelStyle,
              ),
            ),
          ],
        );
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final textTheme = Theme.of(context).textTheme;
    final s = widget.strings;
    final audio = widget.audio;

    final sliderTheme = SliderTheme.of(context).copyWith(
      activeTrackColor: scheme.primary,
      inactiveTrackColor: scheme.surfaceContainerHighest,
      thumbColor: scheme.primary,
      overlayColor: scheme.primary.withValues(alpha: 0.16),
      trackHeight: 4.0,
    );

    final showSliders = !widget.collapsible || _expanded;

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Text(s.soundQuality, style: textTheme.titleSmall),
        const SizedBox(height: 8.0),
        SizedBox(
          width: double.infinity,
          child: SegmentedButton<StreamQuality>(
            key: EqControls.qualitySegmentedKey,
            showSelectedIcon: false,
            selected: <StreamQuality>{audio.quality},
            onSelectionChanged: (Set<StreamQuality> selection) {
              if (selection.isNotEmpty) {
                widget.onQualityChanged(selection.first);
              }
            },
            style: SegmentedButton.styleFrom(
              backgroundColor: scheme.surfaceContainerHigh,
              foregroundColor: scheme.onSurfaceVariant,
              selectedBackgroundColor: scheme.secondaryContainer,
              selectedForegroundColor: scheme.onSecondaryContainer,
              side: BorderSide(color: scheme.outlineVariant),
            ),
            segments: <ButtonSegment<StreamQuality>>[
              ButtonSegment<StreamQuality>(
                value: StreamQuality.low,
                label: Text(
                  s.qualityLow,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  softWrap: false,
                ),
              ),
              ButtonSegment<StreamQuality>(
                value: StreamQuality.normal,
                label: Text(
                  s.qualityNormal,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  softWrap: false,
                ),
              ),
              ButtonSegment<StreamQuality>(
                value: StreamQuality.high,
                label: Text(
                  s.qualityHigh,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  softWrap: false,
                ),
              ),
            ],
          ),
        ),
        const SizedBox(height: 16.0),
        _buildToggleRow(
          context,
          switchKey: EqControls.normalizeSwitchKey,
          title: s.soundNormalize,
          subtitle: s.soundNormalizeSub,
          value: audio.normalize,
          onChanged: widget.onNormalizeChanged,
        ),
        const SizedBox(height: 12.0),
        _buildToggleRow(
          context,
          switchKey: EqControls.crossfadeSwitchKey,
          title: s.soundCrossfade,
          subtitle: s.soundCrossfadeSub,
          value: audio.crossfade,
          onChanged: widget.onCrossfadeChanged,
        ),
        if (audio.crossfade) ...<Widget>[
          const SizedBox(height: 6.0),
          SliderTheme(
            data: sliderTheme,
            child: Row(
              children: <Widget>[
                Expanded(
                  child: Slider(
                    key: EqControls.crossfadeSliderKey,
                    value: audio.crossfadeSeconds.toDouble().clamp(1.0, 12.0),
                    min: 1.0,
                    max: 12.0,
                    divisions: 11,
                    onChanged: (double v) =>
                        widget.onCrossfadeSecondsChanged(v.round()),
                  ),
                ),
                const SizedBox(width: 8.0),
                Text(
                  '${audio.crossfadeSeconds} s',
                  style: SeaowTypography.timestamp.copyWith(
                    color: scheme.onSurfaceVariant,
                  ),
                ),
              ],
            ),
          ),
        ],
        const SizedBox(height: 16.0),
        Row(
          children: <Widget>[
            Expanded(
              child: Text(
                s.soundEq,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: textTheme.titleSmall,
              ),
            ),
            const SizedBox(width: 8.0),
            FilledButton.tonal(
              key: EqControls.resetButtonKey,
              onPressed: widget.onResetEq,
              style: FilledButton.styleFrom(
                shape: SeaowShapes.pillShape,
                minimumSize: const Size(0.0, 36.0),
                padding: const EdgeInsets.symmetric(
                  horizontal: 14.0,
                  vertical: 6.0,
                ),
              ),
              child: Text(s.soundEqReset),
            ),
          ],
        ),
        const SizedBox(height: 10.0),
        Wrap(
          spacing: 8.0,
          runSpacing: 8.0,
          children: <Widget>[
            _buildPresetChip(
              context,
              chipKey: const ValueKey<String>('eq_preset_flat'),
              preset: EqPresetId.flat,
              label: s.eqPresetFlat,
            ),
            _buildPresetChip(
              context,
              chipKey: const ValueKey<String>('eq_preset_bass'),
              preset: EqPresetId.bass,
              label: s.eqPresetBass,
            ),
            _buildPresetChip(
              context,
              chipKey: const ValueKey<String>('eq_preset_treble'),
              preset: EqPresetId.treble,
              label: s.eqPresetTreble,
            ),
            _buildPresetChip(
              context,
              chipKey: const ValueKey<String>('eq_preset_vocal'),
              preset: EqPresetId.vocal,
              label: s.eqPresetVocal,
            ),
            if (widget.collapsible)
              FilterChip(
                key: EqControls.expandToggleKey,
                selected: _expanded,
                showCheckmark: false,
                shape: SeaowShapes.pillShape,
                backgroundColor: scheme.surfaceContainerHigh,
                selectedColor: scheme.primaryContainer,
                side: BorderSide(
                  color: _expanded ? Colors.transparent : scheme.outlineVariant,
                ),
                labelStyle: SeaowTypography.pillButton.copyWith(
                  fontSize: 13.0,
                  color: _expanded
                      ? scheme.onPrimaryContainer
                      : scheme.onSurface,
                ),
                label: Text(_expanded ? s.soundEqHide : s.soundEq),
                onSelected: (bool next) {
                  setState(() {
                    _expanded = next;
                  });
                },
              ),
          ],
        ),
        if (showSliders) ...<Widget>[
          const SizedBox(height: 14.0),
          SliderTheme(
            data: sliderTheme,
            child: LayoutBuilder(
              builder: (BuildContext context, BoxConstraints constraints) {
                final scaledLabel = MediaQuery.textScalerOf(context).scale(11.0);
                final useVertical =
                    widget.preferVerticalSliders ??
                    (constraints.maxWidth >= 440.0 && scaledLabel <= 13.5);
                return useVertical
                    ? _buildVerticalBands(context, audio.bandsDb)
                    : _buildHorizontalBands(context, audio.bandsDb);
              },
            ),
          ),
          const SizedBox(height: 8.0),
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: <Widget>[
              Flexible(
                child: Text(
                  s.eqBass,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: textTheme.bodySmall,
                ),
              ),
              Flexible(
                child: Text(
                  s.eqMid,
                  textAlign: TextAlign.center,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: textTheme.bodySmall,
                ),
              ),
              Flexible(
                child: Text(
                  s.eqTreble,
                  textAlign: TextAlign.end,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: textTheme.bodySmall,
                ),
              ),
            ],
          ),
        ],
      ],
    );
  }
}
