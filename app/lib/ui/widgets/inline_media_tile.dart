/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../utils/chat_media_url.dart';
import '../utils/media_url.dart';
import '../utils/open_url.dart';
import '../utils/blurhash_color.dart';
import 'fedi_media_player.dart';

class InlineMediaTile extends StatefulWidget {
  const InlineMediaTile({
    super.key,
    required this.url,
    required this.mediaType,
    required this.onOpen,
    required this.cacheWidth,
    this.name,
    this.borderRadius = 12,
    this.autoplay = false,
    this.muted = false,
    this.poster = false,
    this.aspectRatio,
    this.blurhash,
    this.description,
    this.caption,
  });

  /// Sender-announced width / height. When set, the tile reserves its final
  /// size before the bytes arrive, so the feed does not jump while scrolling.
  final double? aspectRatio;

  /// Blurhash of the media; its average colour fills the tile while loading.
  final String? blurhash;

  /// Alt text, read by screen readers instead of a generic label.
  final String? description;

  /// Text written on the bottom edge of the tile, for grids. It leaves room to
  /// the controls while the media plays.
  final String? caption;

  final String url;
  final String mediaType;

  /// Original attachment name, used to infer the kind when the media type is
  /// missing or a generic `application/octet-stream`.
  final String? name;
  final VoidCallback onOpen;
  final int cacheWidth;
  final double borderRadius;
  final bool autoplay;
  final bool muted;

  /// Renders the first video frame behind the play overlay so a video message
  /// shows a real poster instead of a black rectangle. Opt-in because every
  /// poster keeps a player instance alive.
  final bool poster;

  @override
  State<InlineMediaTile> createState() => _InlineMediaTileState();
}

class _InlineMediaTileState extends State<InlineMediaTile> {
  // No precacheImage here: it decoded the full-size image under a different
  // cache key than the resized Image.network below, doubling memory and
  // decode work for every tile.
  bool _showPlayer = false;

  /// What the tile shows until its first frame: the colour of the media, and
  /// a spinner, so that a slow server does not look like an empty post.
  Widget _waiting(BuildContext context, ImageChunkEvent? progress) {
    final total = progress?.expectedTotalBytes;
    return Container(
      color: _placeholder(context),
      height: widget.aspectRatio == null ? 180 : null,
      width: double.infinity,
      alignment: Alignment.center,
      child: SizedBox.square(
        dimension: 28,
        child: CircularProgressIndicator(
          strokeWidth: 2.5,
          value: progress != null && total != null && total > 0
              ? progress.cumulativeBytesLoaded / total
              : null,
        ),
      ),
    );
  }

