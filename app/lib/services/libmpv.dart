/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

/// The libmpv that this process has already loaded, on Linux.
///
/// The plugin that draws the videos is linked to one version of libmpv, the one
/// that our packages carry. Looking for the library by name can find another
/// one: `libmpv.so.2` of the system comes before the `libmpv.so.1` of the
/// package. A player of the first drawn by the second aborts the app at the first
/// video, so the player has to come from the library of the plugin.
String? loadedLibmpv() {
  if (!Platform.isLinux) return null;
  try {
    return libmpvIn(File('/proc/self/maps').readAsLinesSync());
  } on FileSystemException {
    return null;
  }
}

/// The path of libmpv among the lines of a `/proc/<pid>/maps`.
String? libmpvIn(Iterable<String> maps) {
  for (final line in maps) {
    final path = _libmpv.firstMatch(line)?.group(0);
    if (path != null) return path;
  }
  return null;
}

final _libmpv = RegExp(r'/.*/libmpv\.so(\.\d+)*$');
