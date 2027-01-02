/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/picture_cache.dart';
import '../theme/ui_tokens.dart';

/// Caption of one attached media, shared by the post and reply composers.
class MediaCaptionField extends StatelessWidget {
  const MediaCaptionField({
    super.key,
    required this.initialValue,
    required this.enabled,
    required this.onChanged,
  });

  /// The core cuts captions at the same length (`MEDIA_CAPTION_MAX_CHARS`).
  static const maxLength = 1500;

  final String initialValue;
  final bool enabled;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    return TextFormField(
      initialValue: initialValue,
      enabled: enabled,
      minLines: 1,
      maxLines: 4,
      inputFormatters: [LengthLimitingTextInputFormatter(maxLength)],
      textCapitalization: TextCapitalization.sentences,
      decoration: InputDecoration(
        isDense: true,
        labelText: context.l10n.visualCaption,
      ),
      onChanged: onChanged,
    );
  }
}

/// Small preview of an attached file, so each caption goes to the right photo.
class MediaThumb extends StatelessWidget {
  const MediaThumb(
      {super.key,
      required this.bytes,
      required this.name,
      this.url,
      this.size = 44});

  /// Null for a file that is already published at [url].
  final Uint8List? bytes;

  /// Picture of a published file.
  final String? url;
  final String name;
  final double size;

  static final _image =
      RegExp(r'\.(jpe?g|png|gif|webp|bmp|avif|hei[cf])$', caseSensitive: false);

  @override
  Widget build(BuildContext context) {
    final fallback = SizedBox.square(
        dimension: size, child: const Icon(Icons.attach_file_rounded));
    final cacheWidth =
        (size * 2 * MediaQuery.devicePixelRatioOf(context)).round();
    final bytes = this.bytes;
    final ImageProvider picture;
    if (bytes == null) {
      if (url == null) return fallback;
      picture = networkImage(url!);
    } else {
      if (!_image.hasMatch(name)) return fallback;
      picture = MemoryImage(bytes);
    }
    return ClipRRect(
      borderRadius: BorderRadius.circular(UiTokens.radiusSm),
      child: Image(
        image: ResizeImage(picture, width: cacheWidth),
        width: size,
        height: size,
        fit: BoxFit.cover,
        excludeFromSemantics: true,
        errorBuilder: (_, __, ___) => fallback,
      ),
    );
  }
}
