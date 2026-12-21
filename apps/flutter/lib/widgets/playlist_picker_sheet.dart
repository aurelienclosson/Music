import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/track.dart';
import '../theme/seaow_colors.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'seaow_icons.dart';

/// Shared playlist membership checklist and inline creator modal usable as
/// either a Mobile bottom sheet or a Desktop centered dialog.
class PlaylistPickerSheet extends StatefulWidget {
  const PlaylistPickerSheet({
    super.key,
    required this.strings,
    required this.trackTitle,
    this.trackArtist = '',
    required this.choices,
    required this.onToggleChoice,
    required this.onCreatePlaylistAndAdd,
    required this.onClose,
    this.loading = false,
    this.mutatingPlaylistId,
    this.creating = false,
    this.errorMessage,
    this.isDialog = false,
    this.initiallyShowCreateInput = false,
  });

  static const Key closeButtonKey = ValueKey<String>('playlist_picker_close');
  static const Key newToggleButtonKey = ValueKey<String>(
    'playlist_picker_new_toggle',
  );
  static const Key newInputKey = ValueKey<String>('playlist_picker_new_input');
  static const Key createCtaKey = ValueKey<String>(
    'playlist_picker_create_cta',
  );

  final SeaowStrings strings;
  final String trackTitle;
  final String trackArtist;
  final List<PlaylistChoice> choices;
  final ValueChanged<PlaylistChoice> onToggleChoice;
  final ValueChanged<String> onCreatePlaylistAndAdd;
  final VoidCallback onClose;
  final bool loading;
  final String? mutatingPlaylistId;
  final bool creating;
  final String? errorMessage;
  final bool isDialog;
  final bool initiallyShowCreateInput;

  @override
  State<PlaylistPickerSheet> createState() => _PlaylistPickerSheetState();
}

class _PlaylistPickerSheetState extends State<PlaylistPickerSheet> {
  late final TextEditingController _titleController = TextEditingController();
  late final FocusNode _titleFocusNode = FocusNode();
  late bool _showCreateField = widget.initiallyShowCreateInput;

  @override
  void initState() {
    super.initState();
    _titleController.addListener(_onDraftChanged);
  }

  void _onDraftChanged() {
    if (mounted) {
      setState(() {});
    }
  }

  @override
  void dispose() {
    _titleController.removeListener(_onDraftChanged);
    _titleController.dispose();
    _titleFocusNode.dispose();
    super.dispose();
  }

