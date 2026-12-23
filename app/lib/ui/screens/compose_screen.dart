/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_selector/file_selector.dart';

import '../../core/core_api.dart';
import '../../services/media_upload_service.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../../state/draft_store.dart';
import '../utils/app_sheet.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/emoji_picker.dart';
import '../widgets/rich_composer.dart';
import '../../state/emoji_recent_store.dart';
import '../../state/direct_recipient_store.dart';
import '../../utils/mfm_codec.dart';
import '../widgets/media_caption_field.dart';
import '../widgets/video_progress.dart';

class ComposeScreen extends StatefulWidget {
  const ComposeScreen({super.key, required this.appState});

  final AppState appState;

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

  @override
  void initState() {
    super.initState();
    _loadDraft();
    _loadDirectRecent();
    _text.addListener(_onTextChanged);
    _text.addListener(_scheduleDraftSave);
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
              if (!widget.appState.isRunning || _posting) return null;
              _post(api);
              return null;
            },
          ),
        },
        child: Scaffold(
          appBar: AppBar(
            leading: const CloseButton(),
            title: _draftStatus == null
                ? null
                : Text(
                    _draftStatus!,
                    style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w400,
                        color: Theme.of(context).colorScheme.onSurfaceVariant),
                  ),
            actions: [
              if (_hasText || _media.isNotEmpty)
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
                    // AW-06: an empty post cannot be submitted.
                    onPressed:
                        widget.appState.isRunning && !_posting && _hasText
                            ? () => _post(api)
                            : null,
                    style: FilledButton.styleFrom(
                        minimumSize: const Size(0, 40),
                        padding: const EdgeInsets.symmetric(horizontal: 22)),
                    child: Text(context.l10n.composePost),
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
            onDragEntered: (_) => setState(() => _dragging = true),
            onDragExited: (_) => setState(() => _dragging = false),
            onDragDone: (detail) async {
              setState(() => _dragging = false);
              await _addFiles(detail.files);
            },
            child: Stack(
              children: [
                RichComposer(
                  controller: _text,
                  hintText: context.l10n.composeWhatsHappening,
                  enabled: widget.appState.isRunning && !_posting,
                  onEmoji: () async {
                    final picked = await EmojiPicker.show(context,
                        prefs: widget.appState.prefs);
                    if (picked != null) await EmojiRecentStore.add(picked);
                    return picked;
                  },
                  onMedia: _pickFiles,
                  tools: [
                    ComposerTool(
                      icon: Icons.warning_amber_rounded,
                      tooltip: context.l10n.composeContentWarningTitle,
                      active: _cwEnabled,
                      onPressed: _posting
                          ? null
                          : () {
                              setState(() => _cwEnabled = !_cwEnabled);
                              _scheduleDraftSave();
                            },
                    ),
                  ],
                  header: _header(context, cfg),
                  footer: _footer(context),
                ),
                if (_dragging) _dropOverlay(context),
              ],
            ),
          ),
        ),
      ),
    );
  }

  /// Who writes, for whom, and what the readers are told first.
  List<Widget> _header(BuildContext context, CoreConfig cfg) {
    final l10n = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final name =
        cfg.displayName.trim().isEmpty ? cfg.username : cfg.displayName.trim();
    final (icon, label, _) = _audience(context, _visibility);
    return [
      if (!widget.appState.isRunning) ...[
        Text(
          l10n.composeCoreNotRunning(l10n.navSettings, l10n.devCoreStart),
          style: TextStyle(color: scheme.error),
        ),
        const SizedBox(height: 12),
      ],
      Row(
        children: [
          ChatAvatar(name: name, imageUrl: cfg.iconUrl, size: 44),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(
                        fontSize: 16, fontWeight: FontWeight.w700)),
                const SizedBox(height: 4),
                Tooltip(
                  message: l10n.composeVisibilityTitle,
                  child: Material(
                    color: scheme.primary.withAlpha(26),
                    shape: const StadiumBorder(),
                    clipBehavior: Clip.antiAlias,
                    child: InkWell(
                      onTap: _posting ? null : _pickAudience,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 10, vertical: 6),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(icon, size: 15, color: scheme.primary),
                            const SizedBox(width: 5),
                            Flexible(
                              child: Text(label,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                      fontSize: 13,
                                      fontWeight: FontWeight.w600,
                                      color: scheme.primary)),
                            ),
                            Icon(Icons.expand_more_rounded,
                                size: 17, color: scheme.primary),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
      if (_visibility == 'direct') ...[
        const SizedBox(height: 14),
        _DirectRecipientField(
          controller: _directTo,
          recent: _directRecent,
          label: l10n.composeVisibilityDirectLabel,
          hint: l10n.composeVisibilityDirectHint,
          onChanged: _scheduleDraftSave,
        ),
      ],
      if (_cwEnabled) ...[
        const SizedBox(height: 14),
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
      const SizedBox(height: 6),
    ];
  }

  List<Widget> _footer(BuildContext context) {
    final l10n = context.l10n;
    return [
      const VideoProgress(),
      if (_status != null)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Text(
            _status!,
            style: TextStyle(
                color: _status!.startsWith('OK')
                    ? null
                    : Theme.of(context).colorScheme.error),
          ),
        ),
      for (var i = 0; i < _media.length; i++) _mediaRow(context, i),
      if (_media.isNotEmpty || _sensitive)
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(l10n.composeSensitiveMediaTitle),
          subtitle: Text(l10n.composeSensitiveMediaHint),
          value: _sensitive,
          onChanged: _posting
              ? null
              : (v) {
                  setState(() => _sensitive = v);
                  _scheduleDraftSave();
                },
        ),
    ];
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
            child: MediaThumb(bytes: media.bytes, name: media.name, size: 88),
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
                    button(Icons.close_rounded, l10n.composeRemoveMedia,
                        () => setState(() => _media.removeAt(i))),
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
    if (!mounted) return;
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

  Future<void> _post(CoreApi api) async {
    final text = _text.text.trim();
    if (text.isEmpty) {
      setState(() => _status = context.l10n.composeErrEmptyContent);
      return;
    }
    if (_visibility == 'direct' && _directTo.text.trim().isEmpty) {
      setState(() => _status = context.l10n.composeVisibilityDirectMissing);
      return;
    }
    setState(() {
      _posting = true;
      _status = null;
    });
    try {
      final mediaIds = <String>[];
      final captions = <String>[];
      for (final m in _media) {
        if (m.coreMediaId != null) {
          mediaIds.add(m.coreMediaId!);
          captions.add(m.caption);
          continue;
        }
        final resp = await MediaUploadService.upload(api,
            bytes: m.bytes, filename: m.name);
        final id = (resp['id'] as String?)?.trim();
        if (id != null && id.isNotEmpty) {
          m.coreMediaId = id;
          mediaIds.add(id);
          captions.add(m.caption);
        }
      }
      // D4/H-62: the outbox content is text/html, so plain text must be
      // escaped and wrapped in HTML even when no MFM marker is present.
      final content = MfmCodec.toHtml(text);
      await api.postNote(
        content: content,
        public: _visibility == 'public',
        mediaIds: mediaIds,
        mediaCaptions: captions,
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
      setState(() {
        _status = context.l10n.composeQueuedOk;
        _text.clear();
        _cw.clear();
        _directTo.clear();
        _media.clear();
        _draftStatus = null;
        _restoredDraft = false;
      });
      if (mounted) Navigator.of(context).maybePop();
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
  _PickedMedia({required this.name, required this.bytes});

  final String name;
  final Uint8List bytes;
  String? coreMediaId;
  String caption = '';
}

class _SubmitComposeIntent extends Intent {
  const _SubmitComposeIntent();
}
