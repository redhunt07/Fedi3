/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mime/mime.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/media_upload_service.dart';
import '../../state/app_state.dart';
import '../../utils/mfm_codec.dart';
import '../widgets/media_note_recorder.dart';

bool get _canPublishVisual => Platform.isAndroid || Platform.isIOS;

class VisualComposer extends StatefulWidget {
  const VisualComposer({super.key, required this.appState, required this.kind});
  final AppState appState;
  final String kind;

  @override
  State<VisualComposer> createState() => _VisualComposerState();
}

class _VisualComposerState extends State<VisualComposer> with BusyScreen {
  final _caption = TextEditingController();
  XFile? _file;
  bool _busy = false;
  bool _sensitive = false;
  String? _error;
  String? _mediaId;
  String? _recordedPath;

  bool get _story => widget.kind == 'story';

  @override
  void dispose() {
    _caption.dispose();
    _deleteRecording();
    super.dispose();
  }

  void _deleteRecording() {
    final path = _recordedPath;
    _recordedPath = null;
    if (path != null) {
      unawaited(File(path).delete().then<void>((_) {}, onError: (Object _) {}));
    }
  }

  Future<void> _pick({bool camera = false}) async {
    if (_busy || !_canPublishVisual) return;
    try {
      XFile? file;
      if (camera) {
        final path = await showDialog<String>(
            context: context,
            barrierDismissible: false,
            builder: (_) => const MediaNoteRecorder(video: true));
        if (path != null) file = XFile(path);
      } else {
        file = await openFile(acceptedTypeGroups: [
          XTypeGroup(label: 'Media', mimeTypes: [
            if (_story) 'image/*',
            'video/*',
          ], uniformTypeIdentifiers: [
            if (_story) 'public.image',
            'public.movie',
          ]),
        ]);
      }
      if (file == null || !mounted) return;
      final mime = lookupMimeType(file.name) ?? file.mimeType ?? '';
      if (!mime.startsWith('video/') &&
          !(_story && mime.startsWith('image/'))) {
        if (camera) await File(file.path).delete();
        if (mounted) {
          setState(
              () => _error = context.l10n.composeErrInvalidMediaType(mime));
        }
        return;
      }
      _deleteRecording();
      setState(() {
        _file = file;
        _recordedPath = camera ? file!.path : null;
        _mediaId = null;
        _error = null;
      });
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _publish() async {
    final file = _file;
    final cfg = widget.appState.config;
    if (!_canPublishVisual ||
        _busy ||
        file == null ||
        cfg == null ||
        !widget.appState.isRunning) {
      return;
    }
    final fileTooLarge = context.l10n.visualFileTooLarge;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final api = CoreApi(config: cfg);
      if (_mediaId == null) {
        if (await file.length() > 20 * 1024 * 1024) {
          throw StateError(fileTooLarge);
        }
        final result = await MediaUploadService.upload(api,
            bytes: await file.readAsBytes(), filename: file.name);
        _mediaId = result['id'] as String?;
      }
      if (_mediaId == null || _mediaId!.isEmpty) {
        throw StateError('Missing media ID');
      }
      await api.postNote(
        content: MfmCodec.toHtml(_caption.text.trim()),
        public: true,
        mediaIds: [_mediaId!],
        sensitive: _sensitive,
        visualKind: widget.kind,
      );
      if (mounted) {
        setState(() => _busy = false);
        Navigator.of(context).pop(true);
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final file = _file;
    final mime =
        file == null ? '' : (lookupMimeType(file.name) ?? file.mimeType ?? '');
    return PopScope(
      canPop: !_busy,
      child: Scaffold(
        appBar: AppBar(
          title: Text(_story ? l.visualNewStory : l.visualNewReel),
          actions: [
            // Same place as the post composer: one publish button, always
            // visible above the keyboard.
            Padding(
              padding: const EdgeInsets.only(right: 12),
              child: FilledButton.icon(
                onPressed: _busy || file == null ? null : _publish,
                style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 40),
                    padding: const EdgeInsets.symmetric(horizontal: 18)),
                icon: const Icon(Icons.send_rounded, size: 18),
                label: Text(l.composePost),
              ),
            ),
          ],
        ),
        body: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 420),
                child: AspectRatio(
                  aspectRatio: 9 / 16,
                  child: Material(
                    color: scheme.surfaceContainerHighest,
                    clipBehavior: Clip.antiAlias,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(20),
                      side: BorderSide(color: scheme.outlineVariant),
                    ),
                    child: InkWell(
                      onTap: _busy ? null : () => _pick(),
                      child: file != null && mime.startsWith('image/')
                          ? Image.file(File(file.path), fit: BoxFit.cover)
                          : Padding(
                              padding: const EdgeInsets.all(20),
                              child: Column(
                                mainAxisAlignment: MainAxisAlignment.center,
                                children: [
                                  Icon(
                                    file == null
                                        ? Icons.add_photo_alternate_outlined
                                        : Icons.movie_outlined,
                                    size: 48,
                                    color: scheme.primary,
                                  ),
                                  const SizedBox(height: 12),
                                  Text(
                                    file?.name ??
                                        (_story
                                            ? l.visualPickStoryHint
                                            : l.visualPickReelHint),
                                    textAlign: TextAlign.center,
                                    maxLines: 3,
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                ],
                              ),
                            ),
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                Expanded(
                  child: OutlinedButton.icon(
                      onPressed: _busy ? null : () => _pick(),
                      icon: const Icon(Icons.photo_library_outlined),
                      label: Text(l.visualPickGallery)),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: OutlinedButton.icon(
                      onPressed: _busy ? null : () => _pick(camera: true),
                      icon: const Icon(Icons.videocam_outlined),
                      label: Text(l.visualRecordVideo)),
                ),
              ],
            ),
            const SizedBox(height: 16),
            TextField(
                controller: _caption,
                enabled: !_busy,
                minLines: 1,
                maxLines: 4,
                decoration: InputDecoration(labelText: l.visualCaption)),
            SwitchListTile(
                contentPadding: EdgeInsets.zero,
                value: _sensitive,
                onChanged: _busy
                    ? null
                    : (value) => setState(() => _sensitive = value),
                title: Text(l.composeSensitiveMediaTitle)),
            Text(
              _story ? l.visualStoryPublicHint : l.visualReelPublicHint,
              style: TextStyle(color: scheme.onSurfaceVariant, fontSize: 12.5),
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(_error!, style: TextStyle(color: scheme.error)),
            ],
            if (_busy) ...[
              const SizedBox(height: 12),
              const LinearProgressIndicator(),
            ],
          ],
        ),
      ),
    );
  }
}
