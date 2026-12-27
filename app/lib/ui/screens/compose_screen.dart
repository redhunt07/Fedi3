/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_selector/file_selector.dart';

import '../../core/core_api.dart';
import '../../services/media_upload_service.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../state/app_state.dart';
import '../../state/draft_store.dart';
import '../../state/note_edits.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';
import '../utils/media_url.dart';
import '../utils/note_text.dart';
import '../widgets/emoji_picker.dart';
import '../widgets/rich_composer.dart';
import '../../state/emoji_recent_store.dart';
import '../../state/direct_recipient_store.dart';
import '../../utils/mfm_codec.dart';
import '../widgets/media_caption_field.dart';
import '../widgets/video_progress.dart';

/// A published post to change, as its server has it now.
class PostToEdit {
  const PostToEdit({
    required this.note,
    required this.to,
    required this.cc,
    required this.attachments,
  });

  final Note note;
  final List<String> to;
  final List<String> cc;

  /// As in the ActivityPub object.
  final List<dynamic> attachments;

  /// Everybody who received the post gets the change: the audience is fixed.
  String get visibility {
    const public = 'https://www.w3.org/ns/activitystreams#Public';
    if (to.contains(public)) return 'public';
    if (cc.contains(public)) return 'home';
    return [...to, ...cc].any((id) => id.endsWith('/followers'))
        ? 'followers'
        : 'direct';
  }
}

/// Page to write a post, or to change [editing]. The text is written in a
/// boxed editor with a full formatting toolbar on top, a live preview and a
/// word/character count, the same when writing a new post and when editing a
/// published one.
class ComposeScreen extends StatefulWidget {
  const ComposeScreen({super.key, required this.appState, this.editing});

  final AppState appState;
  final PostToEdit? editing;

  @override
  State<ComposeScreen> createState() => _ComposeScreenState();
}

class _ComposeScreenState extends State<ComposeScreen> {
  final _text = TextEditingController();
  final _cw = TextEditingController();
  String _visibility = 'public';
  final _directTo = TextEditingController();
  List<String> _directRecent = const [];
  bool _cwEnabled = false;
  bool _sensitive = false;
  bool _posting = false;
  bool _dragging = false;
  String? _status;
  String? _draftStatus;
  final _media = <_PickedMedia>[];
  bool _restoredDraft = false;
  bool _hasText = false;
  Timer? _draftDebounce;

  PostToEdit? get _editing => widget.editing;

  /// A story or a reel is its one video or photo.
  bool get _mediaFixed => _editing?.note.isVisual ?? false;

  bool get _touchPlatform => Platform.isAndroid || Platform.isIOS;

  bool get _canSend =>
      widget.appState.isRunning &&
      !_posting &&
      // AW-06: an empty post cannot be submitted.
      (_hasText || (_editing != null && _media.isNotEmpty));

  @override
  void initState() {
    super.initState();
    if (_editing case final post?) {
      _loadPost(post);
    } else {
      _loadDraft();
      _loadDirectRecent();
      _text.addListener(_scheduleDraftSave);
    }
    _text.addListener(_onTextChanged);
  }

  void _loadPost(PostToEdit post) {
    final text = MfmCodec.fromHtml(post.note.contentHtml);
    _text.value = TextEditingValue(
        text: text, selection: TextSelection.collapsed(offset: text.length));
    _hasText = text.isNotEmpty;
    _cw.text = noteHtmlToPlainText(post.note.summary);
    _cwEnabled = _cw.text.isNotEmpty;
    _visibility = post.visibility;
    _media.addAll(post.attachments.map(_PickedMedia.ofPost).nonNulls);
    // A warning alone marks the post as well, without a choice of the author.
    _sensitive = post.note.sensitive && (_media.isNotEmpty || !_cwEnabled);
    _unchanged = _contents;
  }

  /// All that can be changed, to compare.
  String get _contents => jsonEncode([
        _text.text,
        if (_cwEnabled) _cw.text,
        _sensitive,
        for (final media in _media) [identityHashCode(media), media.caption],
      ]);
  String? _unchanged;