  void _openCreateInput() {
    setState(() {
      _showCreateField = true;
    });
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) {
        _titleFocusNode.requestFocus();
      }
    });
  }

  void _handleCreate() {
    final trimmed = sanitizeDisplayText(_titleController.text).trim();
    if (trimmed.isEmpty || widget.creating) {
      return;
    }
    _titleController.clear();
    if (!widget.initiallyShowCreateInput) {
      setState(() {
        _showCreateField = false;
      });
    }
    widget.onCreatePlaylistAndAdd(trimmed);
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final textTheme = Theme.of(context).textTheme;
    final s = widget.strings;
    final hasAnyMembership = widget.choices.any((c) => c.contains);
    final headerTitle = hasAnyMembership
        ? s.menuManagePlaylists
        : s.menuAddPlaylist;
    final cleanTrack = sanitizeDisplayText(widget.trackTitle).trim();
    final cleanArtist = sanitizeDisplayText(widget.trackArtist).trim();
    final trackSubtitle = cleanArtist.isNotEmpty
        ? '$cleanTrack \u{00B7} $cleanArtist'
        : cleanTrack;
    final cleanError = sanitizeNullableDisplayText(widget.errorMessage)?.trim();
    final canSubmitNew =
        !widget.creating &&
        sanitizeDisplayText(_titleController.text).trim().isNotEmpty;

    Widget creatorSection;
    if (!_showCreateField) {
      creatorSection = FilledButton.tonal(
        key: PlaylistPickerSheet.newToggleButtonKey,
        onPressed: widget.creating ? null : _openCreateInput,
        style: FilledButton.styleFrom(
          minimumSize: const Size(
            double.infinity,
            SeaowTypography.primaryCtaHeight,
          ),
          shape: SeaowShapes.roundedShape(SeaowShapes.lg),
          backgroundColor: scheme.primaryContainer,
          foregroundColor: scheme.onPrimaryContainer,
        ),
        child: Text(
          '+ ${s.libNewPlaylist}',
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
      );
    } else {
      creatorSection = Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          TextField(
            key: PlaylistPickerSheet.newInputKey,
            controller: _titleController,
            focusNode: _titleFocusNode,
            enabled: !widget.creating,
            textInputAction: TextInputAction.done,
            onSubmitted: (_) => _handleCreate(),
            decoration: InputDecoration(
              hintText: s.pickerNewPlaceholder,
              filled: true,
              fillColor: scheme.surfaceContainer,
              contentPadding: const EdgeInsets.symmetric(
                horizontal: 14.0,
                vertical: 12.0,
              ),
              border: OutlineInputBorder(
                borderRadius: SeaowShapes.mdRadius,
                borderSide: BorderSide(color: scheme.outlineVariant),
              ),
              enabledBorder: OutlineInputBorder(
                borderRadius: SeaowShapes.mdRadius,
                borderSide: BorderSide(color: scheme.outlineVariant),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: SeaowShapes.mdRadius,
                borderSide: BorderSide(color: scheme.primary, width: 1.5),
              ),
            ),
          ),
          const SizedBox(height: 8.0),
          Wrap(
            alignment: WrapAlignment.end,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: 8.0,
            runSpacing: 8.0,
            children: <Widget>[
              if (!widget.initiallyShowCreateInput)
                TextButton(
                  onPressed: widget.creating
                      ? null
                      : () {
                          _titleController.clear();
                          setState(() {
                            _showCreateField = false;
                          });
                        },
                  child: Text(s.commonCancel),
                ),
              FilledButton(
                key: PlaylistPickerSheet.createCtaKey,
                onPressed: canSubmitNew ? _handleCreate : null,
                style: FilledButton.styleFrom(
                  shape: SeaowShapes.pillShape,
                  minimumSize: const Size(0.0, 40.0),
                ),
                child: widget.creating
                    ? SizedBox.square(
                        dimension: 16.0,
                        child: CircularProgressIndicator(
                          strokeWidth: 2.0,
                          color: scheme.onPrimary,
                        ),
                      )
                    : Text(s.pickerCreateAdd),
              ),
            ],
          ),
        ],
      );
    }

    Widget listBody;
    if (widget.loading) {
      listBody = Padding(
        padding: const EdgeInsets.symmetric(vertical: 28.0),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            CircularProgressIndicator(color: scheme.primary),
            const SizedBox(height: 12.0),
            Text(
              s.pickerLoading,
              textAlign: TextAlign.center,
              style: textTheme.bodyMedium,
            ),
          ],
        ),
      );
    } else if (cleanError != null &&
        cleanError.isNotEmpty &&
        widget.choices.isEmpty) {
      listBody = Padding(
        padding: const EdgeInsets.symmetric(vertical: 20.0),
        child: Text(
          cleanError,
          textAlign: TextAlign.center,
          style: SeaowTypography.body.copyWith(color: scheme.error),
        ),
      );
    } else if (widget.choices.isEmpty) {
      listBody = Padding(
        padding: const EdgeInsets.symmetric(vertical: 20.0),
        child: Text(
          s.pickerEmpty,
          textAlign: TextAlign.center,
          style: textTheme.bodyMedium,
        ),
      );
    } else {
      listBody = ConstrainedBox(
        constraints: const BoxConstraints(maxHeight: 320.0),
        child: ScrollConfiguration(
          behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
          child: ListView.separated(
            shrinkWrap: true,
            itemCount: widget.choices.length,
            separatorBuilder: (BuildContext _, int _) =>
                const SizedBox(height: 6.0),
            itemBuilder: (BuildContext context, int index) {
              final choice = widget.choices[index];
              final busy = widget.mutatingPlaylistId == choice.id;
              final cleanChoiceTitle = sanitizeDisplayText(choice.title).trim();
              return Semantics(
                button: true,
                checked: choice.contains,
                label: cleanChoiceTitle,
                child: Material(
                  key: ValueKey<String>('playlist_choice_${choice.id}'),
                  color: choice.contains
                      ? scheme.secondaryContainer
                      : scheme.surfaceContainer,
                  borderRadius: SeaowShapes.lgRadius,
                  clipBehavior: Clip.antiAlias,
                  child: InkWell(
                    onTap: busy ? null : () => widget.onToggleChoice(choice),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(minHeight: 48.0),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 14.0,
                          vertical: 10.0,
                        ),
                        child: Row(
                          children: <Widget>[
                            Expanded(
                              child: Text(
                                cleanChoiceTitle,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: SeaowTypography.trackTitle.copyWith(
                                  color: choice.contains
                                      ? scheme.onSecondaryContainer
                                      : scheme.onSurface,
                                ),
                              ),
                            ),
                            const SizedBox(width: 12.0),
                            if (busy)
                              SizedBox.square(
                                dimension: 18.0,
                                child: CircularProgressIndicator(
                                  strokeWidth: 2.0,
                                  color: scheme.primary,
                                ),
                              )
                            else if (choice.contains)
                              const SeaowIcon(
                                SeaowIcons.playlistDone,
                                size: 20.0,
                              )
                            else
                              SeaowIcon(
                                SeaowIcons.playlistAdd,
                                size: 20.0,
                                color: scheme.onSurfaceVariant,
                              ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      );
    }

    Widget content = ScrollConfiguration(
      behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
      child: SingleChildScrollView(
        child: Padding(
          padding: EdgeInsets.fromLTRB(
            20.0,
            widget.isDialog ? 20.0 : 10.0,
            20.0,
            20.0,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              if (!widget.isDialog) ...<Widget>[
                Center(
                  child: Container(
                    width: 36.0,
                    height: 4.0,
                    decoration: BoxDecoration(
                      color: scheme.outlineVariant,
                      borderRadius: SeaowShapes.fullRadius,
                    ),
                  ),
                ),
                const SizedBox(height: 14.0),
              ],
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Expanded(
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: <Widget>[
                        Text(
                          headerTitle,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: textTheme.headlineSmall,
                        ),
                        if (trackSubtitle.isNotEmpty) ...<Widget>[
                          const SizedBox(height: 2.0),
                          Text(
                            trackSubtitle,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: textTheme.bodyMedium,
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: 12.0),
                  IconButton(
                    key: PlaylistPickerSheet.closeButtonKey,
                    onPressed: widget.onClose,
                    constraints: const BoxConstraints(
                      minWidth: SeaowTypography.minTouchTarget,
                      minHeight: SeaowTypography.minTouchTarget,
                    ),
                    style: IconButton.styleFrom(
                      backgroundColor: scheme.surfaceContainerHighest,
                      shape: SeaowShapes.circleShape,
                    ),
                    icon: SeaowIcon(
                      SeaowIcons.close,
                      size: 16.0,
                      color: scheme.onSurfaceVariant,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 16.0),
              creatorSection,
              const SizedBox(height: 14.0),
              listBody,
              if (cleanError != null &&
                  cleanError.isNotEmpty &&
                  widget.choices.isNotEmpty) ...<Widget>[
                const SizedBox(height: 10.0),
                Text(
                  cleanError,
                  style: SeaowTypography.trackSubtitle.copyWith(
                    color: scheme.error,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );

    if (!widget.isDialog) {
      content = SafeArea(top: false, child: content);
    }

    Widget surface = Material(
      color: scheme.surfaceContainerHigh,
      borderRadius: widget.isDialog
          ? SeaowShapes.xlRadius
          : SeaowShapes.sheetTopRadius,
      clipBehavior: Clip.antiAlias,
      child: content,
    );

    if (widget.isDialog) {
      surface = ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420.0),
        child: surface,
      );
    }

    return surface;
  }
}

/// Presents [PlaylistPickerSheet] as either a Mobile bottom sheet or a
/// Desktop centered dialog using canonical theme scrims.
Future<void> showPlaylistPickerModal({
  required BuildContext context,
  required WidgetBuilder builder,
  bool isDialog = false,
}) {
  final scrim = context.seaowColors.modalScrim;
  if (isDialog) {
    return showDialog<void>(
      context: context,
      barrierColor: scrim,
      builder: (BuildContext ctx) => Dialog(
        backgroundColor: Colors.transparent,
        elevation: 0.0,
        insetPadding: const EdgeInsets.all(24.0),
        child: builder(ctx),
      ),
    );
  }
  return showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    backgroundColor: Colors.transparent,
    barrierColor: scrim,
    builder: (BuildContext ctx) => Padding(
      padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(ctx).bottom),
      child: builder(ctx),
    ),
  );
}
