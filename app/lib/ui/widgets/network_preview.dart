/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'network_picture.dart';

/// A picture from the network that does not give up at the first failure.
///
/// It tries [url], then [fallbackUrl], and starts again after a pause: the
/// author's device or their server is often away only for a moment, and on a
/// computer a post stays on screen long after its picture failed.
class NetworkPreview extends StatefulWidget {
  const NetworkPreview({
    super.key,
    required this.url,
    required this.waiting,
    required this.failed,
    this.fallbackUrl,
    this.cacheWidth,
    this.semanticLabel,
  });

  final String url;

  /// Address to try when [url] fails, such as the original of a preview.
  final String? fallbackUrl;

  /// Shown until the first frame.
  final Widget Function(BuildContext context, ImageChunkEvent? progress)
      waiting;

  /// Shown when no address worked, also between two attempts.
  final WidgetBuilder failed;
  final int? cacheWidth;
  final String? semanticLabel;

  @override
  State<NetworkPreview> createState() => _NetworkPreviewState();
}

class _NetworkPreviewState extends State<NetworkPreview> {
  static const _pauses = [
    Duration(seconds: 3),
    Duration(seconds: 15),
    Duration(seconds: 60),
    Duration(minutes: 5),
  ];

  late List<String> _urls = _addresses();
  int _index = 0;
  int _round = 0;
  Timer? _retry;

  List<String> _addresses() => {
        widget.url,
        if (widget.fallbackUrl != null) widget.fallbackUrl!,
      }.toList();

  @override
  void didUpdateWidget(NetworkPreview old) {
    super.didUpdateWidget(old);
    if (old.url == widget.url && old.fallbackUrl == widget.fallbackUrl) return;
    _retry?.cancel();
    _retry = null;
    _urls = _addresses();
    _index = 0;
    _round = 0;
  }

  @override
  void dispose() {
    _retry?.cancel();
    super.dispose();
  }

  /// Whether the same request can end differently later.
  bool _isTemporary(Object error) => error is NetworkImageLoadException
      ? !const {401, 403, 410}.contains(error.statusCode)
      : !'$error'.contains('Invalid image data');

  Widget _onError(BuildContext context, Object error, StackTrace? _) {
    final hasNext = _index + 1 < _urls.length;
    final canRetry = _round < _pauses.length && _isTemporary(error);
    if (_retry == null && (hasNext || canRetry)) {
      _retry = Timer(hasNext ? Duration.zero : _pauses[_round], () {
        setState(() {
          _retry = null;
          if (hasNext) {
            _index++;
          } else {
            _index = 0;
            _round++;
          }
        });
      });
    }
    return hasNext ? widget.waiting(context, null) : widget.failed(context);
  }

  /// Until the first byte arrives there is no loading progress either, and
  /// the image paints nothing.
  Widget _firstFrame(
      BuildContext context, Widget child, int? frame, bool wasSync) {
    if (wasSync) return child;
    if (frame == null) return widget.waiting(context, null);
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0, end: 1),
      duration: const Duration(milliseconds: 180),
      builder: (_, opacity, child) => Opacity(opacity: opacity, child: child),
      child: child,
    );
  }

  @override
  Widget build(BuildContext context) => networkPicture(
        _urls[_index],
        // A new key drops the failed request and starts another one.
        key: ValueKey((_urls[_index], _round)),
        semanticLabel: widget.semanticLabel,
        fit: BoxFit.cover,
        cacheWidth: widget.cacheWidth,
        filterQuality: FilterQuality.low,
        frameBuilder: _firstFrame,
        loadingBuilder: (context, child, progress) =>
            progress == null ? child : widget.waiting(context, progress),
        errorBuilder: _onError,
      );
}
