/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mime/mime.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/profile_content.dart';
import '../../services/actor_repository.dart';
import '../../services/media_upload_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';
import '../utils/post_layout.dart';
import '../widgets/profile_header.dart';
import '../widgets/settings_group.dart';
import '../utils/file_error.dart';
import '../widgets/network_picture.dart';

class ProfileEditScreen extends StatefulWidget {
  const ProfileEditScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<ProfileEditScreen> createState() => _ProfileEditScreenState();
}

class _ProfileEditScreenState extends State<ProfileEditScreen> {
  late CoreConfig _cfg;
  late final TextEditingController _displayName;
  late final TextEditingController _summary;
  bool _locked = false;
  bool _saving = false;
  String? _error;

  _MediaKind? _uploadingKind;
  _MediaKind? _draggingKind;
  String? _avatarPreviewPath;
  String? _bannerPreviewPath;
  String? _backgroundPreviewPath;

  @override
  void initState() {
    super.initState();
    _cfg = widget.appState.config!;
    _displayName = TextEditingController(text: _cfg.displayName);
    _summary =
        TextEditingController(text: ProfileContent.toPlainText(_cfg.summary));
    _locked = _cfg.manuallyApprovesFollowers;
  }

  @override
  void dispose() {
    _displayName.dispose();
    _summary.dispose();
    super.dispose();
  }

  bool get _dirty {
    final saved = widget.appState.config;
    return saved != null &&
        (_cfg.iconUrl != saved.iconUrl ||
            _cfg.imageUrl != saved.imageUrl ||
            _cfg.backgroundUrl != saved.backgroundUrl ||
            !identical(_cfg.profileFields, saved.profileFields) ||
            _displayName.text.trim() != saved.displayName.trim() ||
            _summary.text != ProfileContent.toPlainText(saved.summary) ||
            _locked != saved.manuallyApprovesFollowers);
  }

