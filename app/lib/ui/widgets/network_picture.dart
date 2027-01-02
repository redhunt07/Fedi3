/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../../services/picture_cache.dart';

/// `Image.network`, with the pictures of other servers kept on this device.
/// Give [cacheWidth] or [cacheHeight], in pixels of the screen, so that a large
/// picture does not take the memory of its full size. An animation moves only if
/// [animate]: in a list each one would keep the screen drawing. Flutter stops it
/// by itself when the page is covered, or the system asks for less motion.
Image networkPicture(
  String url, {
  Key? key,
  double? width,
  double? height,
  BoxFit? fit,
  int? cacheWidth,
  int? cacheHeight,
  String? semanticLabel,
  bool excludeFromSemantics = false,
  bool gaplessPlayback = false,
  bool animate = true,
  AlignmentGeometry alignment = Alignment.center,
  FilterQuality filterQuality = FilterQuality.medium,
  ImageFrameBuilder? frameBuilder,
  ImageLoadingBuilder? loadingBuilder,
  ImageErrorWidgetBuilder? errorBuilder,
}) =>
    Image(
      key: key,
      image: switch (ResizeImage.resizeIfNeeded(
          cacheWidth, cacheHeight, networkImage(url))) {
        final image => animate ? image : FirstFrame(image),
      },
      width: width,
      height: height,
      fit: fit,
      semanticLabel: semanticLabel,
      excludeFromSemantics: excludeFromSemantics,
      gaplessPlayback: gaplessPlayback,
      alignment: alignment,
      filterQuality: filterQuality,
      frameBuilder: frameBuilder,
      loadingBuilder: loadingBuilder,
      errorBuilder: errorBuilder,
    );

/// [image] without its animation: only the first frame is decoded and kept.
class FirstFrame extends ImageProvider<FirstFrameKey> {
  const FirstFrame(this.image);

  final ImageProvider image;

  @override
  Future<FirstFrameKey> obtainKey(ImageConfiguration configuration) =>
      image.obtainKey(configuration).then(FirstFrameKey.new);

  @override
  ImageStreamCompleter loadImage(
          FirstFrameKey key, ImageDecoderCallback decode) =>
      image.loadImage(
        key.image,
        (buffer, {getTargetSize}) async => _FirstFrameCodec(
            await decode(buffer, getTargetSize: getTargetSize)),
      );
}

@immutable
class FirstFrameKey {
  const FirstFrameKey(this.image);

  final Object image;

  @override
  bool operator ==(Object other) =>
      other is FirstFrameKey && other.image == image;

  @override
  int get hashCode => Object.hash(FirstFrameKey, image);
}

class _FirstFrameCodec implements ui.Codec {
  _FirstFrameCodec(this._codec);

  final ui.Codec _codec;

  @override
  int get frameCount => 1;

  @override
  int get repetitionCount => 0;

  @override
  Future<ui.FrameInfo> getNextFrame() => _codec.getNextFrame();

  @override
  void dispose() => _codec.dispose();
}
