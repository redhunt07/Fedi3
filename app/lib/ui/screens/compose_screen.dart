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
import '../../services/actor_repository.dart';
import '../../services/media_upload_service.dart';
import '../../services/people_search.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/interaction.dart';
import '../../model/note_models.dart';
import '../../model/poll.dart';
import '../../model/scheduled_post.dart';
import '../../model/private_post.dart';
import '../../state/app_state.dart';
import '../../state/draft_store.dart';
import '../../state/note_edits.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';
import '../utils/media_url.dart';
import '../utils/note_text.dart';
import '../widgets/emoji_picker.dart';
import '../widgets/interaction_choice.dart';
import '../widgets/quoted_post_card.dart';
import '../widgets/rich_composer.dart';
import '../../state/emoji_recent_store.dart';
import '../../state/direct_recipient_store.dart';
import '../../utils/mfm_codec.dart';
import '../widgets/media_caption_field.dart';
import '../widgets/poll_editor.dart';
import 'scheduled_posts_screen.dart';
import '../widgets/video_progress.dart';
import '../utils/file_error.dart';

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

/// Page to write a post, to change [editing], or to write a post that quotes
/// [quoting]. The text is written in a boxed editor with a full formatting
/// toolbar on top, a live preview and a word/character count, the same when
/// writing a new post and when editing a published one. A new post can carry a
/// poll and can be scheduled for later; [scheduled] is such a post, opened
/// again to change it.
class ComposeScreen extends StatefulWidget {
  const ComposeScreen(
      {super.key,
      required this.appState,
      this.editing,
      this.scheduled,
      this.audience,
      this.quoting,
      this.initialText})
      : assert(editing == null || quoting == null);

  final AppState appState;
  final PostToEdit? editing;
  final ScheduledPost? scheduled;

  /// Opens the page on a post for friends or for a community.
  final PrivateAudience? audience;

  /// The post that the new one quotes. Only a public post quotes another.
  final Note? quoting;

  /// What the post starts from, such as the title and the address of an
  /// article. Like a quote, it neither reads the draft nor replaces it.
  final String? initialText;

  @override
  State<ComposeScreen> createState() => _ComposeScreenState();
}

class _ComposeScreenState extends State<ComposeScreen> {
  final _text = TextEditingController();
  final _cw = TextEditingController();
  String _visibility = 'public';

  /// Name of the community [_visibility] names, once known.
  String _communityTitle = '';

  /// The same for every try of one private post, so that it is sent once.
  final _clientId =
      'c${DateTime.now().microsecondsSinceEpoch.toRadixString(36)}';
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

  /// Who can reply to the new post and who can quote it.
  late InteractionChoice _interaction = (
    reply: widget.appState.prefs.defaultReplyAudience,
    quote: widget.appState.prefs.defaultQuoteAudience,
  );

  /// The poll of the post, when it has one.
  PollEditorController? _poll;

  /// When the post goes out. Null publishes it now.
  DateTime? _publishAt;

  /// Files of a scheduled post, already uploaded.
  List<dynamic> _keptAttachments = const [];

  PostToEdit? get _editing => widget.editing;
  ScheduledPost? get _scheduled => widget.scheduled;

  /// Only a new post written from scratch is kept as a draft: a quote neither
  /// reads it nor replaces it, and neither does a post written from the page
  /// of its private readers.
  bool get _hasDraft =>
      _editing == null &&
      _scheduled == null &&
      widget.quoting == null &&
      widget.initialText == null &&
      widget.audience == null;

  /// The quoted post, until the author takes it away. Of a scheduled post
  /// opened again only the address is known.
  late Note? _quoting = widget.quoting;
  String? _quotedUrl;

  /// Friends and communities are offered for a post that is sent at once
  /// and quotes nothing.
  bool get _canBePrivate =>
      _scheduled == null && _quoting == null && _quotedUrl == null;

  /// A story or a reel is its one video or photo.
  bool get _mediaFixed => _editing?.note.isVisual ?? false;

  bool get _touchPlatform => Platform.isAndroid || Platform.isIOS;

  bool get _canSend =>
      widget.appState.isRunning &&
      !_posting &&
      // AW-06: an empty post cannot be submitted.
      (_hasText || (_editing != null && _media.isNotEmpty)) &&
      (_poll?.draft.valid ?? true);