  /// A new post stays as a draft, the changes to a published one do not.
  Future<void> _leaveEdit() async {
    if (_posting) return;
    if (_contents == _unchanged) return Navigator.of(context).pop();
    final l10n = context.l10n;
    final leave = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l10n.profileDiscardTitle),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l10n.profileKeepEditing)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l10n.profileDiscard)),
        ],
      ),
    );
    if (leave == true && mounted) Navigator.of(context).pop();
  }

  @override
  void dispose() {
    _draftDebounce?.cancel();
    _text.removeListener(_onTextChanged);
    _text.removeListener(_scheduleDraftSave);
    _text.dispose();
    _cw.dispose();
    _directTo.dispose();
    super.dispose();
  }

  Future<void> _loadDirectRecent() async {
    final recent = await DirectRecipientStore.read();
    if (!mounted) return;
    setState(() => _directRecent = recent);
  }

  String _mediaTitle(BuildContext context) => _touchPlatform
      ? context.l10n.composeAddMediaTitle
      : context.l10n.composeDropMediaTitle;

  String _mediaHint(BuildContext context) => _touchPlatform
      ? context.l10n.composeAddMediaHint
      : context.l10n.composeDropMediaHint;

  @override
  Widget build(BuildContext context) {
    final cfg = widget.appState.config!;
    final api = CoreApi(config: cfg);

    return Shortcuts(
      shortcuts: {
        // Windows/Linux.
        LogicalKeySet(LogicalKeyboardKey.control, LogicalKeyboardKey.enter):
            const _SubmitComposeIntent(),
        LogicalKeySet(
                LogicalKeyboardKey.control, LogicalKeyboardKey.numpadEnter):
            const _SubmitComposeIntent(),
        // macOS.
        LogicalKeySet(LogicalKeyboardKey.meta, LogicalKeyboardKey.enter):
            const _SubmitComposeIntent(),
        LogicalKeySet(LogicalKeyboardKey.meta, LogicalKeyboardKey.numpadEnter):
            const _SubmitComposeIntent(),
      },
      child: Actions(
        actions: {
          _SubmitComposeIntent: CallbackAction<_SubmitComposeIntent>(
            onInvoke: (_) {
              if (_canSend) _submit(api);
              return null;
            },
          ),
        },
        child: PopScope(
          canPop: _editing == null,
          onPopInvokedWithResult: (didPop, _) {
            if (!didPop) _leaveEdit();
          },
          child: Scaffold(
            appBar: AppBar(
              leading: const CloseButton(),
              title: _editing != null
                  ? Text(context.l10n.noteEditTitle)
                  : _draftStatus == null
                      ? Text(context.l10n.composeTitle)
                      : Text(
                          _draftStatus!,
                          style: TextStyle(
                              fontSize: 13,
                              fontWeight: FontWeight.w400,
                              color: Theme.of(context)
                                  .colorScheme
                                  .onSurfaceVariant),
                        ),
              actions: [
                if (_editing == null && (_hasText || _media.isNotEmpty))
                  IconButton(
                    tooltip: context.l10n.composeClearDraft,
                    onPressed: _posting ? null : _clearDraft,
                    icon: const Icon(Icons.delete_outline_rounded),
                  ),
                // The primary action sits where people look for it, always
                // visible above the keyboard instead of below the toolbar.
                Padding(
                  padding: const EdgeInsets.only(left: 4, right: 12),
                  child: Tooltip(
                    message: 'Ctrl+Enter',
                    child: FilledButton(
                      onPressed: _canSend ? () => _submit(api) : null,
                      style: FilledButton.styleFrom(
                          minimumSize: const Size(0, 40),
                          padding: const EdgeInsets.symmetric(horizontal: 22)),
                      child: Text(_editing == null
                          ? context.l10n.composePost
                          : context.l10n.noteEditSave),
                    ),
                  ),
                ),
              ],
              bottom: PreferredSize(
                preferredSize: const Size.fromHeight(2),
                child: _posting
                    ? const LinearProgressIndicator(minHeight: 2)
                    : const SizedBox(height: 2),
              ),
            ),
            body: DropTarget(
              enable: !_mediaFixed,
              onDragEntered: (_) => setState(() => _dragging = true),
              onDragExited: (_) => setState(() => _dragging = false),
              onDragDone: (detail) async {
                setState(() => _dragging = false);
                await _addFiles(detail.files);
              },
              child: Stack(
                children: [
                  ListView(
                    // Comfortable line length on desktop, full width on phones.
                    padding: EdgeInsets.symmetric(
                      horizontal: math.max(
                          16,
                          (MediaQuery.sizeOf(context).width -
                                  UiTokens.contentMaxWidth) /
                              2),
                      vertical: 16,
                    ),
                    children: _body(context),
                  ),
                  if (_dragging) _dropOverlay(context),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  List<Widget> _body(BuildContext context) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return [
      if (!widget.appState.isRunning) ...[
        Card(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Text(
              l10n.composeCoreNotRunning(l10n.navSettings, l10n.devCoreStart),
              style: TextStyle(color: scheme.error),
            ),
          ),
        ),
        const SizedBox(height: 12),
      ],
      // The boxed editor with the full toolbar on top, the writing sheet and
      // the word/character count underneath.
      RichComposer(
        controller: _text,
        hintText: l10n.composeWhatsHappening,
        enabled: widget.appState.isRunning && !_posting,
        onEmoji: () async {
          final picked =
              await EmojiPicker.show(context, prefs: widget.appState.prefs);
          if (picked != null) await EmojiRecentStore.add(picked);
          return picked;
        },
        onMedia: _mediaFixed ? null : _pickFiles,
      ),
      if (_editing == null && _draftStatus != null) ...[
        const SizedBox(height: 8),
        Text(
          _draftStatus!,
          style: TextStyle(color: scheme.onSurfaceVariant, fontSize: 12),
        ),
      ],
      const SizedBox(height: 12),
      // Emoji and media live in the editor toolbar; this row holds the post
      // options: content warning, sensitive media and the audience.
      Wrap(
        spacing: 10,
        runSpacing: 10,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          FilterChip(
            label: Text(l10n.composeContentWarningTitle),
            selected: _cwEnabled,
            onSelected: _posting
                ? null
                : (v) {
                    setState(() => _cwEnabled = v);
                    _scheduleDraftSave();
                  },
          ),
          if (_media.isNotEmpty || _sensitive)
            FilterChip(
              label: Text(l10n.composeSensitiveMediaTitle),
              selected: _sensitive,
              onSelected: _posting
                  ? null
                  : (v) {
                      setState(() => _sensitive = v);
                      _scheduleDraftSave();
                    },
            ),
          _visibilityChip(context),
        ],
      ),
      if (_cwEnabled) ...[
        const SizedBox(height: 10),
        TextField(
          key: const ValueKey('content-warning'),
          controller: _cw,
          decoration: InputDecoration(
            prefixIcon: const Icon(Icons.warning_amber_rounded),
            labelText: l10n.composeContentWarningTextLabel,
          ),
          onChanged: (_) => _scheduleDraftSave(),
        ),
      ],
      if (_visibility == 'direct' && _editing == null) ...[
        const SizedBox(height: 10),
        _DirectRecipientField(
          controller: _directTo,
          recent: _directRecent,
          label: l10n.composeVisibilityDirectLabel,
          hint: l10n.composeVisibilityDirectHint,
          onChanged: _scheduleDraftSave,
        ),
      ],
      // Phones have no drag and drop and the editor toolbar already attaches
      // media: the drop zone is desktop only.
      if (!_touchPlatform && !_mediaFixed) ...[
        const SizedBox(height: 10),
        _dropZone(context),
      ],
      const VideoProgress(),
      if (_status != null) ...[
        const SizedBox(height: 12),
        Text(
          _status!,
          style:
              TextStyle(color: _status!.startsWith('OK') ? null : scheme.error),
        ),
      ],
      if (_media.isNotEmpty) ...[
        const SizedBox(height: 12),
        Text(l10n.composeAttachments,
            style: const TextStyle(fontWeight: FontWeight.w700)),
        for (var i = 0; i < _media.length; i++) _mediaRow(context, i),
      ],
      const SizedBox(height: 24),
    ];
  }

  Widget _visibilityChip(BuildContext context) {
    final l10n = context.l10n;
    final (icon, label, _) = _audience(context, _visibility);
    final locked = _posting || _editing != null;
    return ActionChip(
      avatar: Icon(icon, size: 18),
      label: Text(label),
      tooltip: l10n.composeVisibilityTitle,
      onPressed: locked ? null : _pickAudience,
    );
  }

  Widget _dropZone(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest.withAlpha(120),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(
          color: _dragging ? scheme.primary : scheme.outlineVariant,
          width: _dragging ? 1.6 : 1,
        ),
      ),
      child: Row(
        children: [
          Container(
            width: 42,
            height: 42,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: scheme.primary.withAlpha(22),
            ),
            child: Icon(
              _dragging
                  ? Icons.file_download_rounded
                  : Icons.cloud_upload_outlined,
              color: scheme.primary,
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  _mediaTitle(context),
                  style: const TextStyle(
                      fontWeight: FontWeight.w700, fontSize: 13),
                ),
                const SizedBox(height: 2),
                Text(
                  _mediaHint(context),
                  style:
                      TextStyle(fontSize: 11.5, color: scheme.onSurfaceVariant),
                ),
              ],
            ),
          ),
          const SizedBox(width: 8),
          OutlinedButton.icon(
            onPressed: _posting ? null : _pickFiles,
            icon: const Icon(Icons.attach_file_rounded, size: 16),
            label: Text(context.l10n.composeChooseFiles),
          ),
        ],
      ),
    );
  }

  Widget _mediaRow(BuildContext context, int i) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final media = _media[i];
    Widget button(IconData icon, String tooltip, VoidCallback? onPressed) =>
        IconButton(
          tooltip: tooltip,
          visualDensity: VisualDensity.compact,
          color: scheme.onSurfaceVariant,
          onPressed: _posting ? null : onPressed,
          icon: Icon(icon, size: 22),
        );
    return Padding(
      key: ObjectKey(media),
      padding: const EdgeInsets.only(top: 12),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          DecoratedBox(
            decoration: BoxDecoration(
              color: scheme.surfaceContainerHighest,
              borderRadius: BorderRadius.circular(8),
            ),
            child: MediaThumb(
                bytes: media.bytes,
                name: media.name,
                url: _pictureOf(media),
                size: 88),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(media.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                              fontSize: 13, color: scheme.onSurfaceVariant)),
                    ),
                    if (_media.length > 1) ...[
                      button(
                          Icons.keyboard_arrow_up_rounded,
                          l10n.composeMoveUp,
                          i == 0
                              ? null
                              : () => setState(() => _swapMedia(i, i - 1))),
                      button(
                          Icons.keyboard_arrow_down_rounded,
                          l10n.composeMoveDown,
                          i == _media.length - 1
                              ? null
                              : () => setState(() => _swapMedia(i, i + 1))),
                    ],
                    if (!_mediaFixed)
                      button(Icons.close_rounded, l10n.composeRemoveMedia,
                          () => _removeMedia(i)),
                  ],
                ),
                MediaCaptionField(
                  initialValue: media.caption,
                  enabled: !_posting,
                  onChanged: (v) => media.caption = v,
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  String? _pictureOf(_PickedMedia media) {
    final published = media.published;
    if (published == null) return null;
    final picture = published.isPlayable
        ? published.previewUrl ?? videoPosterUrl(published.url)
        : published.mediaType.startsWith('image/')
            ? thumbUrl(published.url)
            : null;
    return picture == null
        ? null
        : resolveLocalMediaUrl(widget.appState.config, picture);
  }

  Widget _dropOverlay(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Positioned.fill(
      child: IgnorePointer(
        child: Container(
          margin: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: Color.alphaBlend(
                scheme.primary.withAlpha(24), scheme.surface.withAlpha(235)),
            borderRadius: BorderRadius.circular(20),
            border: Border.all(color: scheme.primary, width: 2),
          ),
          child: Center(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(Icons.file_download_rounded,
                    size: 40, color: scheme.primary),
                const SizedBox(height: 8),
                Text(context.l10n.composeDropMediaTitle,
                    style: const TextStyle(
                        fontSize: 17, fontWeight: FontWeight.w700)),
              ],
            ),
          ),
        ),
      ),
    );
  }

  static (IconData, String, String) _audience(
      BuildContext context, String visibility) {
    final l10n = context.l10n;
    return switch (visibility) {
      'public' => (
          Icons.public_rounded,
          l10n.composeVisibilityPublic,
          l10n.composeVisibilityPublicHint
        ),
      'home' => (
          Icons.home_outlined,
          l10n.composeVisibilityHome,
          l10n.composeVisibilityHomeHint
        ),
      'direct' => (
          Icons.mail_outline_rounded,
          l10n.composeVisibilityDirect,
          l10n.composeVisibilityDirectOnly
        ),
      _ => (
          Icons.lock_outline_rounded,
          l10n.composeVisibilityFollowers,
          l10n.composeVisibilityFollowersHint
        ),
    };
  }

  Future<void> _pickAudience() async {
    final picked = await showAppSheet<String>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => ListView(
        shrinkWrap: true,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 0, 24, 8),
            child: Text(context.l10n.composeVisibilityHint,
                style: Theme.of(context)
                    .textTheme
                    .titleMedium
                    ?.copyWith(fontWeight: FontWeight.w700)),
          ),
          for (final value in const ['public', 'home', 'followers', 'direct'])
            Builder(builder: (context) {
              final (icon, label, hint) = _audience(context, value);
              final chosen = value == _visibility;
              return ListTile(
                contentPadding: const EdgeInsets.symmetric(horizontal: 24),
                leading: Icon(icon),
                title: Text(label),
                subtitle: Text(hint),
                selected: chosen,
                trailing: chosen ? const Icon(Icons.check_rounded) : null,
                onTap: () => Navigator.of(context).pop(value),
              );
            }),
        ],
      ),
    );
    if (picked == null || !mounted) return;
    setState(() => _visibility = picked);
    _scheduleDraftSave();
  }

  void _onTextChanged() {
    final hasText = _text.text.trim().isNotEmpty;
    if (hasText != _hasText && mounted) {
      setState(() => _hasText = hasText);
    }
  }

  Future<void> _loadDraft() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final draft =
        await DraftStore.read(username: cfg.username, domain: cfg.domain);
    if (!mounted || draft == null) return;
    final hasText = draft.text.trim().isNotEmpty;
    if (!hasText) return;

    setState(() {
      _text.text = draft.text;
      _visibility = draft.visibility;
      _directTo.text = draft.directTo;
      _cw.text = draft.summary;
      _cwEnabled = draft.summary.trim().isNotEmpty;
      _sensitive = draft.sensitive;
      _restoredDraft = true;
      _draftStatus = context.l10n.composeDraftRestored;
    });
  }

  void _scheduleDraftSave() {
    if (!mounted || _editing != null) return;
    if (_posting) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;

    final txt = _text.text;
    final visibility = _visibility;
    final directTo = _directTo.text.trim();
    final summary = _cwEnabled ? _cw.text : '';
    final sensitive = _sensitive;
    final shouldSave = txt.trim().isNotEmpty || _restoredDraft;
    if (!shouldSave) return;

    _draftDebounce?.cancel();
    _draftDebounce = Timer(const Duration(milliseconds: 450), () async {
      final now = DateTime.now();
      final draft = ComposeDraft(
        text: txt,
        isPublic: visibility == 'public',
        summary: summary,
        sensitive: sensitive,
        visibility: visibility,
        directTo: directTo,
        updatedAtMs: now.millisecondsSinceEpoch,
      );
      await DraftStore.write(
          username: cfg.username, domain: cfg.domain, draft: draft);
      if (!mounted) return;
      setState(() {
        _draftStatus = context.l10n.composeDraftSaved;
      });
    });
  }

  Future<void> _clearDraft() async {
    if (_posting) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    await DraftStore.clear(username: cfg.username, domain: cfg.domain);
    if (!mounted) return;
    setState(() {
      _text.clear();
      _cw.clear();
      _directTo.clear();
      _media.clear();
      _status = null;
      _draftStatus = context.l10n.composeDraftCleared;
      _restoredDraft = false;
    });
  }

  Future<void> _pickFiles() async {
    if (_posting) return;
    try {
      final files = await openFiles();
      await _addFiles(files);
    } catch (e) {
      if (!mounted) return;
      setState(
          () => _status = context.l10n.composeErrUnableReadFile(e.toString()));
    }
  }

  Future<void> _addFiles(List<XFile> files) async {
    if (files.isEmpty) return;
    final room = 8 - _media.length;
    if (room <= 0) return;
    for (final file in files.take(room)) {
      try {
        final bytes = await file.readAsBytes();
        if (!mounted) return;
        setState(() {
          _media.add(_PickedMedia(
              name: file.name.isEmpty
                  ? context.l10n.composeFileFallback
                  : file.name,
              bytes: bytes));
        });
      } catch (e) {
        if (!mounted) return;
        setState(() =>
            _status = context.l10n.composeErrUnableReadFile(e.toString()));
      }
    }
  }

  Future<void> _submit(CoreApi api) async {
    final editing = _editing;
    if (_text.text.trim().isEmpty && editing == null) {
      setState(() => _status = context.l10n.composeErrEmptyContent);
      return;
    }
    if (editing == null &&
        _visibility == 'direct' &&
        _directTo.text.trim().isEmpty) {
      setState(() => _status = context.l10n.composeVisibilityDirectMissing);
      return;
    }
    setState(() {
      _posting = true;
      _status = null;
    });
    try {
      for (final media in _media) {
        if (media.bytes == null || media.coreMediaId != null) continue;
        final resp = await MediaUploadService.upload(api,
            bytes: media.bytes!, filename: media.name);
        final id = (resp['id'] as String?)?.trim() ?? '';
        if (id.isNotEmpty) media.coreMediaId = id;
      }
      if (editing == null) {
        await _publish(api);
        if (mounted) Navigator.of(context).maybePop();
      } else {
        await _saveEdit(api, editing);
        if (mounted) Navigator.of(context).pop();
      }
    } on MediaTooLargeException {
      if (mounted) setState(() => _status = context.l10n.visualFileTooLarge);
    } catch (e) {
      final refused = await widget.appState.isRelayRefusal(e);
      if (!mounted) return;
      setState(() => _status = refused
          ? '${context.l10n.relayRefusedTitle}. ${context.l10n.relayRefusedHint}'
          : context.l10n.composeErrGeneric(e.toString()));
    } finally {
      if (mounted) setState(() => _posting = false);
    }
  }

  Future<void> _publish(CoreApi api) async {
    final uploaded = _media.where((m) => m.coreMediaId != null);
    await api.postNote(
      // D4/H-62: the outbox content is text/html, so plain text must be
      // escaped and wrapped in HTML even when no MFM marker is present.
      content: MfmCodec.toHtml(_text.text),
      public: _visibility == 'public',
      mediaIds: [for (final m in uploaded) m.coreMediaId!],
      mediaCaptions: [for (final m in uploaded) m.caption],
      summary: _cwEnabled ? _cw.text : null,
      sensitive: _sensitive,
      visibility: _visibility,
      directTo: _directTo.text.trim().isEmpty ? null : _directTo.text.trim(),
    );
    if (_visibility == 'direct') {
      await DirectRecipientStore.add(_directTo.text.trim());
      final recent = await DirectRecipientStore.read();
      if (mounted) setState(() => _directRecent = recent);
    }
    final cfg = widget.appState.config;
    if (cfg != null) {
      await DraftStore.clear(username: cfg.username, domain: cfg.domain);
    }
    if (!mounted) return;
    setState(() {
      _status = context.l10n.composeQueuedOk;
      _text.clear();
      _cw.clear();
      _directTo.clear();
      _media.clear();
      _draftStatus = null;
      _restoredDraft = false;
    });
  }

  Future<void> _saveEdit(CoreApi api, PostToEdit post) async {
    final note = post.note;
    final content = MfmCodec.toHtml(_text.text);
    final summary = _cwEnabled ? _cw.text.trim() : '';
    final sensitive = _sensitive || summary.isNotEmpty;
    final attachments = [
      for (final media in _media)
        if (media.toAttachment() case final attachment?) attachment,
      // What is not a file, such as the page a post links.
      ...post.attachments.where((a) => _PickedMedia.ofPost(a) == null),
    ];
    await api.editNote(
      objectId: note.id,
      content: content,
      to: post.to,
      cc: post.cc,
      summary: summary,
      sensitive: sensitive,
      inReplyTo: note.inReplyTo,
      attachments: attachments,
    );
    // The core knows the addresses of the new files.
    Note? saved;
    try {
      final object = await api.fetchCachedObject(note.id);
      if (object != null) saved = Note.tryParse(object);
    } on CoreApiException catch (error) {
      debugPrint('Edited post not read again: $error');
    }
    NoteEdits.add(
      note,
      saved ??
          Note(
            id: note.id,
            attributedTo: note.attributedTo,
            contentHtml: content,
            summary: summary,
            sensitive: sensitive,
            published: note.published,
            inReplyTo: note.inReplyTo,
            attachments: NoteAttachment.parseList(attachments),
            emojis: note.emojis,
            hashtags: note.hashtags,
            visualKind: note.visualKind,
            expiresAt: note.expiresAt,
            liveReplay: note.liveReplay,
          ),
    );
  }

  void _removeMedia(int i) => setState(() {
        _media.removeAt(i);
        // The choice was about the media.
        if (_media.isEmpty) _sensitive = false;
      });

  void _swapMedia(int a, int b) {
    if (a < 0 || b < 0 || a >= _media.length || b >= _media.length) return;
    final tmp = _media[a];
    _media[a] = _media[b];
    _media[b] = tmp;
  }
}