  /// Until the first byte arrives there is no loading progress either, and
  /// the image paints nothing.
  Widget _firstFrame(
      BuildContext context, Widget child, int? frame, bool wasSync) {
    if (wasSync) return child;
    if (frame == null) return _waiting(context, null);
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: 1),
      duration: const Duration(milliseconds: 180),
      builder: (_, opacity, child) => Opacity(opacity: opacity, child: child),
      child: child,
    );
  }

  Color _placeholder(BuildContext context) =>
      blurhashAverageColor(widget.blurhash) ??
      Theme.of(context).colorScheme.surfaceContainerHighest;

  bool get _isVideoOrAudio => _isAudio || _isVideo;

  /// Only Fedi3 media URLs honour `?thumb=1`; remote servers often ignore the
  /// query and would stream the whole video just to fail image decoding.
  bool get _hasFedi3MediaPath {
    final path = Uri.tryParse(widget.url.trim())?.path ?? '';
    return isPrivateMediaUrl(widget.url) ||
        RegExp(r'/users/[^/]+/media/[^/]+$').hasMatch(path);
  }

  bool get _isGenericMediaType {
    final mt = widget.mediaType.toLowerCase().trim();
    return mt.isEmpty ||
        mt == 'application/octet-stream' ||
        mt == 'binary/octet-stream';
  }

  bool _hasExtension(String? value, Set<String> extensions) {
    var v = (value ?? '').toLowerCase().trim();
    if (v.isEmpty) return false;
    final query = v.indexOf('?');
    if (query >= 0) v = v.substring(0, query);
    final fragment = v.indexOf('#');
    if (fragment >= 0) v = v.substring(0, fragment);
    return extensions.any(v.endsWith);
  }

  static const Set<String> _audioExtensions = {
    '.m4a',
    '.mp3',
    '.ogg',
    '.opus',
    '.wav',
    '.aac',
    '.flac',
    '.oga',
  };

  static const Set<String> _videoExtensions = {
    '.mp4',
    '.webm',
    '.mov',
    '.m4v',
    '.mkv',
    '.ogv',
  };

  bool get _isAudio {
    final mt = widget.mediaType.toLowerCase().trim();
    if (mt.startsWith('audio/')) return true;
    if (mt.startsWith('video/')) return false;
    if (!_isGenericMediaType) return false;
    return _hasExtension(widget.url, _audioExtensions) ||
        _hasExtension(widget.name, _audioExtensions);
  }

  bool get _isVideo {
    final mt = widget.mediaType.toLowerCase().trim();
    if (mt.startsWith('video/')) return true;
    if (mt.startsWith('audio/')) return false;
    if (!_isGenericMediaType) return false;
    return _hasExtension(widget.url, _videoExtensions) ||
        _hasExtension(widget.name, _videoExtensions);
  }

  /// Poster for a video without a server thumbnail.
  ///
  /// A full media player per tile (opened only to decode one frame) costs
  /// memory, decoder time and battery while scrolling, and on Linux a libmpv
  /// instance created during the first timeline frames crashed the flatpak
  /// build. A lightweight placeholder is shown until the user taps play.
  Widget _posterFallback(String url) {
    return const DecoratedBox(
      decoration: BoxDecoration(
        gradient: LinearGradient(
          begin: Alignment.topLeft,
          end: Alignment.bottomRight,
          colors: [Color(0xFF1C1F28), Color(0xFF0B0C11)],
        ),
      ),
      child: Center(
        child: Icon(Icons.movie_outlined, color: Colors.white38, size: 40),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final tile = _buildTile(context);
    final caption = widget.caption;
    if (caption == null || _showPlayer) return tile;
    return Stack(
      fit: StackFit.expand,
      children: [
        tile,
        Positioned(
          left: 6,
          right: 6,
          bottom: 6,
          child: IgnorePointer(
            child: Align(
              alignment: Alignment.centerLeft,
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                decoration: BoxDecoration(
                  color: Colors.black.withAlpha(150),
                  borderRadius: BorderRadius.circular(8),
                ),
                child: Text(
                  caption,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(color: Colors.white, fontSize: 12),
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildTile(BuildContext context) {
    final url = widget.url.trim();
    if (url.isEmpty) return const SizedBox.shrink();

    if (!_isVideoOrAudio) {
      final ratio = widget.aspectRatio;
      final image = ClipRRect(
        borderRadius: BorderRadius.circular(widget.borderRadius),
        child: InkWell(
          onTap: widget.onOpen,
          child: Image.network(
            thumbUrl(url),
            semanticLabel: widget.description ?? context.l10n.semanticsMedia,
            fit: BoxFit.cover,
            cacheWidth: widget.cacheWidth,
            filterQuality: FilterQuality.low,
            frameBuilder: _firstFrame,
            loadingBuilder: (context, child, progress) =>
                progress == null ? child : _waiting(context, progress),
            errorBuilder: (_, __, ___) {
              final preview = thumbUrl(url);
              if (preview != url) {
                // Servers that do not understand `?thumb=1` still serve the
                // original; retry there instead of showing a broken image.
                return Image.network(
                  url,
                  semanticLabel:
                      widget.description ?? context.l10n.semanticsMedia,
                  fit: BoxFit.cover,
                  cacheWidth: widget.cacheWidth,
                  filterQuality: FilterQuality.low,
                  frameBuilder: _firstFrame,
                  loadingBuilder: (context, child, progress) =>
                      progress == null ? child : _waiting(context, progress),
                  errorBuilder: (_, __, ___) => Container(
                    color:
                        Theme.of(context).colorScheme.surfaceContainerHighest,
                    child: const Icon(Icons.broken_image_outlined),
                  ),
                );
              }
              return Container(
                color: Theme.of(context).colorScheme.surfaceContainerHighest,
                child: const Icon(Icons.broken_image_outlined),
              );
            },
          ),
        ),
      );
      if (ratio == null) return image;
      // Keep extreme shapes readable: very tall images are cropped to 4:5 and
      // panoramas to 1.91:1, like the big photo apps do.
      return AspectRatio(aspectRatio: ratio.clamp(0.8, 1.91), child: image);
    }

    final isAudio = _isAudio;
    return ClipRRect(
      borderRadius: BorderRadius.circular(widget.borderRadius),
      child: AspectRatio(
        // Vertical clips keep a 4:5 frame instead of a squashed 16:9 strip.
        aspectRatio:
            isAudio ? 16 / 9 : (widget.aspectRatio ?? 16 / 9).clamp(0.8, 1.91),
        child: Stack(
          fit: StackFit.expand,
          children: [
            if (_showPlayer)
              FediMediaPlayer(
                url: url,
                autoplay: true,
                loop: false,
                fit: BoxFit.cover,
                showControls: true,
                muted: widget.muted,
                posterUrl: thumbUrl(url),
              )
            else
              Stack(
                fit: StackFit.expand,
                children: [
                  if (widget.poster && !isAudio)
                    if (_hasFedi3MediaPath)
                      Image.network(
                        thumbUrl(url),
                        fit: BoxFit.cover,
                        errorBuilder: (_, __, ___) => _posterFallback(url),
                      )
                    else
                      _posterFallback(url),
                  InkWell(
                    onTap: () => setState(() => _showPlayer = true),
                    child: Container(
                      color: widget.poster && !isAudio
                          ? Colors.black.withAlpha(60)
                          : Colors.black.withAlpha(210),
                      alignment: Alignment.center,
                      child: Icon(
                          isAudio ? Icons.audiotrack : Icons.play_circle_fill,
                          color: Colors.white,
                          size: 46),
                    ),
                  ),
                ],
              ),
            Align(
              alignment: Alignment.topRight,
              child: Padding(
                padding: const EdgeInsets.all(6),
                child: IconButton(
                  tooltip: context.l10n.chatOpen,
                  onPressed: widget.onOpen,
                  icon: const Icon(Icons.open_in_full, color: Colors.white),
                ),
              ),
            ),
            if (!isPrivateMediaUrl(url))
              Align(
                alignment: Alignment.topLeft,
                child: Padding(
                  padding: const EdgeInsets.all(6),
                  child: IconButton(
                    tooltip: context.l10n.mediaOpenInBrowser,
                    onPressed: () => openUrlExternal(url),
                    icon: const Icon(Icons.open_in_new, color: Colors.white),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