  @override
  void initState() {
    super.initState();
    if (_editing case final post?) {
      _loadPost(post);
    } else if (widget.audience case final audience?) {
      // Written from the page of its readers: the common draft stays as it is.
      _visibility = audience.key;
      if (audience is CommunityAudience) _communityTitle = audience.title;
    } else if (_scheduled case final post?) {
      _loadScheduled(post);
    } else {
      if (_hasDraft) _loadDraft();
      _loadDirectRecent();
      _text.addListener(_scheduleDraftSave);
    }
    if (widget.initialText case final text? when _editing == null) {
      _text.value = TextEditingValue(
          text: text, selection: TextSelection.collapsed(offset: text.length));
      _hasText = text.trim().isNotEmpty;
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

  void _loadScheduled(ScheduledPost post) {
    final text = MfmCodec.fromHtml(post.contentHtml);
    _text.value = TextEditingValue(
        text: text, selection: TextSelection.collapsed(offset: text.length));
    _hasText = text.isNotEmpty;
    _cw.text = post.summary;
    _cwEnabled = _cw.text.isNotEmpty;
    _sensitive = post.sensitive;
    _visibility = post.visibility;
    _directTo.text = post.directTo;
    _keptAttachments = post.attachments;
    _publishAt = post.publishAt;
    _interaction = (reply: post.replyAudience, quote: post.quoteAudience);
    _quotedUrl = post.quoteUrl;
    if (post.poll case final poll?) _setPoll(PollEditorController(poll));
  }

  void _setPoll(PollEditorController? poll) {
    _poll?.dispose();
    _poll = poll?..addListener(_onPollChanged);
  }

  void _onPollChanged() {
    if (mounted) setState(() {});
    _scheduleDraftSave();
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
    _poll?.dispose();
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
                  : _scheduled != null
                      ? Text(context.l10n.scheduledEditTitle)
                      : _draftStatus == null
                          ? Text(context.l10n.composeTitle)
                          : Text(
                              _draftStatus!,
                              style: TextStyle(
                                  fontSize: UiTokens.textMeta,
                                  fontWeight: FontWeight.w400,
                                  color: Theme.of(context)
                                      .colorScheme
                                      .onSurfaceVariant),
                            ),
              actions: [
                if (_hasDraft)
                  IconButton(
                    tooltip: context.l10n.scheduledTitle,
                    onPressed: _posting
                        ? null
                        : () => Navigator.of(context).push(MaterialPageRoute(
                            builder: (_) => ScheduledPostsScreen(
                                appState: widget.appState))),
                    icon: const Icon(Icons.event_note_outlined),
                  ),
                if (_hasDraft && (_hasText || _media.isNotEmpty))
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
                      child: Text(_editing != null
                          ? context.l10n.noteEditSave
                          : _publishAt != null
                              ? context.l10n.scheduleAction
                              : context.l10n.composePost),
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
              enable: !_mediaFixed && _poll == null,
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
        // A post has media or a poll, as on Mastodon.
        onMedia: _mediaFixed || _poll != null ? null : _pickFiles,
      ),
      if (_poll case final poll?) ...[
        const SizedBox(height: 12),
        PollEditor(
          controller: poll,
          enabled: !_posting,
          onRemove: () {
            setState(() => _setPoll(null));
            _scheduleDraftSave();
          },
        ),
      ],
      if (_hasDraft && _draftStatus != null) ...[
        const SizedBox(height: 8),
        Text(
          _draftStatus!,
          style: TextStyle(
              color: scheme.onSurfaceVariant, fontSize: UiTokens.textCaption),
        ),
      ],
      if (_quoting case final quoted?) ...[
        const SizedBox(height: 10),
        QuotedPostCard(
          note: quoted,
          onRemove: _posting ? null : () => setState(() => _quoting = null),
        ),
      ] else if (_quotedUrl case final url?) ...[
        const SizedBox(height: 10),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: InputChip(
            avatar: const Icon(Icons.format_quote_rounded, size: 18),
            label: Text(url, overflow: TextOverflow.ellipsis),
            deleteButtonTooltipMessage: l10n.quoteRemove,
            onDeleted:
                _posting ? null : () => setState(() => _quotedUrl = null),
          ),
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
          if ((_media.isNotEmpty || _sensitive) && !_private)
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
          if (_editing == null && _visibility != 'direct' && !_private)
            _interactionChip(context),
          if (_editing == null && _poll == null && !_private)
            ActionChip(
              avatar: const Icon(Icons.poll_outlined, size: 18),
              label: Text(l10n.pollTitle),
              tooltip: _hasMedia ? l10n.pollNoMedia : null,
              onPressed: _posting || _hasMedia
                  ? null
                  : () {
                      setState(() => _setPoll(PollEditorController()));
                      _scheduleDraftSave();
                    },
            ),
          if (_editing == null && !_private) _scheduleChip(context),
        ],
      ),
      if (_publishAt != null) ...[
        const SizedBox(height: 8),
        Text(
          l10n.scheduleHint,
          style: TextStyle(
              color: scheme.onSurfaceVariant, fontSize: UiTokens.textCaption),
        ),
      ],
      if (_keptAttachments.isNotEmpty) ...[
        const SizedBox(height: 10),
        InputChip(
          avatar: const Icon(Icons.attach_file_rounded, size: 18),
          label: Text(l10n.scheduledAttachments(_keptAttachments.length)),
          deleteButtonTooltipMessage: l10n.composeRemoveMedia,
          onDeleted: _posting
              ? null
              : () => setState(() => _keptAttachments = const []),
        ),
      ],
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
      if (!_touchPlatform && !_mediaFixed && _poll == null) ...[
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

  /// Whether the post goes, encrypted, to friends or to a community.
  bool get _private => PrivateAudience.isPrivate(_visibility);

  (IconData, String, String) _privateAudience(
      BuildContext context, String key, String title) {
    final l10n = context.l10n;
    return key == FriendsAudience.keyName
        ? (
            Icons.star_rounded,
            l10n.privateFriends,
            l10n.composeVisibilityFriendsHint
          )
        : (
            Icons.lock_rounded,
            title.isEmpty ? l10n.privateCommunity : title,
            l10n.composeVisibilityCommunityHint
          );
  }

  Widget _visibilityChip(BuildContext context) {
    final l10n = context.l10n;
    final (icon, label, _) = _private
        ? _privateAudience(context, _visibility, _communityTitle)
        : _audience(context, _visibility);
    // A page opened for its readers keeps them.
    final locked = _posting || _editing != null || widget.audience != null;
    return ActionChip(
      avatar: Icon(icon, size: 18),
      label: Text(label),
      tooltip: l10n.composeVisibilityTitle,
      onPressed: locked ? null : _pickAudience,
    );
  }

  /// Only a public post can be quoted: the other choice is about replies.
  bool get _quotable => _visibility == 'public';

  Widget _interactionChip(BuildContext context) {
    final l10n = context.l10n;
    final summary =
        interactionSummary(l10n, _interaction, withQuote: _quotable);
    return ActionChip(
      avatar: Icon(
          summary == null ? Icons.forum_outlined : Icons.shield_outlined,
          size: 18),
      label: Text(summary ?? l10n.composeInteractions),
      tooltip: l10n.composeInteractions,
      onPressed: _posting
          ? null
          : () => showInteractionSheet(
                context,
                initial: _interaction,
                withQuote: _quotable,
                onChanged: (choice) => setState(() => _interaction = choice),
              ),
    );
  }

  bool get _hasMedia => _media.isNotEmpty || _keptAttachments.isNotEmpty;

  /// Says when the post goes out, and opens the choice of the day and time.
  Widget _scheduleChip(BuildContext context) {
    final l10n = context.l10n;
    final at = _publishAt;
    if (at == null) {
      return ActionChip(
        avatar: const Icon(Icons.schedule_rounded, size: 18),
        label: Text(l10n.scheduleTitle),
        onPressed: _posting ? null : _pickPublishTime,
      );
    }
    final locale = MaterialLocalizations.of(context);
    final day = locale.formatMediumDate(at);
    final time = locale.formatTimeOfDay(TimeOfDay.fromDateTime(at),
        alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));
    return InputChip(
      avatar: const Icon(Icons.schedule_rounded, size: 18),
      label: Text(l10n.scheduleAt(day, time)),
      selected: true,
      showCheckmark: false,
      onPressed: _posting ? null : _pickPublishTime,
      deleteButtonTooltipMessage: l10n.scheduleRemove,
      // A scheduled post opened again stays one: it is published from its list.
      onDeleted: _posting || _scheduled != null
          ? null
          : () => setState(() => _publishAt = null),
    );
  }

  Future<void> _pickPublishTime() async {
    final now = DateTime.now();
    final start = _publishAt ?? now.add(const Duration(hours: 1));
    final day = await showDatePicker(
      context: context,
      initialDate: start.isBefore(now) ? now : start,
      firstDate: now,
      lastDate: now.add(const Duration(days: 365)),
    );
    if (day == null || !mounted) return;
    final time = await showTimePicker(
        context: context, initialTime: TimeOfDay.fromDateTime(start));
    if (time == null || !mounted) return;
    final at = DateTime(day.year, day.month, day.day, time.hour, time.minute);
    setState(() {
      _publishAt = at;
      _status = at.isAfter(DateTime.now()) ? null : context.l10n.schedulePast;
    });
  }

  Widget _dropZone(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest.withAlpha(120),
        borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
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
                      fontWeight: FontWeight.w700, fontSize: UiTokens.textMeta),
                ),
                const SizedBox(height: 2),
                Text(
                  _mediaHint(context),
                  style: TextStyle(
                      fontSize: UiTokens.textCaption,
                      color: scheme.onSurfaceVariant),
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
              borderRadius: BorderRadius.circular(UiTokens.radiusSm),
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
                              fontSize: UiTokens.textMeta,
                              color: scheme.onSurfaceVariant)),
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
            borderRadius: BorderRadius.circular(UiTokens.radiusCard),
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
                        fontSize: UiTokens.textSection,
                        fontWeight: FontWeight.w700)),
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
    final cfg = widget.appState.config;
    final communities = cfg == null
        ? Future.value(const <Community>[])
        : CoreApi(config: cfg)
            .fetchCommunities()
            .catchError((_) => const <Community>[]);
    final picked = await showAppSheet<(String, String)>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) {
        Widget title(String text) => Padding(
              padding: const EdgeInsets.fromLTRB(24, 0, 24, 8),
              child: Text(text,
                  style: Theme.of(context)
                      .textTheme
                      .titleMedium
                      ?.copyWith(fontWeight: FontWeight.w700)),
            );
        Widget option(String value, (IconData, String, String) look,
            [String community = '']) {
          final (icon, label, hint) = look;
          final chosen = value == _visibility;
          return ListTile(
            contentPadding: const EdgeInsets.symmetric(horizontal: 24),
            leading: Icon(icon),
            title: Text(label),
            subtitle: Text(hint),
            selected: chosen,
            trailing: chosen ? const Icon(Icons.check_rounded) : null,
            onTap: () => Navigator.of(context).pop((value, community)),
          );
        }

        return ListView(
          shrinkWrap: true,
          children: [
            title(context.l10n.composeVisibilityHint),
            for (final value in const ['public', 'home', 'followers', 'direct'])
              option(value, _audience(context, value)),
            // A post waiting for its time, or one that quotes another, is
            // not a private post.
            if (_canBePrivate) ...[
              const Divider(height: 24),
              title(context.l10n.composeVisibilityPrivate),
              option(FriendsAudience.keyName,
                  _privateAudience(context, FriendsAudience.keyName, '')),
            ],
            if (_canBePrivate)
              FutureBuilder<List<Community>>(
                future: communities,
                builder: (context, snapshot) => Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final c in snapshot.data ?? const <Community>[])
                      option(
                          c.threadId,
                          _privateAudience(context, c.threadId, c.title),
                          c.title),
                  ],
                ),
              ),
          ],
        );
      },
    );
    if (picked == null || !mounted) return;
    setState(() {
      _visibility = picked.$1;
      _communityTitle = picked.$2;
      // Private posts carry a warning, not a mark on their media. They are
      // sent at once and carry no poll.
      if (_private) {
        _sensitive = false;
        _publishAt = null;
        _setPoll(null);
      }
    });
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
      if (draft.poll case final poll?) {
        _setPoll(PollEditorController(PollDraft.fromJson(poll)));
      }
      _restoredDraft = true;
      _draftStatus = context.l10n.composeDraftRestored;
    });
    if (_visibility.startsWith(CommunityAudience.prefix)) {
      // The draft keeps the community, not its name.
      try {
        final communities = await CoreApi(config: cfg).fetchCommunities();
        final title = communities
            .where((c) => c.threadId == _visibility)
            .map((c) => c.title)
            .firstOrNull;
        if (mounted && title != null) setState(() => _communityTitle = title);
      } catch (_) {
        // The chip says "Community" without its name.
      }
    }
  }

  void _scheduleDraftSave() {
    if (!mounted || !_hasDraft) return;
    if (_posting) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;

    final txt = _text.text;
    final poll = _poll?.draft.toJson();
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
        poll: poll,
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
      _setPoll(null);
      _publishAt = null;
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
      setState(() => _status = fileErrorText(context, e) ??
          context.l10n.composeErrUnableReadFile(e.toString()));
    }
  }

  Future<void> _addFiles(List<XFile> files) async {
    if (files.isEmpty || _poll != null) return;
    final room = 8 - _media.length - _keptAttachments.length;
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
        setState(() => _status = fileErrorText(context, e) ??
            context.l10n.composeErrUnableReadFile(e.toString()));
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
    final publishAt = _publishAt;
    if (editing == null &&
        publishAt != null &&
        !publishAt.isAfter(DateTime.now())) {
      setState(() => _status = context.l10n.schedulePast);
      return;
    }
    setState(() {
      _posting = true;
      _status = null;
    });
    try {
      if (editing == null && _private) {
        // Nothing of a private post may reach the public media store.
        await _publishPrivate(api);
        if (mounted) Navigator.of(context).maybePop();
        return;
      }
      for (final media in _media) {
        if (media.bytes == null || media.coreMediaId != null) continue;
        final resp = await MediaUploadService.upload(api,
            bytes: media.bytes!, filename: media.name);
        final id = (resp['id'] as String?)?.trim() ?? '';
        if (id.isNotEmpty) media.coreMediaId = id;
      }
      if (editing == null) {
        await _publish(api);
        if (!mounted) return;
        if (publishAt != null) {
          ScaffoldMessenger.of(context)
              .showSnackBar(SnackBar(content: Text(context.l10n.scheduleDone)));
        }
        Navigator.of(context).maybePop();
      } else {
        await _saveEdit(api, editing);
        if (mounted) Navigator.of(context).pop();
      }
    } catch (e) {
      // The author of the quoted post said no: nothing to do with the relay.
      final limited = e is CoreApiException && e.isInteractionRefused;
      final refused = !limited && await widget.appState.isRelayRefusal(e);
      if (!mounted) return;
      final file = fileErrorText(context, e);
      setState(() => _status = file ??
          (limited
              ? context.l10n.interactionRefused
              : refused
                  ? '${context.l10n.relayRefusedTitle}. ${context.l10n.relayRefusedHint}'
                  : context.l10n.composeErrGeneric(e.toString())));
    } finally {
      if (mounted) setState(() => _posting = false);
    }
  }

  /// Sends the post encrypted to its readers. Its files are encrypted on this
  /// device before they are uploaded.
  Future<void> _publishPrivate(CoreApi api) async {
    for (final media in _media) {
      if (media.bytes == null || media.encrypted != null) continue;
      media.encrypted = await MediaUploadService.uploadChat(api,
          bytes: media.bytes!, filename: media.name);
    }
    await api.sendPrivatePost(
      audience: PrivateAudience.parse(_visibility, title: _communityTitle),
      html: MfmCodec.toHtml(_text.text),
      summary: _cwEnabled ? _cw.text : null,
      attachments: [
        for (final m in _media)
          if (m.encrypted case final file?) file,
      ],
      clientId: _clientId,
    );
    final cfg = widget.appState.config;
    if (cfg != null && widget.audience == null) {
      await DraftStore.clear(username: cfg.username, domain: cfg.domain);
    }
    if (!mounted) return;
    setState(() {
      _status = context.l10n.composeQueuedOk;
      _text.clear();
      _cw.clear();
      _media.clear();
      _draftStatus = null;
      _restoredDraft = false;
    });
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
      quoteUrl: _quoting?.id ?? _quotedUrl,
      replyAudience: _visibility == 'direct'
          ? InteractionAudience.everyone
          : _interaction.reply,
      quoteAudience:
          _quotable ? _interaction.quote : InteractionAudience.everyone,
      keptAttachments: _keptAttachments,
      poll: _poll?.draft,
      publishAt: _publishAt,
      scheduledId: _scheduled?.id,
    );
    if (_visibility == 'direct') {
      await DirectRecipientStore.add(_directTo.text.trim());
      final recent = await DirectRecipientStore.read();
      if (mounted) setState(() => _directRecent = recent);
    }
    final cfg = widget.appState.config;
    if (cfg != null && _hasDraft) {
      await DraftStore.clear(username: cfg.username, domain: cfg.domain);
    }
    if (!mounted) return;
    setState(() {
      _status = context.l10n.composeQueuedOk;
      _text.clear();
      _cw.clear();
      _directTo.clear();
      _media.clear();
      _keptAttachments = const [];
      _setPoll(null);
      _publishAt = null;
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
            poll: note.poll,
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
      optionsBuilder: (value) async {
        final typed = value.text.trim();
        if (typed.isEmpty) return recent;
        final lower = typed.toLowerCase();
        final found = {
          ...recent.where((r) => r.toLowerCase().contains(lower)),
        };
        await Future<void>.delayed(const Duration(milliseconds: 250));
        final config = ActorRepository.instance.core?.call();
        // A newer search has already taken the place of this one.
        if (config == null || controller.text.trim() != typed) return found;
        try {
          final people = await PeopleSearch(config).find(typed, limit: 8).last;
          found.addAll([for (final p in people.people.take(8)) '@${p.handle}']);
        } catch (_) {
          // The address can still be written by hand.
        }
        return found;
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

  /// The file as a private post carries it, once encrypted and uploaded.
  Map<String, dynamic>? encrypted;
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
