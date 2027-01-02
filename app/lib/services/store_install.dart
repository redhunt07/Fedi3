/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:flutter/foundation.dart';

@visibleForTesting
bool? storeInstallOverride;

final bool _packaged = _hasPackageIdentity();

/// True when Windows runs Fedi3 from its Microsoft Store package. The Store
/// updates that one: the app must not offer the files of the releases.
bool get installedFromStore => storeInstallOverride ?? _packaged;

bool _hasPackageIdentity() {
  if (kIsWeb || !Platform.isWindows) return false;
  const noPackage = 15700; // APPMODEL_ERROR_NO_PACKAGE
  final length = calloc<Uint32>();
  try {
    final name = DynamicLibrary.open('kernel32.dll').lookupFunction<
        Int32 Function(Pointer<Uint32>, Pointer<Utf16>),
        int Function(
            Pointer<Uint32>, Pointer<Utf16>)>('GetCurrentPackageFullName');
    return name(length, nullptr) != noPackage;
  } on ArgumentError {
    return false;
  } finally {
    calloc.free(length);
  }
}
