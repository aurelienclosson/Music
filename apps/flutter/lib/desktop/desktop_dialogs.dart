import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../models/track.dart';
import '../state/app_controller.dart';
import '../state/library_controller.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import '../widgets/playlist_picker_sheet.dart';
import 'desktop_nav_models.dart';

/// Opens the shared [PlaylistPickerSheet] in Desktop dialog mode.
Future<void> showDesktopPlaylistPicker({
  required BuildContext context,
  required AppController controller,
  required TrackItem track,
}) async {
  unawaited(controller.library.loadPlaylistsForTrack(track.id));
  await showPlaylistPickerModal(
    context: context,
    isDialog: true,
    builder: (BuildContext dialogContext) {
      return ListenableBuilder(
        listenable: Listenable.merge(<Listenable>[
          controller.library,
          controller.settings,
        ]),
        builder: (BuildContext context, Widget? child) {
          final library = controller.library;
          return PlaylistPickerSheet(
            strings: controller.strings,
            trackTitle: track.title,
            trackArtist: track.artist,
            choices: library.pickerChoices,
            loading: library.pickerLoading,
            errorMessage: library.errorMessage,
            isDialog: true,
            onClose: () => Navigator.of(dialogContext).pop(),
            onToggleChoice: (PlaylistChoice choice) async {
              await library.toggleTrackInPlaylist(
                playlistId: choice.id,
                videoId: track.id,
                add: !choice.contains,
                setVideoId: track.setVideoId,
              );
            },
            onCreatePlaylistAndAdd: (String title) async {
              final created = await library.createPlaylist(
                title: title,
                initialVideoId: track.id,
              );
              if (created != null) {
                await library.loadPlaylistsForTrack(track.id);
              }
            },
          );
        },
      );
    },
  );
}

/// Shows the contextual track overflow menu on Desktop.
Future<void> showDesktopTrackOverflowMenu({
  required BuildContext context,
  required AppController controller,
  required TrackItem track,
  required Offset globalPosition,
  required DesktopShellActions actions,
}) async {
  final strings = controller.strings;
  final library = controller.library;
  final isLiked = track.isLiked || library.isLiked(track.id);
  final isOffline = track.isOffline || library.isDownloaded(track.id);
  final isDownloading = library.isDownloading(track.id);

  final selected = await showMenu<String>(
    context: context,
    position: RelativeRect.fromLTRB(
      globalPosition.dx - 200.0,
      globalPosition.dy,
      globalPosition.dx,
      globalPosition.dy + 1.0,
    ),
    items: <PopupMenuEntry<String>>[
      PopupMenuItem<String>(
        value: 'play_next',
        child: Text(strings.menuPlayNext),
      ),
      PopupMenuItem<String>(
        value: 'add_queue',
        child: Text(strings.menuAddQueue),
      ),
      PopupMenuItem<String>(
        value: 'playlist',
        child: Text(strings.menuAddPlaylist),
      ),
      PopupMenuItem<String>(
        value: 'like',
        child: Text(isLiked ? strings.menuRemoveLiked : strings.menuAddLiked),
      ),
      PopupMenuItem<String>(
        value: 'download',
        enabled: !isDownloading,
        child: Text(
          isDownloading
              ? strings.menuDownloading
              : (isOffline ? strings.menuRemoveDownload : strings.menuDownload),
        ),
      ),
      if (track.albumId != null && track.albumId!.isNotEmpty)
        PopupMenuItem<String>(value: 'album', child: Text(strings.menuGoAlbum)),
      if (track.artistId != null && track.artistId!.isNotEmpty)
        PopupMenuItem<String>(
          value: 'artist',
          child: Text(strings.menuGoArtist),
        ),
    ],
  );

  switch (selected) {
    case 'play_next':
      controller.player.playNext(track);
    case 'add_queue':
      controller.player.addToQueue(track);
    case 'playlist':
      actions.onOpenPlaylistPicker(track);
    case 'like':
      unawaited(library.toggleLike(track));
    case 'download':
      if (isOffline) {
        unawaited(library.removeOfflineTrack(track.id));
      } else {
        unawaited(library.downloadTrack(track));
      }
    case 'album':
      if (track.albumId != null) {
        actions.onOpenCollection(
          id: track.albumId!,
          kind: 'album',
          seedTitle: track.album,
          seedCover: track.cover,
        );
      }
    case 'artist':
      if (track.artistId != null) {
        actions.onOpenArtist(
          id: track.artistId!,
          seedName: track.artist,
          seedCover: track.cover,
        );
      }
  }
}