  Future<void> _askToLeave() async {
    final l = context.l10n;
    final leave = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.profileDiscardTitle),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.profileKeepEditing)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l.profileDiscard)),
        ],
      ),
    );
    if (leave == true && mounted) Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final busy = _saving || _uploadingKind != null;
    return PopScope(
      canPop: !_dirty && !_saving,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop && !_saving) _askToLeave();
      },
      child: Scaffold(
        backgroundColor: postBackground(context),
        appBar: AppBar(
          title: Text(l.profileEditAction),
          actions: [
            Padding(
              padding: const EdgeInsets.only(right: 8),
              child: TextButton(
                onPressed: busy || !_dirty ? null : _save,
                child: _saving
                    ? const SizedBox.square(
                        dimension: 18,
                        child: CircularProgressIndicator(strokeWidth: 2))
                    : Text(l.profileSave),
              ),
            ),
          ],
        ),
        body: Center(
          child: ConstrainedBox(
            constraints:
                const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
            child: ListView(
              keyboardDismissBehavior: ScrollViewKeyboardDismissBehavior.onDrag,
              padding: const EdgeInsets.only(bottom: 32),
              children: [
                // The page as the others see it: a tap changes a picture.
                MediaQuery.removeViewPadding(
                  context: context,
                  removeTop: true,
                  child: _preview(context),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
                  child: _form(context, busy: busy),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _preview(BuildContext context) => ListenableBuilder(
        listenable: _displayName,
        builder: (context, _) {
          final name = _displayName.text.trim();
          return Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              ProfileCover(
                rounded: !postsEdgeToEdge(context),
                coverUrl: _cfg.imageUrl,
                cover: _picture(
                  context,
                  _MediaKind.banner,
                  local: _bannerPreviewPath,
                  child: CoverImage(url: _cfg.imageUrl),
                ),
                avatar: SizedBox.square(
                  dimension: ProfileCover.avatarSize,
                  child: ClipOval(
                    child: _picture(
                      context,
                      _MediaKind.avatar,
                      local: _avatarPreviewPath,
                      child: _avatarImage(context),
                    ),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 12),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      name.isEmpty ? _cfg.username : name,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context)
                          .textTheme
                          .headlineSmall
                          ?.copyWith(
                              fontWeight: FontWeight.w800, letterSpacing: -0.3),
                    ),
                    Text(
                      '@${_cfg.username}@${_cfg.domain}',
                      style: TextStyle(
                        color: Theme.of(context).colorScheme.onSurfaceVariant,
                        fontSize: UiTokens.textBody,
                      ),
                    ),
                  ],
                ),
              ),
            ],
          );
        },
      );

  Widget _form(BuildContext context, {required bool busy}) {
    final l = context.l10n;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(bottom: 12),
            child: Text(
              _error!,
              style: TextStyle(color: Theme.of(context).colorScheme.error),
            ),
          ),
        TextField(
          controller: _displayName,
          enabled: !busy,
          textCapitalization: TextCapitalization.words,
          decoration: InputDecoration(labelText: l.profileDisplayName),
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: 14),
        TextField(
          controller: _summary,
          enabled: !busy,
          minLines: 3,
          maxLines: 8,
          textCapitalization: TextCapitalization.sentences,
          decoration: InputDecoration(
              labelText: l.profileBio, alignLabelWithHint: true),
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: 24),
        SettingsGroup(
          title: l.profileBackground,
          hint: l.profilePicturesHint,
          children: [
            SizedBox(
              height: 140,
              child: _picture(
                context,
                _MediaKind.background,
                local: _backgroundPreviewPath,
                child: _backgroundImage(context),
              ),
            ),
          ],
        ),
        SettingsGroup(
          title: l.profileFieldsTitle,
          children: [
            for (final entry in _cfg.profileFields)
              SettingsRow(
                title:
                    entry.name.isEmpty ? l.profileFieldNameEmpty : entry.name,
                subtitle: ProfileContent.toPlainText(entry.value),
                onTap: busy ? null : () => _editField(entry),
                trailing: IconButton(
                  tooltip: l.profileFieldRemove,
                  icon: const Icon(Icons.remove_circle_outline_rounded),
                  onPressed: busy ? null : () => _removeField(entry),
                ),
              ),
            SettingsRow(
              icon: Icons.add_rounded,
              title: l.profileFieldAdd,
              trailing: const SizedBox.shrink(),
              onTap: busy ? null : _addField,
            ),
          ],
        ),
        SettingsGroup(
          title: l.privacyTitle,
          children: [
            SettingsSwitch(
              title: l.privacyLockedAccount,
              subtitle: l.privacyLockedAccountHint,
              value: _locked,
              onChanged: busy ? null : (v) => setState(() => _locked = v),
            ),
          ],
        ),
      ],
    );
  }

  void _removeField(ProfileFieldKV entry) => setState(() {
        _cfg = _copyCfg(
          profileFields:
              _cfg.profileFields.where((f) => !identical(f, entry)).toList(),
        );
      });

  /// Cover or picture: a tap opens its menu, a file can be dropped on it.
  Widget _picture(
    BuildContext context,
    _MediaKind kind, {
    required String? local,
    required Widget child,
  }) {
    final l = context.l10n;
    return DropTarget(
      onDragEntered: (_) => _dragging(kind, true),
      onDragExited: (_) => _dragging(kind, false),
      onDragDone: (details) => _onDrop(details, kind),
      child: Semantics(
        button: true,
        label: switch (kind) {
          _MediaKind.avatar => l.profileAvatar,
          _MediaKind.banner => l.profileBanner,
          _MediaKind.background => l.profileBackground,
        },
        child: Stack(
          fit: StackFit.expand,
          children: [
            if (local != null)
              Image.file(File(local),
                  fit: BoxFit.cover,
                  cacheWidth: 1200,
                  errorBuilder: (_, __, ___) => child)
            else
              child,
            ColoredBox(
              color: _draggingKind == kind
                  ? Theme.of(context).colorScheme.primary.withAlpha(120)
                  : Colors.black26,
              child: Center(
                child: _uploadingKind == kind
                    ? const SizedBox.square(
                        dimension: 28,
                        child: CircularProgressIndicator(
                            strokeWidth: 2.5, color: Colors.white),
                      )
                    : const Icon(Icons.photo_camera_outlined,
                        color: Colors.white,
                        size: 30,
                        shadows: [Shadow(blurRadius: 8)]),
              ),
            ),
            Material(
              type: MaterialType.transparency,
              child: InkWell(
                onTap: _saving || _uploadingKind != null
                    ? null
                    : () => _pictureMenu(kind),
              ),
            ),
          ],
        ),
      ),
    );
  }

  void _dragging(_MediaKind kind, bool value) =>
      setState(() => _draggingKind = value ? kind : null);

  void _setPreview(_MediaKind kind, String? path) {
    switch (kind) {
      case _MediaKind.avatar:
        _avatarPreviewPath = path;
      case _MediaKind.banner:
        _bannerPreviewPath = path;
      case _MediaKind.background:
        _backgroundPreviewPath = path;
    }
  }

  void _setImage(_MediaKind kind, String url, String mediaType) =>
      _cfg = switch (kind) {
        _MediaKind.avatar => _copyCfg(iconUrl: url, iconMediaType: mediaType),
        _MediaKind.banner => _copyCfg(imageUrl: url, imageMediaType: mediaType),
        _MediaKind.background =>
          _copyCfg(backgroundUrl: url, backgroundMediaType: mediaType),
      };

  Future<void> _pictureMenu(_MediaKind kind) async {
    final l = context.l10n;
    final url = switch (kind) {
      _MediaKind.avatar => _cfg.iconUrl,
      _MediaKind.banner => _cfg.imageUrl,
      _MediaKind.background => _cfg.backgroundUrl,
    };
    if (url.trim().isEmpty) {
      await _pickAndUpload(kind);
      return;
    }
    final remove = await showAppSheet<bool>(
      context: context,
      showDragHandle: true,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          ListTile(
            leading: const Icon(Icons.photo_library_outlined),
            title: Text(l.profileChoosePhoto),
            onTap: () => Navigator.of(context).pop(false),
          ),
          ListTile(
            leading: Icon(Icons.delete_outline_rounded,
                color: Theme.of(context).colorScheme.error),
            title: Text(l.profileRemoveImage),
            onTap: () => Navigator.of(context).pop(true),
          ),
        ],
      ),
    );
    if (!mounted || remove == null) return;
    if (remove) {
      _removeImage(kind);
    } else {
      await _pickAndUpload(kind);
    }
  }

  Widget _backgroundImage(BuildContext context) {
    final empty = ColoredBox(
        color: Theme.of(context).colorScheme.surfaceContainerHighest);
    final url = _cfg.backgroundUrl.trim();
    return url.isEmpty
        ? empty
        : networkPicture(url,
            fit: BoxFit.cover,
            cacheWidth: 1200,
            errorBuilder: (_, __, ___) => empty);
  }

  Widget _avatarImage(BuildContext context) {
    final fallback = ColoredBox(
      color: Theme.of(context).colorScheme.surfaceContainerHighest,
      child: const SizedBox.expand(),
    );
    final url = _cfg.iconUrl.trim();
    return url.isEmpty
        ? fallback
        : networkPicture(url,
            fit: BoxFit.cover,
            cacheWidth: 384,
            errorBuilder: (_, __, ___) => fallback);
  }

  Future<void> _onDrop(DropDoneDetails details, _MediaKind kind) async {
    _dragging(kind, false);
    final file = _firstImage(details.files);
    if (file == null) {
      setState(() => _error = context.l10n.fileErrUnsupported);
      return;
    }
    await _uploadImage(File(file.path), kind);
  }

  XFile? _firstImage(List<XFile> files) {
    for (final file in files) {
      final mime = lookupMimeType(file.path);
      if (mime != null && mime.startsWith('image/')) return file;
    }
    return null;
  }

  Future<void> _pickAndUpload(_MediaKind kind) async {
    const groups = <XTypeGroup>[
      XTypeGroup(
        label: 'Images',
        extensions: [
          'png',
          'jpg',
          'jpeg',
          'gif',
          'webp',
          'bmp',
          'tif',
          'tiff',
          'avif',
          'heic',
          'heif'
        ],
      ),
    ];
    try {
      final file = await openFile(acceptedTypeGroups: groups);
      if (file == null) return;
      await _uploadImage(File(file.path), kind);
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = _uploadError(e));
    }
  }

  String _uploadError(Object error) =>
      fileErrorText(context, error) ??
      context.l10n.profileErrUpload(error.toString());

  Future<void> _uploadImage(File file, _MediaKind kind) async {
    if (!widget.appState.isRunning) {
      setState(() => _error = context.l10n.profileErrCoreNotRunning);
      return;
    }
    if (_uploadingKind != null) return;

    setState(() {
      _uploadingKind = kind;
      _error = null;
      _setPreview(kind, file.path);
    });

    try {
      final bytes = await file.readAsBytes();
      await MediaUploadService.checkAnimation(bytes);
      final name = file.path.split(RegExp(r'[\\/]+')).last;
      final resp = await MediaUploadService.upload(
        CoreApi(config: _cfg),
        bytes: bytes,
        filename: name.isEmpty ? 'upload.bin' : name,
        picture: true,
      );
      final url = (resp['url'] as String?)?.trim() ?? '';
      final mediaType = (resp['mediaType'] as String?)?.trim() ??
          (resp['media_type'] as String?)?.trim() ??
          lookupMimeType(name) ??
          '';
      if (url.isEmpty) throw StateError('upload missing url');

      if (!mounted) return;
      setState(() => _setImage(kind, url, mediaType));
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _setPreview(kind, null);
        _error = _uploadError(e);
      });
    } finally {
      if (mounted) setState(() => _uploadingKind = null);
    }
  }

  void _removeImage(_MediaKind kind) {
    setState(() {
      _setPreview(kind, null);
      _setImage(kind, '', '');
    });
  }

  Future<void> _addField() async {
    final name = TextEditingController();
    final value = TextEditingController();
    final ok = await _showFieldDialog(
        nameCtrl: name, valueCtrl: value, title: context.l10n.profileFieldAdd);
    if (!mounted) return;
    if (!ok) return;
    final n = name.text.trim();
    final v = value.text.trim();
    if (n.isEmpty || v.isEmpty) return;
    setState(() {
      _cfg = _copyCfg(profileFields: [
        ..._cfg.profileFields,
        ProfileFieldKV(name: n, value: v)
      ]);
    });
  }

  Future<void> _editField(ProfileFieldKV entry) async {
    final name = TextEditingController(text: entry.name);
    final value =
        TextEditingController(text: ProfileContent.toPlainText(entry.value));
    final ok = await _showFieldDialog(
        nameCtrl: name, valueCtrl: value, title: context.l10n.profileFieldEdit);
    if (!mounted) return;
    if (!ok) return;
    final n = name.text.trim();
    final v = value.text.trim();
    setState(() {
      _cfg = _copyCfg(
        profileFields: _cfg.profileFields
            .map((f) =>
                identical(f, entry) ? ProfileFieldKV(name: n, value: v) : f)
            .toList(),
      );
    });
  }

  Future<bool> _showFieldDialog({
    required TextEditingController nameCtrl,
    required TextEditingController valueCtrl,
    required String title,
  }) async {
    return (await showDialog<bool>(
          context: context,
          builder: (ctx) {
            return AlertDialog(
              title: Text(title),
              content: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  TextField(
                      controller: nameCtrl,
                      decoration: InputDecoration(
                          labelText: context.l10n.profileFieldName)),
                  const SizedBox(height: 10),
                  TextField(
                    controller: valueCtrl,
                    maxLines: 3,
                    decoration: InputDecoration(
                        labelText: context.l10n.profileFieldValue),
                  ),
                ],
              ),
              actions: [
                TextButton(
                    onPressed: () => Navigator.of(ctx).pop(false),
                    child: Text(context.l10n.cancel)),
                FilledButton(
                    onPressed: () => Navigator.of(ctx).pop(true),
                    child: Text(context.l10n.save)),
              ],
            );
          },
        )) ??
        false;
  }

  CoreConfig _copyCfg({
    String? iconUrl,
    String? iconMediaType,
    String? imageUrl,
    String? imageMediaType,
    String? backgroundUrl,
    String? backgroundMediaType,
    List<ProfileFieldKV>? profileFields,
  }) {
    final c = _cfg;
    return c.copyWith(
      displayName: _displayName.text.trim(),
      summary: _summary.text,
      iconUrl: iconUrl ?? c.iconUrl,
      iconMediaType: iconMediaType ?? c.iconMediaType,
      imageUrl: imageUrl ?? c.imageUrl,
      imageMediaType: imageMediaType ?? c.imageMediaType,
      backgroundUrl: backgroundUrl ?? c.backgroundUrl,
      backgroundMediaType: backgroundMediaType ?? c.backgroundMediaType,
      profileFields: profileFields ?? c.profileFields,
      manuallyApprovesFollowers: _locked,
    );
  }

  Future<void> _save() async {
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      final updated = _copyCfg();
      await widget.appState.replaceConfig(updated);
      try {
        await CoreApi(config: updated).refreshProfile();
        final base =
            updated.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '');
        final username = updated.username.trim();
        if (base.isNotEmpty && username.isNotEmpty) {
          await ActorRepository.instance.refreshActor('$base/users/$username');
        }
      } catch (_) {
        // Best-effort: actor update will be retried later by followers.
      }
      if (!mounted) return;
      setState(() => _cfg = updated);
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.profileSavedOk)));
      if (ModalRoute.of(context)?.isCurrent ?? false) {
        Navigator.of(context).pop();
      }
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = context.l10n.profileErrSave(e.toString()));
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }
}

enum _MediaKind { avatar, banner, background }
