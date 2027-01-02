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
import 'feed_video.dart';
import 'network_preview.dart';
import '../theme/ui_tokens.dart';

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
    this.heroTag,
    this.previewUrl,
    this.pageUrl,
  });

  /// Picture of a video or a sound given by its server.
  final String? previewUrl;

  /// Web page of the media, opened instead of the file by a browser.
  final String? pageUrl;

  /// Shared with the viewer, which then opens from this place.
  final Object? heroTag;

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

  /// The video plays by itself, muted, while it is in view (see [FeedVideo]).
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

  Widget _broken(BuildContext context) => Container(
        color: _placeholder(context),
        height: widget.aspectRatio == null ? 180 : null,
        width: double.infinity,
        alignment: Alignment.center,
        child: Icon(
          Icons.broken_image_outlined,
          color: Theme.of(context).colorScheme.onSurfaceVariant,
        ),
      );

  Color _placeholder(BuildContext context) =>
      blurhashAverageColor(widget.blurhash) ??
      Theme.of(context).colorScheme.surfaceContainerHighest;

  bool get _isVideoOrAudio => _isAudio || _isVideo;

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
  Widget _posterFallback() {
    final color = blurhashAverageColor(widget.blurhash);
    return DecoratedBox(
      decoration: BoxDecoration(
        color: color,
        gradient: color != null
            ? null
            : const LinearGradient(
                begin: Alignment.topLeft,
                end: Alignment.bottomRight,
                colors: [
                  Color(UiTokens.darkSurfaceAlt),
                  Color(UiTokens.darkBg)
                ],
              ),
      ),
      child: const Center(
        child: Icon(Icons.movie_outlined, color: Colors.white38, size: 40),
      ),
    );
  }

  Widget _poster(String url) {
    final poster = widget.previewUrl ?? videoPosterUrl(url);
    if (poster == null) return _posterFallback();
    return NetworkPreview(
      url: poster,
      cacheWidth: widget.cacheWidth,
      waiting: (_, __) => _posterFallback(),
      failed: (_) => _posterFallback(),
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
                  borderRadius: BorderRadius.circular(UiTokens.radiusSm),
                ),
                child: Text(
                  caption,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                      color: Colors.white, fontSize: UiTokens.textCaption),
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
      final heroTag = widget.heroTag;
      final preview = NetworkPreview(
        url: thumbUrl(url),
        // Not every media has a preview.
        fallbackUrl: url,
        semanticLabel: widget.description ?? context.l10n.semanticsMedia,
        cacheWidth: widget.cacheWidth,
        waiting: _waiting,
        failed: _broken,
      );
      final image = ClipRRect(
        borderRadius: BorderRadius.circular(widget.borderRadius),
        child: InkWell(
          onTap: widget.onOpen,
          child: heroTag == null ? preview : Hero(tag: heroTag, child: preview),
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
                posterUrl: widget.previewUrl ?? videoPosterUrl(url),
                pageUrl: widget.pageUrl,
              )
            else
              _closedPlayer(url, isAudio),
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
                    onPressed: () => openUrlExternal(widget.pageUrl ?? url),
                    icon: const Icon(Icons.open_in_new, color: Colors.white),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  /// What a video or a sound shows until it is asked to play.
  Widget _closedPlayer(String url, bool isAudio) {
    void play() => setState(() => _showPlayer = true);
    final picture = widget.poster && (!isAudio || widget.previewUrl != null);
    final cover = ColoredBox(
      color: Colors.black.withAlpha(picture ? 60 : 210),
      child: Center(
        child: Icon(isAudio ? Icons.audiotrack : Icons.play_circle_fill,
            color: Colors.white, size: 46),
      ),
    );
    final still = Stack(
      fit: StackFit.expand,
      children: [if (picture) _poster(url), cover],
    );
    // The button to play goes away with the poster when the video starts by
    // itself.
    if (picture && !isAudio && widget.autoplay && FeedVideoStage.supported) {
      return FeedVideo(url: url, poster: still, onTap: play);
    }
    return InkWell(onTap: play, child: still);
  }
}
