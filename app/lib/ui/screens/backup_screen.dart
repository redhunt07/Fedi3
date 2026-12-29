/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import 'package:share_plus/share_plus.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/account_backup.dart';
import '../../services/backup_codec.dart';
import '../../services/document_saver.dart';
import '../../state/app_state.dart';
import '../utils/backup_import.dart';
import '../widgets/settings_group.dart';

class BackupScreen extends StatefulWidget {
  const BackupScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<BackupScreen> createState() => _BackupScreenState();
}

class _BackupScreenState extends State<BackupScreen> {
  final _import = TextEditingController();
  bool _busy = false;
  bool _failed = false;
  String? _status;

  bool get _phone => Platform.isAndroid || Platform.isIOS;

  @override
  void dispose() {
    _import.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text(context.l10n.backupTitle)),
      body: SettingsPage(
        children: [
          if (_busy)
            const Padding(
              padding: EdgeInsets.fromLTRB(4, 0, 4, 16),
              child: LinearProgressIndicator(),
            ),
          if (_status != null)
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 0, 4, 16),
              child: Text(
                _status!,
                style: TextStyle(
                    fontWeight: FontWeight.w600,
                    color:
                        _failed ? Theme.of(context).colorScheme.error : null),
              ),
            ),
          SettingsGroup(
            title: context.l10n.backupExportTitle,
            hint: context.l10n.backupScopeWarning,
            children: [
              SettingsRow(
                icon: Icons.save_alt_rounded,
                title: context.l10n.backupExportSave,
                onTap: _busy ? null : () => _export(_saveFile),
              ),
              if (_phone)
                SettingsRow(
                  icon: Icons.share_rounded,
                  title: context.l10n.backupExportShare,
                  onTap: _busy ? null : () => _export(_shareFile),
                ),
              SettingsRow(
                icon: Icons.copy_rounded,
                title: context.l10n.backupExportCopy,
                onTap: _busy ? null : () => _export(_copy),
              ),
            ],
          ),
          SettingsGroup(
            title: context.l10n.backupImportTitle,
            children: [
              SettingsRow(
                icon: Icons.upload_file_rounded,
                title: context.l10n.backupImportFile,
                onTap: _busy ? null : () => _restore(null),
              ),
              SettingsBody(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    TextField(
                      controller: _import,
                      minLines: 3,
                      maxLines: 8,
                      onChanged: (_) => setState(() {}),
                      decoration: InputDecoration(
                          hintText: context.l10n.backupImportHint),
                    ),
                    const SizedBox(height: 12),
                    FilledButton(
                      onPressed: _busy || _import.text.trim().isEmpty
                          ? null
                          : () => _restore(_import.text),
                      child: Text(context.l10n.backupImportApply),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  void _setBusy(bool busy) {
    if (mounted) setState(() => _busy = busy);
  }

  void _show(String? status, {bool failed = false}) {
    if (!mounted) return;
    setState(() {
      _status = status;
      _failed = failed;
    });
  }

  /// [deliver] gives the message to show, or null when the user went back.
  Future<void> _export(
      Future<String?> Function(String text, String name) deliver) async {
    final config = widget.appState.config;
    if (config == null) return;
    _show(null);
    final passphrase = await askBackupPassphrase(context, create: true);
    if (passphrase == null || !mounted) return;
    _setBusy(true);
    try {
      final text = await AccountBackup.export(widget.appState, passphrase);
      _show(await deliver(text, BackupCodec.suggestedFileName(config)));
    } catch (e) {
      if (mounted) _show(backupErrorText(context, e), failed: true);
    } finally {
      _setBusy(false);
    }
  }

  Future<String?> _saveFile(String text, String name) async {
    final done = context.l10n.backupExportSaved;
    if (Platform.isAndroid) {
      return await DocumentSaver.save(name: name, text: text) ? done : null;
    }
    // iOS saves to Files from the share sheet.
    if (Platform.isIOS) return _shareFile(text, name);
    final place = await getSaveLocation(
      acceptedTypeGroups: [
        XTypeGroup(label: context.l10n.fileTypeJson, extensions: const ['json'])
      ],
      suggestedName: name,
    );
    if (place == null) return null;
    await File(place.path).writeAsString(text, flush: true);
    return done;
  }

  Future<String?> _shareFile(String text, String name) async {
    final dir = await getTemporaryDirectory();
    final file = File('${dir.path}/$name');
    await file.writeAsBytes(utf8.encode(text), flush: true);
    await SharePlus.instance.share(ShareParams(
      files: [XFile(file.path, mimeType: 'application/json', name: name)],
    ));
    return null;
  }

  Future<String?> _copy(String text, String name) async {
    final done = context.l10n.backupExportOk;
    await Clipboard.setData(ClipboardData(text: text));
    return done;
  }

  /// Imports [text], or a file chosen by the user.
  Future<void> _restore(String? text) async {
    _show(null);
    try {
      final raw = text ?? await pickBackup(context);
      if (raw == null || !mounted) return;
      final done =
          await importBackup(context, widget.appState, raw, onBusy: _setBusy);
      if (!done || !mounted) return;
      _import.clear();
      _show(context.l10n.backupImportOk);
    } catch (e) {
      if (mounted) _show(backupErrorText(context, e), failed: true);
    }
  }
}
