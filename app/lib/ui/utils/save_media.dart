/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io' show Platform;

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../../core/core_http.dart';
import '../../l10n/l10n_ext.dart';

/// Saves the file at [url] where the user chooses. Phones have no save dialog,
/// so there it goes through the share sheet.
Future<void> saveMediaFile(
  BuildContext context, {
  required String url,
  required String mediaType,
}) async {
  final uri = Uri.tryParse(url.trim());
  if (uri == null || uri.toString().isEmpty) return;
  final name = uri.pathSegments.isEmpty ? 'media' : uri.pathSegments.last;
  final messenger = ScaffoldMessenger.of(context);
  final l10n = context.l10n;
  try {
    final resp =
        await CoreHttp.client.get(uri).timeout(const Duration(minutes: 2));
    if (resp.statusCode < 200 || resp.statusCode >= 300) {
      throw StateError('download failed: ${resp.statusCode}');
    }
    final file =
        XFile.fromData(resp.bodyBytes, mimeType: mediaType, name: name);
    if (Platform.isAndroid || Platform.isIOS) {
      await SharePlus.instance
          .share(ShareParams(files: [file], fileNameOverrides: [name]));
      return;
    }
    final path = (await getSaveLocation(suggestedName: name))?.path;
    if (path == null || path.isEmpty) return;
    await file.saveTo(path);
    messenger.showSnackBar(SnackBar(content: Text(l10n.mediaDownloaded)));
  } catch (e) {
    messenger.showSnackBar(
      SnackBar(content: Text(l10n.mediaDownloadFailed(e.toString()))),
    );
  }
}
