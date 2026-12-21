/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:html/parser.dart' as html;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mime/mime.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/media_upload_service.dart';
import '../../state/app_state.dart';
import '../../utils/mfm_codec.dart';
import '../utils/media_url.dart';
import 'story_viewer_screen.dart';
import '../widgets/fedi_media_player.dart';
import '../widgets/media_note_recorder.dart';
import 'note_detail_screen.dart';

bool get _canPublishVisual => Platform.isAndroid || Platform.isIOS;

class VisualFeedScreen extends StatefulWidget {
  const VisualFeedScreen({super.key, required this.appState});
  final AppState appState;

  @override
  State<VisualFeedScreen> createState() => _VisualFeedScreenState();
}

class _VisualFeedScreenState extends State<VisualFeedScreen> {
  String _kind = 'story';
  String? _cursor;
  String? _error;
  bool _loading = false;
  bool _loaded = false;
  int _generation = 0;
  final _items = <Map<String, dynamic>>[];
  Timer? _expiryTimer;

  @override
  void initState() {
    super.initState();
    // _load reads localizations, which are not available inside initState.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _load(reset: true);
    });
    _expiryTimer = Timer.periodic(const Duration(seconds: 15), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _expiryTimer?.cancel();
    super.dispose();
  }

  Future<void> _load({bool reset = false}) async {
    if (!reset && (_loading || _cursor == null)) return;
    final generation = ++_generation;
    final kind = _kind;
    setState(() {
      if (reset) {
        _items.clear();
        _cursor = null;
        _loaded = false;
      }
      _loading = true;
      _error = null;
    });
    try {
      final cfg = widget.appState.config;
      if (cfg == null || !widget.appState.isRunning) {
        throw StateError(context.l10n.coreOffline);
      }
      final api = CoreApi(config: cfg);
      // A page may contain only expired/deleted entries after hydration.
      // Continue until we find an entry or exhaust the cursor.
      do {
        final resp = await api.fetchTimeline(
          kind == 'story' ? 'stories' : 'reels',
          cursor: _cursor,
          limit: 30,
        );
        if (!mounted || generation != _generation) return;
        final existing =
            _items.map((a) => TimelineItem.tryFromActivity(a)?.note.id).toSet();
        final raw = resp['items'];
        if (raw is List) {
          for (final entry in raw.whereType<Map>()) {
            final activity = entry.cast<String, dynamic>();
            final note = TimelineItem.tryFromActivity(activity)?.note;
            if (note == null ||
                note.visualKind != kind ||
                note.isExpired ||
                note.attachments.isEmpty ||
                !existing.add(note.id)) {
              continue;
            }
            _items.add(activity);
          }
        }
        final previous = _cursor;
        _cursor = resp['next'] as String?;
        if (_cursor == previous) _cursor = null;
      } while (_items.isEmpty && _cursor != null);
    } catch (e) {
      if (mounted && generation == _generation) _error = e.toString();
    } finally {
      if (mounted && generation == _generation) {
        setState(() {
          _loading = false;
          _loaded = true;
        });
      }
    }
  }

  Future<void> _create() async {
    if (!_canPublishVisual) return;
    final posted = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
          builder: (_) => VisualComposer(
                appState: widget.appState,
                kind: _kind,
              )),
    );
    if (posted == true && mounted) await _load(reset: true);
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final items = _items.where((activity) {
      final note = TimelineItem.tryFromActivity(activity)?.note;
      return note != null && !note.isExpired;
    }).toList();
    return Scaffold(
      appBar: AppBar(
        title: Text(l.visualTitle),
        actions: [
          IconButton(
            tooltip: l.timelineRefreshTitle,
            onPressed: _loading ? null : () => _load(reset: true),
            icon: const Icon(Icons.refresh),
          ),
          if (_canPublishVisual)
            IconButton(
              tooltip: l.composeTitle,
              onPressed: widget.appState.isRunning ? _create : null,
              icon: const Icon(Icons.add_circle_outline),
            ),
        ],
      ),
      body: Column(
        children: [
          Padding(
            padding: const EdgeInsets.all(12),
            child: SegmentedButton<String>(
              segments: [
                ButtonSegment(
                    value: 'story',
                    label: Text(l.visualStories),
                    icon: const Icon(Icons.auto_stories_outlined)),
                ButtonSegment(
                    value: 'reel',
                    label: Text(l.visualReels),
                    icon: const Icon(Icons.video_library_outlined)),
              ],
              selected: {_kind},
              onSelectionChanged: (values) {
                if (values.first == _kind) return;
                setState(() => _kind = values.first);
                _load(reset: true);
              },
            ),
          ),
          if (_loading) const LinearProgressIndicator(),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.all(12),
              child: Text(_error!,
                  style: TextStyle(color: Theme.of(context).colorScheme.error)),
            ),
          Expanded(
            child: items.isEmpty
                ? Center(child: Text(_loaded && !_loading ? l.visualEmpty : ''))
                : GridView.builder(
                    padding: const EdgeInsets.all(12),
                    gridDelegate:
                        const SliverGridDelegateWithMaxCrossAxisExtent(
                      maxCrossAxisExtent: 190,
                      childAspectRatio: 0.65,
                      crossAxisSpacing: 10,
                      mainAxisSpacing: 10,
                    ),
                    itemCount: items.length,
                    itemBuilder: (context, index) {
                      final item = TimelineItem.tryFromActivity(items[index])!;
                      final a = item.note.attachments.first;
                      final url =
                          resolveLocalMediaUrl(widget.appState.config, a.url);
                      return Card(
                        clipBehavior: Clip.antiAlias,
                        child: InkWell(
                          onTap: () async {
                            if (_kind == 'story') {
                              // Stories play grouped by author, full screen.
                              final groups = StoryGroup.fromActivities(items);
                              final start = groups.indexWhere(
                                  (g) => g.actor == item.note.attributedTo);
                              final changed =
                                  await Navigator.of(context).push<bool>(
                                MaterialPageRoute(
                                  builder: (_) => StoryViewerScreen(
                                    appState: widget.appState,
                                    groups: groups,
                                    initialGroup: start < 0 ? 0 : start,
                                  ),
                                ),
                              );
                              if (mounted && changed == true) {
                                await _load(reset: true);
                              }
                              return;
                            }
                            final deleted =
                                await Navigator.of(context).push<bool>(
                              MaterialPageRoute(
                                builder: (_) => _VisualViewer(
                                  appState: widget.appState,
                                  items: items,
                                  initialIndex: index,
                                  kind: _kind,
                                ),
                              ),
                            );
                            if (mounted && deleted == true) {
                              await _load(reset: true);
                            }
                          },
                          child: Stack(
                            fit: StackFit.expand,
                            children: [
                              if (!item.note.sensitive)
                                Image.network(
                                  // The server preview is enough for a tile.
                                  thumbUrl(url),
                                  cacheWidth: 600,
                                  fit: BoxFit.cover,
                                  errorBuilder: (_, __, ___) => const Center(
                                      child: Icon(Icons.perm_media_outlined)),
                                )
                              else
                                const Center(
                                    child: Icon(Icons.visibility_off_outlined)),
                              if (a.mediaType.startsWith('video/'))
                                const Center(
                                    child: Icon(Icons.play_circle_fill,
                                        color: Colors.white, size: 42)),
                              Align(
                                alignment: Alignment.bottomCenter,
                                child: Container(
                                  width: double.infinity,
                                  padding: const EdgeInsets.all(8),
                                  color: Colors.black.withAlpha(180),
                                  child: Text(
                                      _actorName(item.note.attributedTo),
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style:
                                          const TextStyle(color: Colors.white)),
                                ),
                              ),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
          ),
          if (_cursor != null && !_loading)
            TextButton(onPressed: _load, child: Text(l.visualMore)),
        ],
      ),
    );
  }
}

String _actorName(String actor) {
  final uri = Uri.tryParse(actor);
  if (uri == null || uri.pathSegments.isEmpty) return actor;
  return '${uri.pathSegments.last}@${uri.host}';
}

class _VisualViewer extends StatefulWidget {
  const _VisualViewer(
      {required this.appState,
      required this.items,
      required this.initialIndex,
      required this.kind});
  final AppState appState;
  final List<Map<String, dynamic>> items;
  final int initialIndex;
  final String kind;

  @override
  State<_VisualViewer> createState() => _VisualViewerState();
}

class _VisualViewerState extends State<_VisualViewer> with BusyScreen {
  late int _index = widget.initialIndex;
  late final PageController _controller = PageController(initialPage: _index);
  Timer? _timer;
  bool _revealed = false;
  bool _deleting = false;
  final Set<String> _liked = <String>{};

  Future<void> _like(Note note) async {
    final cfg = widget.appState.config;
    if (cfg == null || _liked.contains(note.id)) return;
    setState(() => _liked.add(note.id));
    try {
      await CoreApi(config: cfg)
          .like(objectId: note.id, objectActor: note.attributedTo);
    } catch (e) {
      if (!mounted) return;
      setState(() => _liked.remove(note.id));
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
    }
  }

  bool _owns(Note note) {
    final cfg = widget.appState.config;
    if (cfg == null) return false;
    final relay = cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '');
    final anchor = cfg.anchorActorUrl;
    return note.attributedTo == '$relay/users/${cfg.username}' ||
        (anchor != null &&
            note.attributedTo == '$anchor/users/${cfg.username}');
  }

  Future<void> _delete(Note note) async {
    if (_deleting || !_canPublishVisual || !_owns(note)) return;
    final l = context.l10n;
    final confirm = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.noteDeleteTitle),
        content: Text(l.noteDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l.noteDeleteConfirm)),
        ],
      ),
    );
    if (!mounted || confirm != true) return;
    setState(() => _deleting = true);
    try {
      final cfg = widget.appState.config!;
      await CoreApi(config: cfg).deleteNote(
        objectId: note.id,
        to: const ['https://www.w3.org/ns/activitystreams#Public'],
        cc: ['${note.attributedTo}/followers'],
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(e.toString())));
      }
    } finally {
      if (mounted) setState(() => _deleting = false);
    }
  }

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted &&
          TimelineItem.tryFromActivity(widget.items[_index])!.note.isExpired) {
        setState(() {});
      }
    });
  }

  @override
  void dispose() {
    _timer?.cancel();
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final story = widget.kind == 'story';
    final current = TimelineItem.tryFromActivity(widget.items[_index])!.note;
    return Scaffold(
      backgroundColor: Colors.black,
      // Reels fill the screen edge to edge, with the bar floating on top.
      extendBodyBehindAppBar: !story,
      appBar: AppBar(
        backgroundColor: story ? Colors.black : Colors.transparent,
        foregroundColor: Colors.white,
        elevation: 0,
        title:
            Text(story ? context.l10n.visualStories : context.l10n.visualReels),
        actions: [
          if (_canPublishVisual && _owns(current) && !current.isExpired)
            IconButton(
              tooltip: context.l10n.noteDelete,
              onPressed: _deleting ? null : () => _delete(current),
              icon: const Icon(Icons.delete_outline),
            ),
        ],
      ),
      body: PageView.builder(
        controller: _controller,
        scrollDirection: story ? Axis.horizontal : Axis.vertical,
        itemCount: widget.items.length,
        onPageChanged: (index) => setState(() {
          _index = index;
          _revealed = false;
        }),
        itemBuilder: (context, index) {
          final note = TimelineItem.tryFromActivity(widget.items[index])!.note;
          if (note.isExpired) {
            return Center(
                child: Text(context.l10n.visualExpired,
                    style: const TextStyle(color: Colors.white)));
          }
          final attachment = note.attachments.first;
          final url =
              resolveLocalMediaUrl(widget.appState.config, attachment.url);
          final caption = html.parseFragment(note.contentHtml).text ?? '';
          return Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 560),
              child: Stack(
                fit: StackFit.expand,
                children: [
                  if (note.sensitive && (index != _index || !_revealed))
                    Center(
                        child: OutlinedButton(
                      onPressed: () => setState(() => _revealed = true),
                      child: Text(context.l10n.composeSensitiveMediaTitle),
                    ))
                  else if (attachment.mediaType.startsWith('video/'))
                    if (index == _index)
                      FediMediaPlayer(
                        key: ValueKey(note.id),
                        url: url,
                        autoplay: widget.appState.prefs.mediaAutoplay,
                        muted: widget.appState.prefs.mediaMuted,
                        loop: !story,
                        fullscreen: true,
                        posterUrl: thumbUrl(url),
                      )
                    else
                      Image.network(thumbUrl(url),
                          fit: BoxFit.contain,
                          errorBuilder: (_, __, ___) => const SizedBox.shrink())
                  else
                    Image.network(url,
                        fit: BoxFit.contain,
                        errorBuilder: (_, __, ___) => const Center(
                            child: Icon(Icons.broken_image_outlined,
                                color: Colors.white))),
                  Align(
                    alignment: Alignment.bottomCenter,
                    child: IgnorePointer(
                      child: Container(
                        width: double.infinity,
                        // Edge to edge: keep the caption above the navigation bar.
                        padding: EdgeInsets.fromLTRB(16, 10, 16,
                            72 + MediaQuery.viewPaddingOf(context).bottom),
                        decoration: const BoxDecoration(
                            gradient: LinearGradient(
                          begin: Alignment.topCenter,
                          end: Alignment.bottomCenter,
                          colors: [Colors.transparent, Colors.black87],
                        )),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(_actorName(note.attributedTo),
                                style: const TextStyle(
                                    color: Colors.white,
                                    fontWeight: FontWeight.bold)),
                            if (caption.isNotEmpty)
                              Text(caption,
                                  maxLines: 4,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(color: Colors.white)),
                          ],
                        ),
                      ),
                    ),
                  ),
                  if (!story)
                    Positioned(
                      right: 8,
                      bottom: 84 + MediaQuery.viewPaddingOf(context).bottom,
                      child: _ReelActions(
                        liked: _liked.contains(note.id),
                        onLike: () => _like(note),
                        onDiscussion: () =>
                            Navigator.of(context).push(MaterialPageRoute(
                          builder: (_) => NoteDetailScreen(
                              appState: widget.appState,
                              activity: widget.items[index]),
                        )),
                        onCopyLink: () async {
                          await Clipboard.setData(ClipboardData(text: note.id));
                          if (!context.mounted) return;
                          ScaffoldMessenger.of(context).showSnackBar(SnackBar(
                              content: Text(context.l10n.noteLinkCopied)));
                        },
                      ),
                    ),
                ],
              ),
            ),
          );
        },
      ),
      bottomNavigationBar: !story
          ? null
          : SafeArea(
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  IconButton(
                    color: Colors.white,
                    onPressed: _index > 0
                        ? () => _controller.previousPage(
                            duration: const Duration(milliseconds: 220),
                            curve: Curves.easeOut)
                        : null,
                    icon: const Icon(Icons.chevron_left),
                  ),
                  Text('${_index + 1} / ${widget.items.length}',
                      style: const TextStyle(color: Colors.white)),
                  IconButton(
                    color: Colors.white,
                    onPressed: _index + 1 < widget.items.length
                        ? () => _controller.nextPage(
                            duration: const Duration(milliseconds: 220),
                            curve: Curves.easeOut)
                        : null,
                    icon: const Icon(Icons.chevron_right),
                  ),
                ],
              ),
            ),
    );
  }
}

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

