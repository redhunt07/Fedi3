/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/widgets.dart';

import '../../services/picture_cache.dart';

/// `Image.network`, with the pictures of other servers kept on this device.
/// Give [cacheWidth] or [cacheHeight], in pixels of the screen, so that a large
/// picture does not take the memory of its full size.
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
  AlignmentGeometry alignment = Alignment.center,
  FilterQuality filterQuality = FilterQuality.medium,
  ImageFrameBuilder? frameBuilder,
  ImageLoadingBuilder? loadingBuilder,
  ImageErrorWidgetBuilder? errorBuilder,
}) =>
    Image(
      key: key,
      image: ResizeImage.resizeIfNeeded(
          cacheWidth, cacheHeight, networkImage(url)),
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
