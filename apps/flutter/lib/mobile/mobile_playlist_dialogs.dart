import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../theme/seaow_shapes.dart';
import '../theme/seaow_typography.dart';
import 'mobile_browse_widgets.dart';

/// Dialog for creating a new user playlist with title, description, and
/// privacy selector.
class MobileCreatePlaylistDialog extends StatefulWidget {
  const MobileCreatePlaylistDialog({
    super.key,
    required this.strings,
    required this.onCreate,
  });

  final SeaowStrings strings;
  final Future<String?> Function({
    required String title,
    required String description,
    required String privacy,
  })
  onCreate;

  @override
  State<MobileCreatePlaylistDialog> createState() =>
      _MobileCreatePlaylistDialogState();
}

class _MobileCreatePlaylistDialogState
    extends State<MobileCreatePlaylistDialog> {
  final TextEditingController _titleController = TextEditingController();
  final TextEditingController _descController = TextEditingController();
  String _privacy = 'PRIVATE';
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _titleController.addListener(_onChanged);
  }

  void _onChanged() {
    if (mounted) {
      setState(() {});
    }
  }

  @override
  void dispose() {
    _titleController.removeListener(_onChanged);
    _titleController.dispose();
    _descController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final title = sanitizeDisplayText(_titleController.text).trim();
    if (title.isEmpty || _saving) {
      return;
    }
    setState(() => _saving = true);
    final createdId = await widget.onCreate(
      title: title,
      description: sanitizeDisplayText(_descController.text).trim(),
      privacy: _privacy,
    );
    if (!mounted) {
      return;
    }
    if (createdId != null) {
      Navigator.of(context).pop();
    } else {
      setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final s = widget.strings;
    final canSubmit =
        sanitizeDisplayText(_titleController.text).trim().isNotEmpty &&
        !_saving;
    final options = <({String code, String label})>[
      (code: 'PRIVATE', label: s.privacyPrivate),
      (code: 'UNLISTED', label: s.privacyUnlisted),
      (code: 'PUBLIC', label: s.privacyPublic),
    ];

    return AlertDialog(
      key: const ValueKey<String>('mobile_create_playlist_dialog'),
      backgroundColor: scheme.surfaceContainerHigh,
      shape: SeaowShapes.roundedShape(SeaowShapes.xl),
      title: Text(
        s.playlistNewTitle,
        style: SeaowTypography.sectionTitle.copyWith(color: scheme.onSurface),
      ),
      content: ScrollConfiguration(
        behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              TextField(
                key: const ValueKey<String>('mobile_create_playlist_input'),
                controller: _titleController,
                autofocus: true,
                textInputAction: TextInputAction.next,
                decoration: InputDecoration(
                  hintText: s.playlistTitlePlaceholder,
                ),
              ),
              const SizedBox(height: 12.0),
              TextField(
                key: const ValueKey<String>('mobile_create_playlist_desc'),
                controller: _descController,
                textInputAction: TextInputAction.done,
                onSubmitted: (_) => unawaited(_submit()),
                decoration: InputDecoration(
                  hintText: s.playlistDescPlaceholder,
                ),
              ),
              const SizedBox(height: 14.0),
              Wrap(
                spacing: 8.0,
                runSpacing: 8.0,
                children: options
                    .map(
                      (opt) => MobilePillChip(
                        key: ValueKey<String>(
                          'mobile_create_privacy_${opt.code.toLowerCase()}',
                        ),
                        label: opt.label,
                        active: _privacy == opt.code,
                        inactiveColor: scheme.surfaceContainer,
                        onTap: () => setState(() => _privacy = opt.code),
                      ),
                    )
                    .toList(growable: false),
              ),
            ],
          ),
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(),
          child: Text(s.commonCancel),
        ),
        FilledButton(
          key: const ValueKey<String>('mobile_create_playlist_confirm'),
          onPressed: canSubmit ? () => unawaited(_submit()) : null,
          child: Text(_saving ? s.commonSaving : s.playlistCreateCta),
        ),
      ],
    );
  }
}

