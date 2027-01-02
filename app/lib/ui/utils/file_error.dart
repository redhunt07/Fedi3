/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/widgets.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/android_file_picker.dart';
import '../../services/media_upload_service.dart';

/// Why a file cannot be used, in words, or null when [error] is about
/// something else.
String? fileErrorText(BuildContext context, Object? error) => switch (error) {
      MediaTooLargeException() => context.l10n.visualFileTooLarge,
      AnimationTooLargeException() => context.l10n.fileErrAnimationTooLarge,
      UnsupportedMediaException() => context.l10n.fileErrUnsupported,
      PickedFileException(tooLarge: true) => context.l10n.fileErrTooLarge,
      PickedFileException() ||
      FileSystemException() =>
        context.l10n.fileErrUnreadable,
      _ => null,
    };