/// Shows the Create or Edit Playlist dialog with State-owned controllers so
/// exit animations never touch disposed `TextEditingController` instances.
Future<void> showDesktopPlaylistFormDialog({
  required BuildContext context,
  required AppController controller,
  String? playlistId,
  String initialTitle = '',
  String initialDescription = '',
}) {
  return showDialog<void>(
    context: context,
    builder: (BuildContext dialogContext) => _DesktopPlaylistFormDialog(
      controller: controller,
      playlistId: playlistId,
      initialTitle: initialTitle,
      initialDescription: initialDescription,
    ),
  );
}

class _DesktopPlaylistFormDialog extends StatefulWidget {
  const _DesktopPlaylistFormDialog({
    required this.controller,
    required this.playlistId,
    required this.initialTitle,
    required this.initialDescription,
  });

  final AppController controller;
  final String? playlistId;
  final String initialTitle;
  final String initialDescription;

  @override
  State<_DesktopPlaylistFormDialog> createState() =>
      _DesktopPlaylistFormDialogState();
}

class _DesktopPlaylistFormDialogState
    extends State<_DesktopPlaylistFormDialog> {
  late final TextEditingController _titleCtrl;
  late final TextEditingController _descCtrl;
  String _privacy = 'PRIVATE';
  bool _busy = false;
  String? _errorText;

  bool get _isEdit =>
      widget.playlistId != null && widget.playlistId!.isNotEmpty;

  @override
  void initState() {
    super.initState();
    _titleCtrl = TextEditingController(text: widget.initialTitle);
    _descCtrl = TextEditingController(
      text: sanitizeCollectionDescription(widget.initialDescription),
    );
  }

  @override
  void dispose() {
    _titleCtrl.dispose();
    _descCtrl.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final cleanTitle = _titleCtrl.text.trim();
    if (cleanTitle.isEmpty || _busy) {
      return;
    }
    setState(() {
      _busy = true;
      _errorText = null;
    });
    bool ok;
    if (_isEdit) {
      ok = await widget.controller.library.updatePlaylist(
        playlistId: widget.playlistId!,
        title: cleanTitle,
        description: _descCtrl.text.trim(),
      );
    } else {
      final id = await widget.controller.library.createPlaylist(
        title: cleanTitle,
        description: _descCtrl.text.trim(),
        privacy: _privacy,
      );
      ok = id != null;
    }
    if (!mounted) {
      return;
    }
    if (ok) {
      Navigator.of(context).pop();
    } else {
      setState(() {
        _busy = false;
        _errorText =
            widget.controller.library.errorMessage ??
            widget.controller.strings.errorGeneric;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.controller.settings,
      builder: (BuildContext context, Widget? child) {
        final strings = widget.controller.strings;
        final scheme = Theme.of(context).colorScheme;
        return AlertDialog(
          shape: const RoundedRectangleBorder(
            borderRadius: SeaowShapes.xlRadius,
          ),
          title: Text(
            _isEdit ? strings.playlistEditTitle : strings.playlistNewTitle,
          ),
          content: SizedBox(
            width: 380.0,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                TextField(
                  key: const ValueKey<String>('desktop_playlist_title_input'),
                  controller: _titleCtrl,
                  autofocus: true,
                  maxLength: 120,
                  decoration: InputDecoration(
                    counterText: '',
                    hintText: strings.playlistTitlePlaceholder,
                  ),
                  onChanged: (_) => setState(() {}),
                  onSubmitted: (_) {
                    unawaited(_submit());
                  },
                ),
                const SizedBox(height: 12.0),
                TextField(
                  key: const ValueKey<String>('desktop_playlist_desc_input'),
                  controller: _descCtrl,
                  maxLength: 400,
                  maxLines: 3,
                  decoration: InputDecoration(
                    counterText: '',
                    hintText: strings.playlistDescPlaceholder,
                  ),
                ),
                if (!_isEdit) ...<Widget>[
                  const SizedBox(height: 12.0),
                  Wrap(
                    spacing: 8.0,
                    runSpacing: 8.0,
                    children: <(String, String)>[
                      ('PRIVATE', strings.privacyPrivate),
                      ('UNLISTED', strings.privacyUnlisted),
                      ('PUBLIC', strings.privacyPublic),
                    ]
                        .map(
                          ((String, String) opt) => ChoiceChip(
                            label: Text(opt.$2),
                            selected: _privacy == opt.$1,
                            onSelected: (_) {
                              setState(() => _privacy = opt.$1);
                            },
                          ),
                        )
                        .toList(growable: false),
                  ),
                ],
                if (_errorText != null && _errorText!.isNotEmpty) ...<Widget>[
                  const SizedBox(height: 8.0),
                  Text(
                    _errorText!,
                    style: SeaowTypography.trackSubtitle.copyWith(
                      color: scheme.error,
                    ),
                  ),
                ],
              ],
            ),
          ),
          actions: <Widget>[
            TextButton(
              onPressed: _busy ? null : () => Navigator.of(context).pop(),
              child: Text(strings.commonCancel),
            ),
            FilledButton(
              onPressed: (_busy || _titleCtrl.text.trim().isEmpty)
                  ? null
                  : () {
                      unawaited(_submit());
                    },
              style: FilledButton.styleFrom(shape: SeaowShapes.pillShape),
              child: Text(
                _busy
                    ? strings.commonSaving
                    : (_isEdit
                          ? strings.playlistSaveCta
                          : strings.playlistCreateCta),
              ),
            ),
          ],
        );
      },
    );
  }
}

