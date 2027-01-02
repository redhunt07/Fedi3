/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/link_preview_repository.dart';
import '../../services/web_video_service.dart';
import '../utils/open_url.dart';
import 'fedi_media_player.dart';
import 'network_picture.dart';
import 'youtube_player.dart';
import '../theme/ui_tokens.dart';

class LinkPreviewCard extends StatelessWidget {
  const LinkPreviewCard({super.key, required this.url});

  final String url;

  @override
  Widget build(BuildContext context) {
    final u = url.trim();
    if (u.isEmpty) return const SizedBox.shrink();
    final host = Uri.tryParse(u)?.host ?? '';

    return FutureBuilder<LinkPreview?>(
      future: LinkPreviewRepository.instance.get(u),
      builder: (context, snap) {
        final p = snap.data;
        if (snap.connectionState == ConnectionState.waiting && p == null) {
          return _skeleton(context, host: host, url: u);
        }
        if (p == null) return _fallback(host: host, url: u);
        if (p.webVideo != null || (p.videoUrl ?? '').trim().isNotEmpty) {
          // The key drops the video of the old link when a post is edited.
          return _VideoPreviewCard(key: ValueKey(u), preview: p);
        }

        final title = p.title.isNotEmpty ? p.title : host;
        final desc = p.description;
        final img = p.imageUrl.trim();
        final openTarget = u;

        return Card(
          child: InkWell(
            borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
            onTap: () => openUrlExternal(openTarget),
            child: Row(
              children: [
                if (img.isNotEmpty)
                  ClipRRect(
                    borderRadius: const BorderRadius.horizontal(
                        left: Radius.circular(UiTokens.radiusCardSm)),
                    child: networkPicture(
                      img,
                      cacheWidth: 288,
                      width: 96,
                      height: 96,
                      fit: BoxFit.cover,
                      errorBuilder: (_, __, ___) =>
                          const SizedBox(width: 96, height: 96),
                    ),
                  ),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.all(12),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style:
                                const TextStyle(fontWeight: FontWeight.w800)),
                        if (desc.isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Text(
                            desc,
                            maxLines: 3,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                                color: Theme.of(context)
                                    .colorScheme
                                    .onSurface
                                    .withAlpha(179),
                                fontSize: UiTokens.textCaption),
                          ),
                        ],
                        const SizedBox(height: 8),
                        Text(
                          host.isNotEmpty ? host : u,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                              color: Theme.of(context)
                                  .colorScheme
                                  .onSurface
                                  .withAlpha(128),
                              fontSize: UiTokens.textCaption),
                        ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                Padding(
                  padding: const EdgeInsets.only(right: 12),
                  child: _CopyLinkButton(url: u),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _fallback({required String host, required String url}) {
    return Card(
      child: ListTile(
        leading: const Icon(Icons.link),
        title: Text(host.isNotEmpty ? host : url,
            maxLines: 1, overflow: TextOverflow.ellipsis),
        subtitle: Text(url, maxLines: 1, overflow: TextOverflow.ellipsis),
        trailing: _CopyLinkButton(url: url),
        onTap: () => openUrlExternal(url),
      ),
    );
  }

  Widget _skeleton(BuildContext context,
      {required String host, required String url}) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Row(
          children: [
            Container(
              width: 96,
              height: 96,
              decoration: BoxDecoration(
                color: Theme.of(context)
                    .colorScheme
                    .surfaceContainerHighest
                    .withAlpha(120),
                borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Container(
                      height: 14,
                      width: double.infinity,
                      color: Theme.of(context)
                          .colorScheme
                          .surfaceContainerHighest
                          .withAlpha(120)),
                  const SizedBox(height: 8),
                  Container(
                      height: 12,
                      width: double.infinity,
                      color: Theme.of(context)
                          .colorScheme
                          .surfaceContainerHighest
                          .withAlpha(100)),
                  const SizedBox(height: 8),
                  Container(
                      height: 12,
                      width: 160,
                      color: Theme.of(context)
                          .colorScheme
                          .surfaceContainerHighest
                          .withAlpha(80)),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _CopyLinkButton extends StatelessWidget {
  const _CopyLinkButton({required this.url});

  final String url;

  @override
  Widget build(BuildContext context) {
    return IconButton(
      tooltip: context.l10n.copy,
      icon: const Icon(Icons.content_copy, size: 18),
      onPressed: () async {
        await Clipboard.setData(ClipboardData(text: url));
        if (!context.mounted) return;
        ScaffoldMessenger.of(context)
            .showSnackBar(SnackBar(content: Text(context.l10n.copied)));
      },
    );
  }
}

class _VideoPreviewCard extends StatefulWidget {
  const _VideoPreviewCard({super.key, required this.preview});

  final LinkPreview preview;

  @override
  State<_VideoPreviewCard> createState() => _VideoPreviewCardState();
}

class _VideoPreviewCardState extends State<_VideoPreviewCard> {
  String? _source;
  bool _loading = false;
  bool _failed = false;

  /// The video of YouTube being shown by its own player.
  String? _youtube;

  Future<void> _start() async {
    if (_source != null || _loading) return;
    final youtube = widget.preview.webVideo;
    if (youtube?.host == WebVideoHost.youtube && YouTubePlayer.available) {
      setState(() {
        _youtube = youtube!.id;
        _failed = false;
      });
      return;
    }
    setState(() {
      _loading = true;
      _failed = false;
    });
    final web = widget.preview.webVideo;
    final source =
        (web == null ? null : await WebVideoService.instance.resolve(web)) ??
            widget.preview.videoUrl;
    if (!mounted) return;
    setState(() {
      _source = source;
      _loading = false;
      _failed = source == null;
    });
  }

  @override
  Widget build(BuildContext context) {
    final preview = widget.preview;
    final poster = preview.imageUrl.trim();
    final title = preview.title.isNotEmpty
        ? preview.title
        : (Uri.tryParse(preview.url)?.host ?? preview.url);
    final provider = preview.siteName.isNotEmpty
        ? preview.siteName
        : (Uri.tryParse(preview.url)?.host ?? '');

    if (_youtube case final id?) {
      return Card(
        clipBehavior: Clip.antiAlias,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            YouTubePlayer(
              id: id,
              onFailed: () => setState(() {
                _youtube = null;
                _failed = true;
              }),
            ),
            // Nothing can cover that player: its title is under it.
            ListTile(
              dense: true,
              title: Text(title, maxLines: 2, overflow: TextOverflow.ellipsis),
              subtitle: provider.isEmpty ? null : Text(provider),
              trailing: IconButton(
                tooltip: context.l10n.mediaOpenInBrowser,
                onPressed: () => openUrlExternal(preview.url),
                icon: const Icon(Icons.open_in_new, size: 20),
              ),
            ),
          ],
        ),
      );
    }

    return Card(
      clipBehavior: Clip.antiAlias,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          AspectRatio(
            aspectRatio: 16 / 9,
            child: _source != null
                ? FediMediaPlayer(
                    url: _source!,
                    pageUrl: widget.preview.url,
                    autoplay: true,
                    loop: false,
                    fit: BoxFit.contain,
                    showControls: true,
                    posterUrl: poster,
                  )
                : Stack(
                    fit: StackFit.expand,
                    children: [
                      if (poster.isNotEmpty)
                        networkPicture(
                          poster,
                          cacheWidth: 960,
                          fit: BoxFit.cover,
                          errorBuilder: (_, __, ___) =>
                              const ColoredBox(color: Colors.black),
                        )
                      else
                        const ColoredBox(color: Colors.black),
                      InkWell(
                        onTap: _start,
                        child: ColoredBox(
                          color: Colors.black.withAlpha(70),
                          child: Center(
                            child: _loading
                                ? const SizedBox(
                                    width: 34,
                                    height: 34,
                                    child: CircularProgressIndicator(
                                      strokeWidth: 2,
                                      color: Colors.white,
                                    ),
                                  )
                                : Icon(
                                    _failed
                                        ? Icons.error_outline
                                        : Icons.play_circle_fill,
                                    color: Colors.white,
                                    size: 56,
                                  ),
                          ),
                        ),
                      ),
                      Positioned(
                        left: 0,
                        right: 0,
                        bottom: 0,
                        child: Container(
                          padding: const EdgeInsets.fromLTRB(12, 18, 48, 10),
                          decoration: const BoxDecoration(
                            gradient: LinearGradient(
                              begin: Alignment.topCenter,
                              end: Alignment.bottomCenter,
                              colors: [Colors.transparent, Colors.black87],
                            ),
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                title,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: const TextStyle(
                                  color: Colors.white,
                                  fontWeight: FontWeight.w800,
                                ),
                              ),
                              if (provider.isNotEmpty)
                                Text(
                                  provider,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    color: Colors.white70,
                                    fontSize: UiTokens.textCaption,
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ),
                      Positioned(
                        top: 4,
                        right: 4,
                        child: IconButton(
                          tooltip: context.l10n.mediaOpenInBrowser,
                          onPressed: () => openUrlExternal(preview.url),
                          icon: const Icon(
                            Icons.open_in_new,
                            color: Colors.white,
                            size: 20,
                          ),
                        ),
                      ),
                    ],
                  ),
          ),
          // Under the picture: over it, in a narrow card, it hides the icon.
          if (_failed)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(context.l10n.mediaOnlyOnSite),
                  TextButton(
                    onPressed: () => openUrlExternal(preview.url),
                    child: Text(context.l10n.mediaOpenInBrowser),
                  ),
                ],
              ),
            ),
        ],
      ),
    );
  }
}
