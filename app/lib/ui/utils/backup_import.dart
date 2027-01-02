/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform;
import 'package:material_ui/material_ui.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/account_backup.dart';
import '../../services/backup_codec.dart';
import '../../state/app_state.dart';
import 'file_error.dart';

/// The text of a backup file chosen by the user, or null.
Future<String?> pickBackup(BuildContext context) async {
  final json = XTypeGroup(
    label: context.l10n.fileTypeJson,
    extensions: const ['json'],
    mimeTypes: const ['application/json'],
    uniformTypeIdentifiers: const ['public.json'],
  );
  final file = await openFile(acceptedTypeGroups: [
    // Android greys out a JSON file that arrived by mail or chat, because it
    // is known there as a generic file.
    if (defaultTargetPlatform != TargetPlatform.android) json,
  ]);
  return file?.readAsString();
}

/// Asks for the passphrase of [raw] until it opens, then moves the app to that
/// account. False when the user gave up; [onBusy] tells when work is going on.
Future<bool> importBackup(
  BuildContext context,
  AppState app,
  String raw, {
  required ValueChanged<bool> onBusy,
}) async {
  BackupBundle? bundle;
  var wrong = false;
  while (bundle == null) {
    var passphrase = '';
    if (BackupCodec.isEncrypted(raw)) {
      final typed = await askBackupPassphrase(context, wrong: wrong);
      if (typed == null) return false;
      passphrase = typed;
    }
    onBusy(true);
    try {
      bundle = await BackupCodec.decodeEncrypted(raw, passphrase: passphrase);
    } on BackupPassphraseException {
      wrong = true;
    } finally {
      onBusy(false);
    }
    if (!context.mounted) return false;
  }
  if (AccountBackup.needsLocalKeys(app, bundle)) {
    final proceed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.backupNoKeysTitle),
        content: Text(context.l10n.backupNoKeysBody),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.backupNoKeysAnyway),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
        ],
      ),
    );
    if (proceed != true) return false;
  }
  onBusy(true);
  try {
    await AccountBackup.restore(app, bundle);
  } finally {
    onBusy(false);
  }
  return true;
}

String backupErrorText(BuildContext context, Object error) => switch (error) {
      BackupIdentityUnavailable() => context.l10n.backupKeysUnavailable,
      FormatException() => context.l10n.backupInvalidFile,
      _ => fileErrorText(context, error) ??
          context.l10n.backupErr(error.toString()),
    };

/// Asks for the passphrase of a backup: a new one with [create], otherwise the
/// one that opens it.
Future<String?> askBackupPassphrase(
  BuildContext context, {
  bool create = false,
  bool wrong = false,
}) =>
    showDialog<String>(
      context: context,
      builder: (_) => _PassphraseDialog(create: create, wrong: wrong),
    );

class _PassphraseDialog extends StatefulWidget {
  const _PassphraseDialog({required this.create, required this.wrong});

  final bool create;
  final bool wrong;

  @override
  State<_PassphraseDialog> createState() => _PassphraseDialogState();
}

class _PassphraseDialogState extends State<_PassphraseDialog> {
  final _text = TextEditingController();
  bool _hidden = true;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  bool get _valid => widget.create
      ? _text.text.length >= BackupCodec.minPassphrase
      : _text.text.isNotEmpty;

  void _submit() {
    if (_valid) Navigator.of(context).pop(_text.text);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    return AlertDialog(
      title: Text(l10n.backupPassphraseTitle),
      scrollable: true,
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(widget.create
              ? l10n.backupPassphraseNew
              : l10n.backupPassphraseOpen),
          const SizedBox(height: 16),
          TextField(
            controller: _text,
            autofocus: true,
            obscureText: _hidden,
            enableSuggestions: false,
            autocorrect: false,
            onChanged: (_) => setState(() {}),
            onSubmitted: (_) => _submit(),
            decoration: InputDecoration(
              labelText: widget.create
                  ? l10n.backupPassphrase
                  : l10n.backupPassphraseTitle,
              errorText: widget.wrong && _text.text.isEmpty
                  ? l10n.backupPassphraseWrong
                  : null,
              errorMaxLines: 3,
              suffixIcon: IconButton(
                tooltip: l10n.backupPassphraseShow,
                onPressed: () => setState(() => _hidden = !_hidden),
                icon: Icon(_hidden
                    ? Icons.visibility_rounded
                    : Icons.visibility_off_rounded),
              ),
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(l10n.cancel),
        ),
        FilledButton(
          onPressed: _valid ? _submit : null,
          child: Text(l10n.appLockNext),
        ),
      ],
    );
  }
}
