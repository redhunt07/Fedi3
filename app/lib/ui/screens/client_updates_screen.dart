/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:ffi' show Abi;
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:path_provider/path_provider.dart';
import 'package:url_launcher/url_launcher.dart';

import '../../l10n/l10n_ext.dart';
import '../../services/client_update_service.dart';
import '../../services/store_install.dart';
import '../widgets/markdown_view.dart';
import '../widgets/settings_group.dart';

String get clientArchitecture => Abi.current().toString().split('_').last;

class ClientUpdatesScreen extends StatefulWidget {
  const ClientUpdatesScreen({super.key, this.service});
  final ClientUpdateService? service;

  @override
  State<ClientUpdatesScreen> createState() => _ClientUpdatesScreenState();
}

class _ClientUpdatesScreenState extends State<ClientUpdatesScreen> {
  late final _service = widget.service ?? ClientUpdateService();
  ClientUpdate? _update;
  VerifiedClientUpdate? _downloaded;
  bool _busy = false;
  bool _checked = false;
  bool _installed = false;
  double? _progress;
  String? _error;
  String? _storeVersion;

  @override
  void initState() {
    super.initState();
    installedFromStore ? _readVersion() : _check();
  }

  Future<void> _readVersion() async {
    final info = await PackageInfo.fromPlatform();
    if (mounted) setState(() => _storeVersion = info.version);
  }

  Future<void> _check() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final update = await _service.check(
          os: Platform.operatingSystem, architecture: clientArchitecture);
      if (!mounted) return;
      setState(() {
        _update = update;
        _checked = true;
        _downloaded = null;
        _installed = false;
      });
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _download() async {
    if (_busy || _update == null) return;
    setState(() {
      _busy = true;
      _error = null;
      _progress = 0;
    });
    try {
      final package = await _service
          .download(_update!, await getTemporaryDirectory(),
              onProgress: (received, total) {
        if (mounted) setState(() => _progress = received / total);
      });
      if (mounted) setState(() => _downloaded = package);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) {
        setState(() {
          _busy = false;
          _progress = null;
        });
      }
    }
  }

  Future<void> _install() async {
    final package = _downloaded;
    final target = Platform.environment['APPIMAGE'];
    if (_busy || package == null || target == null) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await _service.installAppImage(package, target);
      if (mounted) setState(() => _installed = true);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _open(Uri uri) async {
    try {
      if (!await launchUrl(uri, mode: LaunchMode.externalApplication)) {
        throw const ClientUpdateException('Cannot open update location');
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  @override
  Widget build(BuildContext context) {
    final l10n = context.l10n;
    if (installedFromStore) {
      return Scaffold(
        appBar: AppBar(title: Text(l10n.clientUpdatesTitle)),
        body: SettingsPage(children: [
          SettingsGroup(children: [
            SettingsRow(
              icon: Icons.verified_outlined,
              title: l10n.clientUpdatesStore,
              subtitle: _storeVersion == null
                  ? null
                  : l10n.clientUpdatesVersion(_storeVersion!),
            ),
          ]),
        ]),
      );
    }
    final update = _update;
    final package = _downloaded;
    final canInstall = Platform.isLinux &&
        (Platform.environment['APPIMAGE']?.endsWith('.AppImage') ?? false);
    return Scaffold(
      appBar: AppBar(title: Text(l10n.clientUpdatesTitle)),
      body: SettingsPage(children: [
        SettingsGroup(
          hint: l10n.clientUpdatesHint,
          children: [
            SettingsRow(
              icon: update?.available == true
                  ? Icons.system_update_alt_rounded
                  : Icons.verified_outlined,
              title: !_checked || _error != null
                  ? l10n.clientUpdatesTitle
                  : update?.available == true
                      ? l10n.clientUpdatesAvailable(update!.version.toString())
                      : l10n.clientUpdatesCurrent,
              subtitle: update == null || !_checked || _error != null
                  ? null
                  : l10n.clientUpdatesVersion(update.currentVersion.toString()),
            ),
            if (_busy) LinearProgressIndicator(value: _progress, minHeight: 2),
            SettingsBody(
              child: OutlinedButton.icon(
                  onPressed: _busy ? null : _check,
                  icon: const Icon(Icons.refresh),
                  label: Text(l10n.clientUpdatesCheck)),
            ),
          ],
        ),
        if (_error != null)
          SettingsNotice(
            error: true,
            icon: Icons.error_outline_rounded,
            text: l10n.err(_error!),
          ),
        if (update?.available == true)
          SettingsGroup(
            children: [
              if (update!.notes.isNotEmpty)
                SettingsBody(child: MarkdownView(text: update.notes)),
              SettingsRow(
                icon: Icons.open_in_new_rounded,
                title: l10n.clientUpdatesRelease,
                onTap: () => _open(update.releaseUrl),
              ),
              if (update.asset == null)
                SettingsBody(child: Text(l10n.clientUpdatesManual)),
              if (update.asset != null && package == null)
                SettingsBody(
                  child: FilledButton.icon(
                      onPressed: _busy ? null : _download,
                      icon: const Icon(Icons.download),
                      label: Text(l10n.clientUpdatesDownload)),
                ),
            ],
          ),
        if (package != null)
          SettingsGroup(
            children: [
              SettingsBody(
                title: l10n.clientUpdatesVerified,
                child: SelectableText(package.file.path),
              ),
              if (canInstall && !_installed)
                SettingsBody(
                  child: FilledButton(
                      onPressed: _busy ? null : _install,
                      child: Text(l10n.clientUpdatesInstall)),
                ),
              if (!canInstall) ...[
                SettingsBody(child: Text(l10n.clientUpdatesManual)),
                SettingsRow(
                  icon: Icons.folder_open_outlined,
                  title: l10n.clientUpdatesFolder,
                  onTap: () => _open(package.file.parent.uri),
                ),
              ],
              if (_installed)
                SettingsBody(child: Text(l10n.clientUpdatesRestart)),
            ],
          ),
      ]),
    );
  }
}
