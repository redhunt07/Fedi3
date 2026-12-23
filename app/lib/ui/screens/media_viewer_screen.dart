/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:share_plus/share_plus.dart';

import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../state/app_state.dart';
import '../utils/chat_media_url.dart';
import '../utils/open_url.dart';
import '../utils/media_url.dart';
import '../utils/save_media.dart';
import '../widgets/fedi_media_player.dart';

class MediaViewerScreen extends StatefulWidget {
  const MediaViewerScreen({
    super.key,
    required this.appState,
    required this.url,
    required this.mediaType,
    this.attachments = const [],
    this.initialIndex = 0,
  });

  final AppState appState;
  final String url;
  final String mediaType;
  final List<NoteAttachment> attachments;
  final int initialIndex;

  @override
  State<MediaViewerScreen> createState() => _MediaViewerScreenState();
}

class _MediaViewerScreenState extends State<MediaViewerScreen> {
  late final PageController _pager =
      PageController(initialPage: widget.initialIndex);
  late List<NoteAttachment> _items;
  late List<NoteAttachment> _resolvedItems;
  late bool _autoplay;
  late bool _muted;
  int _index = 0;

  @override
  void initState() {
    super.initState();
    _items = widget.attachments.isNotEmpty
        ? widget.attachments
        : [NoteAttachment(url: widget.url, mediaType: widget.mediaType)];
    _resolvedItems = _items
        .map(
          (a) => NoteAttachment(
            url: resolveLocalMediaUrl(widget.appState.config, a.url),
            mediaType: a.mediaType,
            description: a.description,
          ),
        )
        .toList();
    _index = widget.initialIndex.clamp(0, _items.length - 1);
    _autoplay = widget.appState.prefs.mediaAutoplay;
    _muted = widget.appState.prefs.mediaMuted;
    // precacheImage reads inherited widgets, not available in initState.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _precacheAround(_index);
    });
  }

  @override
  void dispose() {
    _pager.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final current = _items[_index];
    // The address of an encrypted chat file contains its key: it can be saved
    // as a file, not passed around as a link.
    final private = isPrivateMediaUrl(current.url);
    final caption = current.caption;

    return Scaffold(
      appBar: AppBar(
        backgroundColor: Colors.black,
        foregroundColor: Colors.white,
        actionsIconTheme: const IconThemeData(color: Colors.white),
        actions: [
          if (!private)
            IconButton(
              tooltip: context.l10n.copy,
              onPressed: () async {
                await Clipboard.setData(ClipboardData(text: current.url));
                if (!context.mounted) return;
                ScaffoldMessenger.of(context)
                    .showSnackBar(SnackBar(content: Text(context.l10n.copied)));
              },
              icon: const Icon(Icons.content_copy),
            ),
          IconButton(
            tooltip: context.l10n.mediaDownload,
            onPressed: () => _downloadCurrent(current),
            icon: const Icon(Icons.download),
          ),
          if (!private)
            IconButton(
              tooltip: context.l10n.mediaShare,
              onPressed: () => Share.share(current.url),
              icon: const Icon(Icons.share),
            ),
          IconButton(
            tooltip: _autoplay
                ? context.l10n.mediaAutoplayOn
                : context.l10n.mediaAutoplayOff,
            onPressed: () async {
              final next = !_autoplay;
              setState(() => _autoplay = next);
              await widget.appState.updatePrefs(
                  (current) => current.copyWith(mediaAutoplay: next));
            },
            icon:
                Icon(_autoplay ? Icons.play_circle : Icons.play_circle_outline),
          ),
          IconButton(
            tooltip:
                _muted ? context.l10n.mediaMuted : context.l10n.mediaSoundOn,
            onPressed: () async {
              final next = !_muted;
              setState(() => _muted = next);
              await widget.appState
                  .updatePrefs((current) => current.copyWith(mediaMuted: next));
            },
            icon: Icon(_muted ? Icons.volume_off : Icons.volume_up),
          ),
          if (!private)
            IconButton(
              tooltip: context.l10n.mediaOpenInBrowser,
              onPressed: () => openUrlExternal(current.url),
              icon: const Icon(Icons.open_in_new),
            ),
        ],
      ),
      backgroundColor: Colors.black,
      bottomNavigationBar: caption == null ? null : _Caption(caption),
      body: Center(
        child: PageView.builder(
          controller: _pager,
          itemCount: _items.length,
          onPageChanged: (idx) {
            setState(() => _index = idx);
            _precacheAround(idx);
          },
          itemBuilder: (context, index) {
            final item = _resolvedItems[index];
            final mt = item.mediaType.toLowerCase();
            final isVideo = mt.startsWith('video/');
            final isAudio = mt.startsWith('audio/');
            final isImage = mt.startsWith('image/') || (!isVideo && !isAudio);
            if (isImage) {
              return InteractiveViewer(
                minScale: 0.5,
                maxScale: 5,
                child: Image.network(
                  item.url,
                  semanticLabel:
                      item.description ?? context.l10n.semanticsMedia,
                  fit: BoxFit.contain,
                  loadingBuilder: (context, child, progress) {
                    if (progress == null) return child;
                    return const Center(child: CircularProgressIndicator());
                  },
                  errorBuilder: (_, __, ___) => const Center(
                      child: Icon(Icons.broken_image_outlined,
                          color: Colors.white)),
                ),
              );
            }
            return Stack(
              children: [
                Positioned.fill(
                  child: FediMediaPlayer(
                    url: item.url,
                    autoplay: _autoplay,
                    loop: false,
                    fit: BoxFit.contain,
                    showControls: true,
                    muted: _muted,
                    posterUrl: videoPosterUrl(item.url),
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }

  Future<void> _downloadCurrent(NoteAttachment item) => saveMediaFile(
        context,
        url: resolveLocalMediaUrl(widget.appState.config, item.url),
        mediaType: item.mediaType,
      );

  void _precacheAround(int idx) {
    for (final i in [idx - 1, idx + 1]) {
      if (i < 0 || i >= _items.length) continue;
      final item = _resolvedItems[i];
      final mt = item.mediaType.toLowerCase();
      final isImage = mt.startsWith('image/') ||
          (!mt.startsWith('video/') && !mt.startsWith('audio/'));
      if (isImage) {
        // An unreachable neighbour shows its broken image when opened.
        precacheImage(NetworkImage(item.url), context, onError: (_, __) {});
      }
    }
  }
}

/// Caption under the media, never over it. Long texts scroll.
class _Caption extends StatelessWidget {
  const _Caption(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    return SafeArea(
      top: false,
      child: ConstrainedBox(
        constraints:
            BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.3),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(20, 12, 20, 16),
          child: SelectableText(
            text,
            textAlign: TextAlign.center,
            style: const TextStyle(color: Colors.white, height: 1.4),
          ),
        ),
      ),
    );
  }
}