/// Dialog for renaming or editing an existing user playlist.
class MobileRenamePlaylistDialog extends StatefulWidget {
  const MobileRenamePlaylistDialog({
    super.key,
    required this.strings,
    required this.initialTitle,
    required this.initialDescription,
    required this.onSave,
  });

  final SeaowStrings strings;
  final String initialTitle;
  final String initialDescription;
  final Future<bool> Function(String title, String description) onSave;

  @override
  State<MobileRenamePlaylistDialog> createState() =>
      _MobileRenamePlaylistDialogState();
}

class _MobileRenamePlaylistDialogState
    extends State<MobileRenamePlaylistDialog> {
  late final TextEditingController _titleController;
  late final TextEditingController _descController;
  bool _saving = false;

  @override
  void initState() {
    super.initState();
    _titleController = TextEditingController(text: widget.initialTitle);
    _descController = TextEditingController(
      text: sanitizeCollectionDescription(widget.initialDescription),
    );
    _titleController.addListener(_onChanged);
  }

  void _onChanged() {
    if (mounted) {
      setState(() {});
    }
  }

  @override
  void dispose() {
    _titleController.removeListener(_onChanged);
    _titleController.dispose();
    _descController.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final trimmed = sanitizeDisplayText(_titleController.text).trim();
    if (trimmed.isEmpty || _saving) {
      return;
    }
    setState(() => _saving = true);
    final ok = await widget.onSave(
      trimmed,
      sanitizeDisplayText(_descController.text).trim(),
    );
    if (!mounted) {
      return;
    }
    if (ok) {
      Navigator.of(context).pop();
    } else {
      setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final s = widget.strings;
    final canSave =
        sanitizeDisplayText(_titleController.text).trim().isNotEmpty &&
        !_saving;

    return AlertDialog(
      key: const ValueKey<String>('mobile_rename_playlist_dialog'),
      backgroundColor: scheme.surfaceContainerHigh,
      shape: SeaowShapes.roundedShape(SeaowShapes.xl),
      title: Text(
        s.playlistEditTitle,
        style: SeaowTypography.sectionTitle.copyWith(color: scheme.onSurface),
      ),
      content: ScrollConfiguration(
        behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: <Widget>[
              TextField(
                key: const ValueKey<String>('mobile_rename_playlist_input'),
                controller: _titleController,
                autofocus: true,
                decoration: InputDecoration(
                  hintText: s.playlistTitlePlaceholder,
                ),
              ),
              const SizedBox(height: 12.0),
              TextField(
                controller: _descController,
                decoration: InputDecoration(
                  hintText: s.playlistDescPlaceholder,
                ),
              ),
            ],
          ),
        ),
      ),
      actions: <Widget>[
        TextButton(
          onPressed: _saving ? null : () => Navigator.of(context).pop(),
          child: Text(s.commonCancel),
        ),
        FilledButton(
          key: const ValueKey<String>('mobile_rename_playlist_confirm'),
          onPressed: canSave ? () => unawaited(_submit()) : null,
          child: Text(_saving ? s.commonSaving : s.playlistSaveCta),
        ),
      ],
    );
  }
}

/// Custom vector painter for the opposing vertical sort arrows (`⇅`).
class MobileSortArrowsPainter extends CustomPainter {
  const MobileSortArrowsPainter({required this.color});

  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = size.width * 0.11
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final lx = size.width * 0.32;
    final rx = size.width * 0.68;
    final ty = size.height * 0.20;
    final by = size.height * 0.80;
    final tip = size.width * 0.16;
    canvas.drawPath(
      Path()
        ..moveTo(lx, by)
        ..lineTo(lx, ty)
        ..moveTo(lx - tip, ty + tip)
        ..lineTo(lx, ty)
        ..lineTo(lx + tip, ty + tip)
        ..moveTo(rx, ty)
        ..lineTo(rx, by)
        ..moveTo(rx - tip, by - tip)
        ..lineTo(rx, by)
        ..lineTo(rx + tip, by - tip),
      paint,
    );
  }

  @override
  bool shouldRepaint(covariant MobileSortArrowsPainter oldDelegate) =>
      oldDelegate.color != color;
}
