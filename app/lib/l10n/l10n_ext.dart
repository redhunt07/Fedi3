/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:flutter/widgets.dart';
import 'gen/app_localizations.dart';

extension L10nExt on BuildContext {
  AppLocalizations get l10n => AppLocalizations.of(this)!;
}

/// The texts of the system language, for code without a [BuildContext].
AppLocalizations systemLocalizations() {
  final locale = WidgetsBinding.instance.platformDispatcher.locale;
  return lookupAppLocalizations(AppLocalizations.delegate.isSupported(locale)
      ? locale
      : const Locale('en'));
}