/// Vertical action rail of a reel (like, discussion, link).
class _ReelActions extends StatelessWidget {
  const _ReelActions({
    required this.liked,
    required this.onLike,
    required this.onDiscussion,
    required this.onCopyLink,
  });

  final bool liked;
  final VoidCallback onLike;
  final VoidCallback onDiscussion;
  final VoidCallback onCopyLink;

  @override
  Widget build(BuildContext context) {
    Widget action(IconData icon, String tooltip, VoidCallback onTap,
            {Color color = Colors.white}) =>
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: IconButton(
            tooltip: tooltip,
            iconSize: 32,
            color: color,
            style: IconButton.styleFrom(backgroundColor: Colors.black26),
            onPressed: onTap,
            icon: Icon(icon, shadows: const [
              Shadow(blurRadius: 8, color: Colors.black54),
            ]),
          ),
        );
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        action(
          liked ? Icons.favorite : Icons.favorite_border,
          context.l10n.activityLike,
          onLike,
          color: liked ? const Color(0xFFFF3B5C) : Colors.white,
        ),
        action(Icons.mode_comment_outlined, context.l10n.visualDiscussion,
            onDiscussion),
        action(Icons.link_rounded, context.l10n.noteCopyLink, onCopyLink),
      ],
    );
  }
}