class _DirectRecipientField extends StatelessWidget {
  const _DirectRecipientField({
    required this.controller,
    required this.recent,
    required this.label,
    required this.hint,
    required this.onChanged,
  });

  final TextEditingController controller;
  final List<String> recent;
  final String label;
  final String hint;
  final VoidCallback onChanged;

  @override
  Widget build(BuildContext context) {
    return Autocomplete<String>(
      optionsBuilder: (value) {
        final q = value.text.trim().toLowerCase();
        if (q.isEmpty) return recent;
        return recent.where((r) => r.toLowerCase().contains(q));
      },
      onSelected: (v) {
        controller.text = v;
        onChanged();
      },
      fieldViewBuilder: (context, textCtrl, focusNode, onFieldSubmitted) {
        textCtrl.value = controller.value;
        return TextField(
          controller: textCtrl,
          focusNode: focusNode,
          decoration: InputDecoration(labelText: label, hintText: hint),
          onChanged: (_) {
            controller.value = textCtrl.value;
            onChanged();
          },
          onSubmitted: (_) => onFieldSubmitted(),
        );
      },
    );
  }
}

class _PickedMedia {
  _PickedMedia({required this.name, required Uint8List this.bytes})
      : published = null,
        _raw = null;

  _PickedMedia._published(NoteAttachment this.published, this._raw)
      : name = Uri.tryParse(published.url)?.pathSegments.lastOrNull ?? '',
        bytes = null,
        caption = published.caption ?? '';

  /// A file of a published post. Null when [raw] is something else.
  static _PickedMedia? ofPost(dynamic raw) {
    final attachment = NoteAttachment.parseList(raw).firstOrNull;
    return attachment == null ? null : _PickedMedia._published(attachment, raw);
  }

  final String name;

  /// Null when the file is already [published].
  final Uint8List? bytes;
  final NoteAttachment? published;
  final dynamic _raw;
  String? coreMediaId;
  String caption = '';

  /// For the changed post. Null when the upload gave no id.
  dynamic toAttachment() {
    final text = caption.trim();
    final published = this.published;
    if (published == null) {
      return coreMediaId == null
          ? null
          : {'fedi3MediaId': coreMediaId, if (text.isNotEmpty) 'name': text};
    }
    if (text == (published.caption ?? '')) return _raw;
    final raw = _raw;
    return {
      ...raw is Map ? raw.cast<String, dynamic>() : published.toJson(),
      'name': text,
    };
  }
}

class _SubmitComposeIntent extends Intent {
  const _SubmitComposeIntent();
}