/// Shows delete playlist confirmation dialog quoting the playlist title and
/// surfacing any backend error cleanly without premature dismissal.
Future<bool> showDesktopDeletePlaylistDialog({
  required BuildContext context,
  required AppController controller,
  required String playlistId,
  required String playlistTitle,
}) async {
  var deleting = false;
  var deleted = false;
  String? errorText;
  await showDialog<void>(
    context: context,
    builder: (BuildContext dialogContext) {
      return StatefulBuilder(
        builder: (BuildContext context, StateSetter setModalState) {
          final strings = controller.strings;
          final scheme = Theme.of(context).colorScheme;
          return AlertDialog(
            shape: const RoundedRectangleBorder(
              borderRadius: SeaowShapes.xlRadius,
            ),
            title: Text(strings.deletePlaylistTitle),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  '${strings.deletePlaylistConfirmPrefix} « $playlistTitle » ${strings.deletePlaylistConfirmSuffix}',
                ),
                if (errorText != null && errorText!.isNotEmpty) ...<Widget>[
                  const SizedBox(height: 8.0),
                  Text(
                    errorText!,
                    style: SeaowTypography.trackSubtitle.copyWith(
                      color: scheme.error,
                    ),
                  ),
                ],
              ],
            ),
            actions: <Widget>[
              TextButton(
                onPressed: deleting
                    ? null
                    : () => Navigator.of(dialogContext).pop(),
                child: Text(strings.commonCancel),
              ),
              FilledButton(
                onPressed: deleting
                    ? null
                    : () async {
                        setModalState(() {
                          deleting = true;
                          errorText = null;
                        });
                        final ok = await controller.library.deletePlaylist(
                          playlistId,
                        );
                        deleted = ok;
                        if (dialogContext.mounted) {
                          if (ok) {
                            Navigator.of(dialogContext).pop();
                          } else {
                            setModalState(() {
                              deleting = false;
                              errorText =
                                  controller.library.errorMessage ??
                                  strings.errorGeneric;
                            });
                          }
                        }
                      },
                style: FilledButton.styleFrom(
                  backgroundColor: scheme.error,
                  foregroundColor: scheme.onError,
                  shape: SeaowShapes.pillShape,
                ),
                child: Text(
                  deleting ? strings.commonDeleting : strings.deletePlaylistCta,
                ),
              ),
            ],
          );
        },
      );
    },
  );
  return deleted;
}
