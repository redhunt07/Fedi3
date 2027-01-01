import '../utils/chat_notice.dart';
import '../utils/chat_preview.dart';
import '../utils/app_sheet.dart';
import '../../services/user_activity.dart';
import '../../services/app_activity.dart';
import '../../services/chat_outbox.dart';
import '../../services/media_upload_service.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart' show RendererBinding;
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:file_selector/file_selector.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_models.dart';
import '../../model/contact_key.dart';
import '../../model/core_config.dart';
import '../../model/note_models.dart';
import '../../model/ui_prefs.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../services/gif_service.dart';
import '../../services/people_search.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/open_url.dart';
import '../utils/chat_media_url.dart';
import '../utils/media_url.dart';
import '../utils/save_media.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/chat/message_parts.dart';
import '../widgets/chat/message_readers.dart';
import '../widgets/chat/swipe_action.dart';
import '../widgets/chat/typing_line.dart';
import '../widgets/custom_emoji_text.dart';
import '../widgets/network_error_card.dart';
import '../widgets/inline_media_tile.dart';
import '../screens/media_viewer_screen.dart';
import 'call_screen.dart';
import 'profile_screen.dart';
import 'verify_contact_screen.dart';
import '../widgets/account_moderation.dart';
import '../widgets/emoji_picker.dart';
import '../widgets/status_avatar.dart';
import '../../state/peer_presence_store.dart';
import '../../state/chat_status_store.dart';
import '../../state/chat_typing.dart';
import '../../state/emoji_store.dart';
import '../../state/moderation_store.dart';
import 'package:http/http.dart' as http;
import '../../services/voice/note_file.dart';
import '../../services/voice/video_capture.dart';
import '../../services/voice/voice_player.dart';
import '../widgets/video_progress.dart';
import '../widgets/voice/video_note_tile.dart';
import '../widgets/voice/video_recorder.dart';
import '../widgets/voice/voice_recorder.dart';
import '../widgets/voice/voice_tile.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/mention_suggestions.dart';

class ChatThreadScreen extends StatefulWidget {
  const ChatThreadScreen({
    super.key,
    required this.appState,
    required this.threadId,
    required this.title,
    this.isGroup = false,
    this.initialSearch,
    this.onClosed,
  });

  final AppState appState;
  final String threadId;
  final String title;
  final bool isGroup;
  final String? initialSearch;

  /// Called when the chat should close itself after being left or deleted.
  ///
  /// When the screen is embedded in a pane (the desktop two-pane chat layout)
  /// there is no route to pop: popping would tear down the whole shell and
  /// leave a black screen. The parent passes this to clear its selection
  /// instead. When the screen was pushed as its own route this is null and the
  /// screen pops itself.
  final VoidCallback? onClosed;

  @override
  State<ChatThreadScreen> createState() => _ChatThreadScreenState();
}

class _ChatThreadScreenState extends State<ChatThreadScreen> {
  bool _loading = false;
  String? _error;
  String? _next;
  List<ChatMessageItem> _messages = const [];
  late String _title;
  final TextEditingController _composerCtrl = TextEditingController();
  late final FocusNode _composerFocus;
  final TextEditingController _searchCtrl = TextEditingController();
  bool _searchOpen = false;
  String _searchQuery = '';
  List<ChatMessageItem> _searchResults = const [];
  bool _searching = false;
  Timer? _searchDebounce;
  Map<String, dynamic>? _pin;
  String _myRole = 'member';

  /// Custom `:shortcode:` emoji seen across the app, drawn inline in messages.
  Map<String, String> _customEmoji = const {};
  Timer? _messagePoll;
  StreamSubscription<bool>? _activity;
  bool _pendingMessageRefresh = false;
  // Last loaded messages and their edits: the safety-net poll skips rebuilding
  // the list when nothing changed.
  String _lastSnapshot = '';
  final Set<String> _reactedIds = {};
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  Timer? _loadRetry;
  final List<PickedMedia> _media = [];

  /// The send button records when the field is empty: a second tap right after
  /// a send must not open the recorder.
  DateTime _sentAt = DateTime(0);
  int _sendingNotes = 0;

  /// Voice and video messages that did not leave. They exist only here.
  final List<_UnsentNote> _unsentNotes = [];
  Map<String, _StatusSummary> _statusMap = const {};
  bool _olderRequested = false;
  final Set<String> _seenMessageIds = <String>{};
  Map<String, List<_ReactionItem>> _reactions = const {};
  ChatMessageItem? _replyTo;
  final ChatTyping _typing = ChatTyping();

  /// Messages that came while the chat was open and are not drawn yet.
  final Set<String> _arrived = {};
  final ScrollController _scroll = ScrollController();
  final ValueNotifier<_Latest> _latest = ValueNotifier(_Latest.near);
  List<String> _recipients = const [];
  Map<String, ActorProfile> _profiles = const {};
  List<ContactKey> _contactKeys = const [];
  int _lastTypingSentMs = 0;
  String _lastTyped = '';
  bool _onScreen = true;
  late final AppLifecycleListener _lifecycle;
  CoreConfig? _streamConfig;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(_onScroll);
    _title = widget.title;
    _composerFocus = FocusNode(
      debugLabel: 'chat-composer',
      onKeyEvent: _handleComposerKey,
    );
    final initialSearch = widget.initialSearch?.trim() ?? '';
    if (initialSearch.isNotEmpty) {
      _searchOpen = true;
      _searchQuery = initialSearch;
      _searchCtrl.text = initialSearch;
    }
    // Ticks from the local cache first, so a reopened chat shows the last
    // known read state at once; the core's answer refines it.
    unawaited(_seedStatusesFromCache());
    unawaited(_loadCustomEmoji());
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _loadMessages(reset: true);
      _loadThreadMeta();
      if (initialSearch.isNotEmpty) {
        _runSearch(initialSearch);
      }
    });
    _markSeen();
    _markThreadSeen();
    // The chat SSE stream already pushes new messages; this poll is only a
    // safety net, so it does not need to refetch everything every 5 seconds.
    _messagePoll = AppActivity.periodic(
        const Duration(seconds: 15), (_) => _loadMessages(reset: true));
    _activity = AppActivity.changes.listen((foreground) {
      if (foreground && mounted) {
        _loadMessages(reset: true);
      }
    });
    _lifecycle = AppLifecycleListener(onResume: () => _markRead(_messages));
    _lastRunning = widget.appState.isRunning;
    _appStateListener = () {
      final running = widget.appState.isRunning;
      final cfg = widget.appState.config;
      final configChanged = !identical(_streamConfig, cfg);
      if (!running) {
        _stopStream();
      } else if (running && (!_lastRunning || configChanged)) {
        _startStream();
        if (mounted && _messages.isEmpty) {
          _loadMessages(reset: true);
        }
        if (mounted && _recipients.isEmpty) {
          _loadThreadMeta();
        }
      }
      _lastRunning = running;
    };
    widget.appState.addListener(_appStateListener);
    if (widget.appState.isRunning) {
      _startStream();
    }
    _composerCtrl.addListener(_onComposerChanged);
    ModerationStore.instance.addListener(_onModeration);
    ChatOutbox.instance.addListener(_onOutbox);
    VoicePlayer.instance.next = _nextVoice;
    unawaited(_loadModeration());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final onScreen = TickerMode.valuesOf(context).enabled;
    if (onScreen == _onScreen) return;
    _onScreen = onScreen;
    if (onScreen) {
      // Not during build: it may change the preferences.
      scheduleMicrotask(() => _markRead(_messages));
    }
  }

  /// Whether somebody can be looking at the chat. It stays open below another
  /// section or page, and a window on a computer stays open behind others.
  bool get _inView {
    if (!mounted || !_onScreen || !AppActivity.foreground) return false;
    final phone = defaultTargetPlatform == TargetPlatform.android ||
        defaultTargetPlatform == TargetPlatform.iOS;
    return phone ||
        WidgetsBinding.instance.lifecycleState != AppLifecycleState.inactive;
  }

  @override
  void didUpdateWidget(covariant ChatThreadScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.title != oldWidget.title) {
      _title = widget.title;
    }
  }

  @override
  void dispose() {
    _scroll.dispose();
    _latest.dispose();
    _streamSub?.cancel();
    _streamDebounce?.cancel();
    _streamRetry?.cancel();
    _loadRetry?.cancel();
    _typing.dispose();
    _lifecycle.dispose();
    _searchDebounce?.cancel();
    _messagePoll?.cancel();
    _activity?.cancel();
    ModerationStore.instance.removeListener(_onModeration);
    ChatOutbox.instance.removeListener(_onOutbox);
    // Another chat may have opened in the meantime.
    if (VoicePlayer.instance.next == _nextVoice) {
      VoicePlayer.instance.next = null;
      unawaited(VoicePlayer.instance.stop());
    }
    _composerFocus.dispose();
    _composerCtrl.dispose();
    _searchCtrl.dispose();
    widget.appState.removeListener(_appStateListener);
    super.dispose();
  }

  Future<void> _markSeen() async {
    final now = DateTime.now().millisecondsSinceEpoch;
    // Persisting prefs rewrites the whole settings document: a poll every few
    // seconds must not do it when nothing is unread and the mark is fresh.
    if (widget.appState.unreadChats == 0 &&
        now - widget.appState.prefs.lastChatSeenMs < 60000) {
      return;
    }
    await widget.appState
        .updatePrefs((current) => current.copyWith(lastChatSeenMs: now));
    widget.appState.clearUnreadChats();
  }

  Future<void> _markThreadSeen({int? latestMs}) async {
    final prefs = widget.appState.prefs;
    final now = DateTime.now().millisecondsSinceEpoch;
    final target = latestMs != null && latestMs >= now ? latestMs + 1 : now;
    final current = prefs.chatThreadSeenMs[widget.threadId] ?? 0;
    if (target <= current && now - current < 60000) return;
    final next = Map<String, int>.from(prefs.chatThreadSeenMs);
    next[widget.threadId] = target;
    await widget.appState
        .updatePrefs((current) => current.copyWith(chatThreadSeenMs: next));
  }

  void _startStream() {
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    if (identical(_streamConfig, cfg) && _streamSub != null) return;
    _streamConfig = cfg;
    _streamSub?.cancel();
    _streamSub = CoreEventStream(config: cfg).stream(kind: 'chat').listen((ev) {
      if (!mounted) return;
      if (ev.kind != 'chat') return;
      if (ev.activityType == 'contact_key') {
        unawaited(_loadContactKeys());
        return;
      }
      if ((ev.activityId ?? '') != widget.threadId) return;
      final ty = ev.activityType ?? '';
      if (_typing.handle(ev.activityId, ty)) return;
      // Calls ring for every chat in the shell.
      if (ty == 'call') return;
      if (ty == 'react') {
        final ids = _messages
            .map((m) => m.messageId)
            .where((id) => id.isNotEmpty)
            .toList();
        if (ids.isNotEmpty) {
          _loadReactions(ids);
        }
        return;
      }
      _streamDebounce?.cancel();
      _streamDebounce = Timer(const Duration(milliseconds: 300), () {
        if (!mounted) return;
        _loadMessages(reset: true);
      });
    }, onError: (_) => _scheduleStreamRetry(), onDone: _scheduleStreamRetry);
  }

  void _stopStream() {
    _streamRetry?.cancel();
    _streamSub?.cancel();
    _streamSub = null;
  }

  void _scheduleStreamRetry() {
    if (!mounted) return;
    _streamSub = null;
    if (!widget.appState.isRunning) return;
    _streamRetry?.cancel();
    _streamRetry = Timer(const Duration(seconds: 2), () {
      if (!mounted) return;
      _startStream();
    });
  }

  /// Tells the others that something is being written: at the first letter, then
  /// again and again as long as it goes on.
  void _onComposerChanged() {
    final text = _composerCtrl.text.trim();
    if (text == _lastTyped) return;
    _lastTyped = text;
    final now = DateTime.now().millisecondsSinceEpoch;
    if (text.isEmpty) {
      // Sent or deleted: what comes next is told again soon.
      _lastTypingSentMs = min(
          _lastTypingSentMs,
          now -
              ChatTyping.repeat.inMilliseconds +
              ChatTyping.afterMessage.inMilliseconds);
      return;
    }
    // An on-screen keyboard sends no key events.
    UserActivity.touch();
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    if (now - _lastTypingSentMs < ChatTyping.repeat.inMilliseconds) return;
    _lastTypingSentMs = now;
    unawaited(CoreApi(config: cfg)
        .sendChatTyping(threadId: widget.threadId)
        .catchError((_) {}));
  }

  Future<void> _loadContactKeys() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final keys = await CoreApi(config: cfg)
          .fetchContactKeys(threadId: widget.threadId);
      if (mounted) setState(() => _contactKeys = keys);
    } catch (_) {
      // The next event or refresh asks again.
    }
  }

  String _contactName(String actor) {
    final nickname = _profiles[actor]?.displayName.trim() ?? '';
    return nickname.isNotEmpty ? nickname : _usernameFromActor(actor);
  }

  Future<void> _verifyContact(String actor) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => VerifyContactScreen(
          appState: widget.appState,
          actor: actor,
          name: _contactName(actor),
        ),
      ),
    );
    await _loadContactKeys();
  }

  Future<void> _acknowledgeKey(ContactKey key) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      await CoreApi(config: cfg).decideContactKey(key, ContactKeyAction.accept);
    } catch (_) {
      // Still changed: the banner stays.
    }
    await _loadContactKeys();
  }

  /// One warning for each member whose security key is not the usual one.
  Widget _buildKeyWarning(ContactKey key) {
    final scheme = Theme.of(context).colorScheme;
    final name = _contactName(key.actor);
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 2, 12, 6),
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 4),
      decoration: BoxDecoration(
        color: scheme.error.withAlpha(28),
        borderRadius: BorderRadius.circular(UiTokens.radiusInput),
        border: Border.all(color: scheme.error.withAlpha(90)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Icon(Icons.gpp_maybe_outlined, size: 20, color: scheme.error),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  key.wasVerified
                      ? context.l10n.verifyChangedHeld(name)
                      : context.l10n.verifyChanged(name),
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ),
            ],
          ),
          Wrap(
            alignment: WrapAlignment.end,
            children: [
              // A verified contact is accepted only from the screen that
              // explains the risk.
              if (!key.wasVerified)
                TextButton(
                  onPressed: () => _acknowledgeKey(key),
                  child: Text(context.l10n.verifyDismiss),
                ),
              TextButton(
                onPressed: () => _verifyContact(key.actor),
                child: Text(context.l10n.verifyAction),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Future<void> _loadThreadMeta() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    unawaited(_loadContactKeys());
    try {
      final api = CoreApi(config: cfg);
      final resp = await api.fetchChatMembers(threadId: widget.threadId);
      final raw = resp['items'];
      final members = <String>[];
      var myRole = 'member';
      if (raw is List) {
        for (final it in raw) {
          if (it is! Map) continue;
          final id = it['actor_id']?.toString().trim() ?? '';
          if (id == _selfActor()) {
            final role = it['role']?.toString().trim() ?? '';
            if (role.isNotEmpty) myRole = role;
          } else if (id.isNotEmpty) {
            members.add(id);
          }
        }
      }
      if (!mounted) return;
      setState(() {
        _recipients = members;
        _myRole = myRole;
      });
      await _loadPin();
      final profiles = <String, ActorProfile>{};
      for (final actor in members.take(12)) {
        try {
          final profile = await ActorRepository.instance.getActor(actor);
          if (profile != null) profiles[actor] = profile;
        } catch (_) {
          // Keep the actor id: the header and bubbles fall back to initials.
        }
      }
      if (!mounted) return;
      setState(() {
        _profiles = profiles;
        if (!widget.isGroup && members.isNotEmpty) {
          final peerProfile = profiles[members.first];
          final nickname = peerProfile?.displayName.trim() ?? '';
          final fallback = _usernameFromActor(members.first)
              .replaceFirst(RegExp(r'^@+'), '');
          final label = nickname.isNotEmpty ? nickname : fallback;
          if (label.isNotEmpty) _title = label;
        }
      });
    } catch (_) {
      // Best-effort: bubbles fall back to username initials.
    }
  }

  void _onSearchChanged(String value) {
    setState(() {
      _searchQuery = value;
      _searching = false;
    });
    _searchDebounce?.cancel();
    final q = value.trim();
    if (q.length < 2) {
      setState(() => _searchResults = const []);
      return;
    }
    _searchDebounce = Timer(const Duration(milliseconds: 300), () {
      _runSearch(q);
    });
  }

  Future<void> _runSearch(String query) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    setState(() => _searching = true);
    try {
      final resp = await CoreApi(config: cfg)
          .searchChatMessages(threadId: widget.threadId, query: query);
      final raw = resp['items'];
      final items = <ChatMessageItem>[];
      if (raw is List) {
        for (final m in raw.whereType<Map>()) {
          items.add(ChatMessageItem.fromJson(m.cast<String, dynamic>()));
        }
      }
      if (!mounted || query != _searchQuery.trim()) return;
      setState(() {
        _searchResults = items;
        _searching = false;
      });
    } catch (_) {
      if (!mounted) return;
      setState(() => _searching = false);
    }
  }

  Widget _buildPinBanner() {
    final pin = _pin;
    if (pin == null) return const SizedBox.shrink();
    final preview = pin['preview']?.toString().trim() ?? '';
    return Container(
      margin: const EdgeInsets.fromLTRB(12, 2, 12, 6),
      padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surfaceContainerHigh,
        borderRadius: BorderRadius.circular(UiTokens.radiusInput),
        border: Border.all(
          color: Theme.of(context).colorScheme.primary.withAlpha(60),
        ),
      ),
      child: Row(
        children: [
          Icon(Icons.push_pin_rounded,
              size: 18, color: Theme.of(context).colorScheme.primary),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  context.l10n.chatPinnedMessage,
                  style: Theme.of(context).textTheme.labelSmall?.copyWith(
                        color: Theme.of(context).colorScheme.primary,
                        fontWeight: FontWeight.w700,
                      ),
                ),
                Text(
                  preview.isEmpty ? context.l10n.chatPinned : preview,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ],
            ),
          ),
          if (_canPin)
            IconButton(
              visualDensity: VisualDensity.compact,
              tooltip: context.l10n.chatUnpinMessage,
              onPressed: _unpinCurrent,
              icon: const Icon(Icons.close_rounded, size: 18),
            ),
        ],
      ),
    );
  }

  Future<void> _startCall(String mediaType) => CallScreen.open(
        context,
        CallScreen(
          appState: widget.appState,
          threadId: widget.threadId,
          title: _title,
          mediaType: mediaType,
          isGroup: widget.isGroup,
          peerActor: !widget.isGroup && _recipients.length == 1
              ? _recipients.first
              : '',
        ),
      );

  Future<void> _loadPin() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final pin =
          await CoreApi(config: cfg).fetchChatPin(threadId: widget.threadId);
      if (!mounted) return;
      setState(() => _pin = pin);
    } catch (_) {
      // Best-effort: the banner is optional.
    }
  }

  bool get _canPin =>
      !widget.isGroup || _myRole == 'owner' || _myRole == 'admin';

  Future<void> _togglePin(ChatMessageItem message) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final pinned = _pin?['message_id'] == message.messageId;
    try {
      await CoreApi(config: cfg).setChatPin(
        threadId: widget.threadId,
        messageId: message.messageId,
        pinned: !pinned,
      );
      await _loadPin();
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text(
            pinned ? context.l10n.chatUnpinned : context.l10n.chatPinned,
          ),
        ),
      );
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _unpinCurrent() async {
    final cfg = widget.appState.config;
    final messageId = _pin?['message_id']?.toString();
    if (cfg == null || messageId == null || messageId.isEmpty) return;
    try {
      await CoreApi(config: cfg).setChatPin(
          threadId: widget.threadId, messageId: messageId, pinned: false);
      await _loadPin();
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.chatUnpinned)),
      );
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  /// Before [items] take the place of the messages on screen.
  void _noteArrivals(List<ChatMessageItem> items) {
    if (_messages.isEmpty) return;
    final known = _messages.map((m) => m.messageId).toSet();
    final self = _selfActor();
    final newest = _messages.first.createdAtMs;
    // Already on screen while it was leaving.
    known.addAll(ChatOutbox.instance
        .accepted(self, widget.threadId)
        .map((m) => m.messageId!));
    for (final m in items) {
      if (known.contains(m.messageId) || m.createdAtMs < newest) continue;
      if (m.payload?.op == 'react') continue;
      _arrived.add(m.messageId);
      if (_latest.value == _Latest.near) continue;
      if (m.senderActor == self) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _scrollToLatest());
      } else {
        _latest.value = _Latest.unread;
      }
    }
  }

  void _copyInviteLink() {
    Clipboard.setData(ClipboardData(text: 'fedi3://chat/${widget.threadId}'));
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.chatInviteCopied)),
    );
  }

  String _selfActor() {
    final cfg = widget.appState.config;
    if (cfg == null) return '';
    return '${cfg.publicBaseUrl.replaceAll(RegExp(r"/+$"), "")}/users/${cfg.username}';
  }

  String _usernameFromActor(String actorUrl) {
    final uri = Uri.tryParse(actorUrl.trim());
    if (uri == null) return actorUrl;
    for (final seg in uri.pathSegments.reversed) {
      final value = seg.trim();
      if (value.isEmpty) continue;
      return value.startsWith('@') ? value.substring(1) : value;
    }
    return actorUrl;
  }

  /// Address the widgets load. Files sent before attachments were encrypted
  /// are still plain ones.
  String _attachmentUrl(ChatAttachment attachment) {
    final cfg = widget.appState.config;
    if (cfg != null && isEncryptedMediaReference(attachment.url)) {
      return encryptedMediaUrl(cfg, attachment,
          mediaType: _effectiveMediaType(attachment));
    }
    return resolveLocalMediaUrl(cfg, attachment.url);
  }

  Future<void> _loadMessages({required bool reset}) async {
    if (!mounted) return;
    if (_loading) {
      _pendingMessageRefresh |= reset;
      return;
    }
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    // A refresh of a chat that is already shown has nothing to draw.
    final quiet = reset && _messages.isNotEmpty && _error == null;
    _loading = true;
    if (!quiet) setState(() => _error = null);
    // This answer holds what the core has already accepted.
    final accepted = reset
        ? ChatOutbox.instance.accepted(_selfActor(), widget.threadId)
        : const <OutgoingMessage>[];
    try {
      final api = CoreApi(config: cfg);
      final resp = await api.fetchChatMessages(
        threadId: widget.threadId,
        cursor: reset ? null : _next,
        limit: 60,
      );
      final items = reset ? <ChatMessageItem>[] : List.of(_messages);
      final raw = resp['items'];
      if (raw is List) {
        for (final it in raw) {
          if (it is! Map) continue;
          items.add(ChatMessageItem.fromJson(it.cast<String, dynamic>()));
        }
      }
      String? titleFromSystem;
      for (final msg in items) {
        final payload = msg.payload;
        if (payload == null) continue;
        if (payload.op == 'system' && payload.action == 'rename') {
          final nextTitle = payload.title?.trim() ?? '';
          if (nextTitle.isNotEmpty) {
            titleFromSystem = nextTitle;
            break;
          }
        }
      }
      final next = resp['next'];
      final snapshot = items
          .map((m) => '${m.messageId} ${m.editedAtMs} ${m.deleted}')
          .join('|');
      final unchanged =
          reset && snapshot == _lastSnapshot && titleFromSystem == null;
      _lastSnapshot = snapshot;
      if (mounted && !unchanged) {
        setState(() {
          if (reset && items.length == 60 && _messages.isNotEmpty) {
            final oldest = items.last.createdAtMs;
            final freshIds = items.map((item) => item.messageId).toSet();
            items.addAll(_messages.where((item) =>
                item.createdAtMs < oldest &&
                !freshIds.contains(item.messageId)));
          }
          if (reset) _noteArrivals(items);
          _messages = items;
          if (!reset || _messages.length <= 60) {
            _next = next is String && next.trim().isNotEmpty ? next : null;
          }
          if (titleFromSystem != null && titleFromSystem != _title) {
            _title = titleFromSystem;
          }
        });
        if (_recipients.isEmpty) {
          unawaited(_loadThreadMeta());
        }
        _absorbEmoji(items);
      }
      ChatOutbox.instance.remove(accepted);
      _markRead(items);
      final ids =
          items.map((m) => m.messageId).where((id) => id.isNotEmpty).toList();
      if (ids.isNotEmpty) {
        await _loadStatuses(ids);
        // Reactions rarely change and cost one request per poll: fetch them
        // only for messages this screen has never loaded.
        final freshIds = ids.where((id) => !_reactedIds.contains(id)).toList();
        if (freshIds.isNotEmpty) await _loadReactions(freshIds);
      }
    } catch (e) {
      final msg = e.toString();
      if (mounted) setState(() => _error = msg);
      _scheduleRetryIfOffline(msg);
    } finally {
      if (mounted) {
        _loading = false;
        if (!quiet) setState(() {});
        if (_pendingMessageRefresh) {
          _pendingMessageRefresh = false;
          unawaited(_loadMessages(reset: true));
        }
      }
    }
  }

  /// Tells the senders that [items] were read, once somebody can see them.
  void _markRead(List<ChatMessageItem> items) {
    final cfg = widget.appState.config;
    if (items.isEmpty || cfg == null || !_inView) return;
    if (!widget.appState.isRunning) return;
    final selfActor = _selfActor();
    final pendingSeen = items
        .where((m) =>
            m.messageId.isNotEmpty &&
            m.senderActor != selfActor &&
            !_seenMessageIds.contains(m.messageId))
        .toList();
    if (pendingSeen.isNotEmpty) {
      // A receipt costs a signed, encrypted envelope per recipient device.
      // Receipts are cumulative (see _seenCutoffMs), so only the newest
      // unseen message of each sender needs one; opening a chat with 60
      // unread messages used to send 60 receipts to every member.
      final newestBySender = <String, ChatMessageItem>{};
      for (final m in pendingSeen) {
        final best = newestBySender[m.senderActor];
        if (best == null || m.createdAtMs > best.createdAtMs) {
          newestBySender[m.senderActor] = m;
        }
      }
      final receipts = newestBySender.values.toSet();
      for (final m in pendingSeen) {
        if (!receipts.contains(m)) _seenMessageIds.add(m.messageId);
      }
      // Receipts go out in the background: the core answers at once and
      // the open chat never waits for delivery to the other devices.
      final api = CoreApi(config: cfg);
      unawaited(Future.wait(receipts.map((m) async {
        _seenMessageIds.add(m.messageId);
        try {
          await api.markChatSeen(threadId: m.threadId, messageId: m.messageId);
        } catch (_) {
          // Retry on the next load if the receipt could not be sent.
          _seenMessageIds.remove(m.messageId);
        }
      })));
    }
    // Written to the disk: the ticks and the reactions do not wait for it.
    unawaited(_markSeen());
    unawaited(_markThreadSeen(latestMs: items.first.createdAtMs));
  }

  void _scheduleRetryIfOffline(String msg) {
    if (!mounted) return;
    if (!widget.appState.isRunning) return;
    final lower = msg.toLowerCase();
    final shouldRetry = lower.contains('socketexception') ||
        lower.contains('connection refused') ||
        lower.contains('errno = 111') ||
        lower.contains('errno=111');
    if (!shouldRetry) return;
    if (_loadRetry != null && _loadRetry!.isActive) return;
    _loadRetry = Timer(const Duration(seconds: 1), () {
      if (!mounted) return;
      if (!widget.appState.isRunning) return;
      _loadMessages(reset: true);
    });
  }

  /// Newest own message that somebody has seen. Receipts are cumulative:
  /// reading a message means having read everything before it.
  int _seenCutoffMs(String selfActor) {
    var cutoff = 0;
    for (final m in _messages) {
      if (m.senderActor != selfActor || m.createdAtMs <= cutoff) continue;
      if ((_statusMap[m.messageId]?.seen ?? 0) > 0) cutoff = m.createdAtMs;
    }
    return cutoff;
  }

  /// The members beside this account: who read [message], in the order they did,
  /// and who has not yet.
  ({List<MessageReader> readers, List<MessageReader> others}) _readersOf(
      ChatMessageItem message) {
    final summary = _statusMap[message.messageId];
    final readers = <MessageReader>[];
    final others = <MessageReader>[];
    for (final actor in {..._recipients, ...?summary?.readAt.keys}) {
      final at = summary?.readAt[actor];
      (at == null ? others : readers).add(MessageReader(
        actor: actor,
        name: _nameOf(actor),
        profile: _profiles[actor],
        readAtMs: at,
        note: _statusLabel(summary?.reached[actor]),
      ));
    }
    readers.sort((a, b) => a.readAtMs!.compareTo(b.readAtMs!));
    return (readers: readers, others: others);
  }

  String _statusLabel(String? status) => switch (status) {
        'delivered' => context.l10n.chatStatusDelivered,
        'sent' => context.l10n.chatStatusSent,
        'queued' => context.l10n.chatStatusQueued,
        _ => context.l10n.chatStatusPending,
      };

  Future<void> _openReaders(ChatMessageItem message) {
    final (:readers, :others) = _readersOf(message);
    return showAppSheet<void>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (_) => MessageReadersSheet(
        appState: widget.appState,
        readers: readers,
        others: others,
      ),
    );
  }

  Future<void> _loadCustomEmoji() async {
    final map = await EmojiStore.read();
    if (!mounted || map.isEmpty) return;
    setState(() => _customEmoji = map);
  }

  /// Keeps the custom emoji a message carried, so the shortcode also resolves
  /// elsewhere later (and on this device after a restart).
  void _absorbEmoji(List<ChatMessageItem> items) {
    final fresh = <String, String>{};
    for (final m in items) {
      final carried = m.payload?.emojis;
      if (carried == null) continue;
      for (final entry in carried.entries) {
        if (_customEmoji[entry.key] != entry.value) {
          fresh[entry.key] = entry.value;
        }
      }
    }
    if (fresh.isEmpty || !mounted) return;
    setState(() => _customEmoji = {..._customEmoji, ...fresh});
    unawaited(EmojiStore.addMap(fresh));
  }

  Future<void> _seedStatusesFromCache() async {
    final cached = await ChatStatusStore.readAll();
    if (!mounted || cached.isEmpty) return;
    final merged = Map<String, _StatusSummary>.from(_statusMap);
    for (final entry in cached.entries) {
      final current = merged[entry.key];
      final currentRank =
          current == null ? -1 : ChatStatusStore.rank(current.bestStatus);
      if (ChatStatusStore.rank(entry.value) > currentRank) {
        merged[entry.key] = _StatusSummary()..add(entry.value);
      }
    }
    setState(() => _statusMap = merged);
  }

  Future<void> _loadStatuses(List<String> messageIds) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final api = CoreApi(config: cfg);
      final resp = await api.fetchChatStatuses(messageIds: messageIds);
      final raw = resp['items'];
      if (raw is! List) return;
      final fresh = <String, _StatusSummary>{};
      final selfActor = _selfActor();
      for (final it in raw) {
        if (it is! Map) continue;
        final msgId = it['message_id']?.toString() ?? '';
        final status = it['status']?.toString() ?? '';
        if (msgId.isEmpty || status.isEmpty) continue;
        final current = fresh[msgId] ?? _StatusSummary();
        final actor = it['actor_id']?.toString() ?? '';
        // What this account read on its own says nothing about the others.
        if (actor == selfActor) continue;
        current.add(status,
            actor: actor, atMs: (it['updated_at_ms'] as num?)?.toInt() ?? 0);
        fresh[msgId] = current;
      }
      final cached = await ChatStatusStore.readAll();
      if (mounted) {
        // Keep the last known status for messages that are not returned by a
        // partial/failed status query, instead of showing them as pending.
        final merged = Map<String, _StatusSummary>.from(_statusMap);
        for (final entry in fresh.entries) {
          merged[entry.key] = entry.value;
        }
        for (final entry in cached.entries) {
          final current = merged[entry.key];
          final currentRank =
              current == null ? -1 : ChatStatusStore.rank(current.bestStatus);
          if (ChatStatusStore.rank(entry.value) > currentRank) {
            final summary = _StatusSummary()..add(entry.value);
            merged[entry.key] = summary;
          }
        }
        final changed = merged.length != _statusMap.length ||
            merged.entries.any((e) => !e.value.sameAs(_statusMap[e.key]));
        if (changed) setState(() => _statusMap = merged);
      }
      if (fresh.isNotEmpty) {
        unawaited(ChatStatusStore.merge({
          for (final entry in fresh.entries) entry.key: entry.value.bestStatus,
        }));
      }
    } catch (_) {
      // best-effort
    }
  }

  Future<void> _loadReactions(List<String> messageIds) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final api = CoreApi(config: cfg);
      final resp = await api.fetchChatReactions(messageIds: messageIds);
      final raw = resp['items'];
      if (raw is! List) return;
      final map = <String, List<_ReactionItem>>{};
      for (final it in raw) {
        if (it is! Map) continue;
        final msgId = it['message_id']?.toString() ?? '';
        if (msgId.isEmpty) continue;
        final reactions = <_ReactionItem>[];
        final list = it['reactions'];
        if (list is List) {
          for (final r in list) {
            if (r is! Map) continue;
            final reaction = r['reaction']?.toString() ?? '';
            if (reaction.isEmpty) continue;
            final count = (r['count'] as num?)?.toInt() ?? 0;
            final me = r['me'] == true;
            reactions
                .add(_ReactionItem(reaction: reaction, count: count, me: me));
          }
        }
        map[msgId] = reactions;
      }
      if (!mounted) return;
      _reactedIds.addAll(messageIds);
      // The answer is only about these messages: the others keep theirs.
      setState(() => _reactions = {
            for (final entry in _reactions.entries)
              if (!messageIds.contains(entry.key)) entry.key: entry.value,
            ...map,
          });
    } catch (_) {
      // best-effort
    }
  }

  Future<void> _openReactionPicker(ChatMessageItem message) async {
    final prefs = widget.appState.prefs;
    final emoji = await EmojiPicker.show(context, prefs: prefs);
    if (emoji == null || emoji.isEmpty) return;
    await _sendReaction(message, emoji, remove: false);
  }

  Future<void> _sendReaction(ChatMessageItem message, String reaction,
      {required bool remove}) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      await CoreApi(config: cfg).sendChatReaction(
        messageId: message.messageId,
        reaction: reaction,
        remove: remove,
      );
      final ids = _messages
          .map((m) => m.messageId)
          .where((id) => id.isNotEmpty)
          .toList();
      if (ids.isNotEmpty) {
        await _loadReactions(ids);
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  /// The custom emoji named in [text] that the app knows, to send with the
  /// message so the receiver can draw them even without having seen them.
  List<Map<String, dynamic>>? _emojiFor(String text) {
    final used = CustomEmojiText.resolved(text, _customEmoji);
    if (used.isEmpty) return null;
    return [
      for (final entry in used.entries) {'name': entry.key, 'url': entry.value},
    ];
  }

  /// The message leaves the field at once and is drawn in the chat while the
  /// outbox sends it, so that writing never waits for a delivery.
  void _sendMessage() {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final text = _composerCtrl.text.trim();
    if (text.isEmpty && _media.isEmpty) return;
    final message = OutgoingMessage(
      clientId: _newClientId(),
      account: _selfActor(),
      threadId: widget.threadId,
      text: text,
      media: List.of(_media),
      replyTo: _replyTo?.messageId,
      emojis: _emojiFor(text),
    );
    _sentAt = DateTime.now();
    _composerCtrl.clear();
    _arrived.add(message.item.messageId);
    setState(() {
      _media.clear();
      _replyTo = null;
    });
    _focusComposer();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _scrollToLatest();
    });
    unawaited(_deliver(cfg, message));
  }

  Future<void> _deliver(CoreConfig cfg, OutgoingMessage message) async {
    await ChatOutbox.instance.send(cfg, message);
    if (mounted && !message.failed) await _loadMessages(reset: true);
  }

  void _onOutbox() {
    if (mounted) setState(() {});
  }

  /// What is leaving and is not in the loaded messages yet, newest first.
  List<OutgoingMessage> _outgoing() {
    final waiting = ChatOutbox.instance.waiting(_selfActor(), widget.threadId);
    if (waiting.isEmpty) return const [];
    final loaded = _messages.map((m) => m.messageId).toSet();
    return waiting.reversed
        .where((m) => !loaded.contains(m.messageId))
        .toList(growable: false);
  }

  Widget _buildNotSent(OutgoingMessage message) {
    final error = message.error;
    return Padding(
      padding: const EdgeInsets.fromLTRB(48, 2, 10, 0),
      child: _buildFailure(
        error is MediaTooLargeException
            ? context.l10n.visualFileTooLarge
            : error.toString(),
        onRetry: () {
          final cfg = widget.appState.config;
          if (cfg != null) unawaited(_deliver(cfg, message));
        },
        onDiscard: () => ChatOutbox.instance.discard(message),
      ),
    );
  }

  /// A series of voice messages plays without a tap on each one.
  String? _nextVoice(String url) {
    // Newest first.
    for (final (index, message) in _messages.indexed) {
      if (_voiceOf(message) == url) {
        return index == 0 ? null : _voiceOf(_messages[index - 1]);
      }
    }
    return null;
  }

  String? _voiceOf(ChatMessageItem message) {
    if (message.deleted) return null;
    final note = message.payload?.attachments
        ?.where((a) => a.note && _isAudio(a.mediaType, a.url, a.name))
        .firstOrNull;
    return note == null ? null : _attachmentUrl(note);
  }

  void _recordVoice() {
    if (DateTime.now().difference(_sentAt) < const Duration(seconds: 1)) return;
    unawaited(_recordNote(video: false));
  }

  Future<void> _recordNote({required bool video}) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final note = await (video
        ? VideoRecorder.show(
            context, VideoCapture(CoreApi(config: cfg), widget.appState.prefs))
        : VoiceRecorder.show(context));
    if (note == null || !mounted) return;
    final unsent = _UnsentNote(note, _newClientId(), _replyTo?.messageId);
    _replyTo = null;
    await _sendNote(unsent);
  }

  /// Sends a voice or video message on its own: a text that is being written
  /// stays where it is.
  Future<void> _sendNote(_UnsentNote unsent) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final note = unsent.note;
    setState(() {
      _unsentNotes.remove(unsent);
      _sendingNotes++;
    });
    try {
      final api = CoreApi(config: cfg);
      final uploaded = unsent.uploaded ??= await MediaUploadService.uploadChat(
          api,
          bytes: note.bytes,
          filename: note.name);
      await api.sendChatMessage(
        threadId: widget.threadId,
        clientMessageId: unsent.clientId,
        recipients: const [],
        text: '',
        attachments: [
          {...uploaded, ...note.details}
        ],
        replyTo: unsent.replyTo,
      );
      if (mounted) await _loadMessages(reset: true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _unsentNotes.add(unsent
        ..error = e is MediaTooLargeException
            ? context.l10n.visualFileTooLarge
            : e.toString()));
    } finally {
      if (mounted) setState(() => _sendingNotes--);
    }
  }

  Widget _buildUnsentNote(_UnsentNote unsent) => _buildFailure(
        unsent.error,
        onRetry: () => _sendNote(unsent),
        onDiscard: () => setState(() => _unsentNotes.remove(unsent)),
      );

  Widget _buildFailure(String error,
          {required VoidCallback onRetry, required VoidCallback onDiscard}) =>
      Row(
        children: [
          Icon(Icons.error_outline_rounded,
              color: Theme.of(context).colorScheme.error),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              context.l10n.chatSendFailed(error),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          TextButton(
            onPressed: onRetry,
            child: Text(context.l10n.retry),
          ),
          IconButton(
            tooltip: context.l10n.voiceDiscard,
            onPressed: onDiscard,
            icon: const Icon(Icons.delete_outline_rounded),
          ),
        ],
      );

  static String _newClientId() => base64UrlEncode(
          List<int>.generate(18, (_) => Random.secure().nextInt(256)))
      .replaceAll('=', '');

  Future<void> _pickFiles() async {
    try {
      final files = await openFiles();
      for (final f in files) {
        final bytes = await f.readAsBytes();
        final name = f.name.isNotEmpty ? f.name : 'file';
        _media.add(PickedMedia(name: name, bytes: bytes));
      }
      if (mounted) setState(() {});
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _insertEmoji() async {
    final prefs = widget.appState.prefs;
    final emoji = await EmojiPicker.show(context, prefs: prefs);
    if (emoji == null || emoji.isEmpty) return;
    final text = _composerCtrl.text;
    final sel = _composerCtrl.selection;
    final insertAt = sel.baseOffset >= 0 ? sel.baseOffset : text.length;
    final next = text.replaceRange(insertAt, insertAt, emoji);
    _composerCtrl.text = next;
    _composerCtrl.selection =
        TextSelection.collapsed(offset: insertAt + emoji.length);
  }

  Future<void> _openRenameDialog() async {
    if (!widget.isGroup) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final ctrl = TextEditingController(text: _title);
    final result = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.chatRename),
        content: TextField(
          controller: ctrl,
          decoration: InputDecoration(hintText: context.l10n.chatRenameHint),
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: Text(context.l10n.cancel)),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(ctrl.text.trim()),
            child: Text(context.l10n.chatSave),
          ),
        ],
      ),
    );
    ctrl.dispose();
    if (result == null || result.isEmpty) return;
    try {
      await CoreApi(config: cfg)
          .updateChatThreadTitle(threadId: widget.threadId, title: result);
      if (mounted) {
        setState(() => _title = result);
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _openMembersDialog() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final searchCtrl = TextEditingController();
    List<String> members = const [];
    final Map<String, ActorProfile> memberProfiles = {};
    final Map<String, String> roles = {};
    List<ActorProfile> suggestions = const [];
    bool loading = true;
    bool working = false;
    String? error;
    Timer? debounce;
    final selfActor =
        '${cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';

    Future<void> loadMembers() async {
      try {
        final resp = await api.fetchChatMembers(threadId: widget.threadId);
        final raw = resp['items'];
        final list = <String>[];
        if (raw is List) {
          for (final it in raw) {
            if (it is! Map) continue;
            final id = it['actor_id']?.toString() ?? '';
            final role = it['role']?.toString() ?? 'member';
            if (id.isNotEmpty) {
              list.add(id);
              roles[id] = role;
            }
          }
        }
        members = list;
        for (final id in list) {
          try {
            final profile = await ActorRepository.instance.getActor(id);
            if (profile != null) memberProfiles[id] = profile;
          } catch (_) {
            // Keep the actor id if its profile cannot be fetched.
          }
        }
      } catch (e) {
        final msg = e.toString();
        if (!msg.contains('404')) {
          error = msg;
        }
      } finally {
        loading = false;
      }
    }

    await loadMembers();
    if (!mounted) return;

    await showDialog<void>(
      context: context,
      builder: (context) {
        return StatefulBuilder(
          builder: (context, setState) {
            void runSearch(String raw) {
              debounce?.cancel();
              debounce = Timer(const Duration(milliseconds: 250), () async {
                if (!context.mounted) return;
                final query = raw.trim();
                if (query.length < 2) {
                  setState(() => suggestions = const []);
                  return;
                }
                bool current() =>
                    context.mounted && searchCtrl.text.trim() == query;
                try {
                  await for (final found
                      in PeopleSearch(cfg).find(query, limit: 6)) {
                    if (!current()) return;
                    setState(() => suggestions = found.people
                        .where((p) => !members.contains(p.id))
                        .take(6)
                        .toList());
                  }
                } catch (_) {
                  if (current()) setState(() => suggestions = const []);
                }
              });
            }

            Future<void> addMember(String actorInput) async {
              final value = actorInput.trim();
              if (value.isEmpty) return;
              if (!context.mounted) return;
              setState(() => working = true);
              try {
                final actor = await api.resolveActorInput(value);
                await api.updateChatThreadMembers(
                    threadId: widget.threadId, add: [actor]);
                if (!members.contains(actor)) {
                  members = [...members, actor];
                }
                roles[actor] = 'member';
                final profile = await ActorRepository.instance.getActor(actor);
                if (profile != null) memberProfiles[actor] = profile;
                searchCtrl.clear();
                suggestions = const [];
                if (context.mounted) setState(() {});
              } catch (e) {
                if (context.mounted) setState(() => error = e.toString());
              } finally {
                if (context.mounted) setState(() => working = false);
              }
            }

            Future<void> removeMember(String actor) async {
              if (!context.mounted) return;
              setState(() => working = true);
              try {
                await api.updateChatThreadMembers(
                    threadId: widget.threadId, remove: [actor]);
                members = members.where((m) => m != actor).toList();
                roles.remove(actor);
                memberProfiles.remove(actor);
                if (context.mounted) setState(() {});
              } catch (e) {
                if (context.mounted) setState(() => error = e.toString());
              } finally {
                if (context.mounted) setState(() => working = false);
              }
            }

            Future<void> setRole(String actor, String role) async {
              if (!context.mounted) return;
              setState(() => working = true);
              try {
                await api.setChatMemberRole(
                  threadId: widget.threadId,
                  actor: actor,
                  role: role,
                );
                roles[actor] = role;
                if (context.mounted) setState(() {});
              } catch (e) {
                if (context.mounted) setState(() => error = e.toString());
              } finally {
                if (context.mounted) setState(() => working = false);
              }
            }

            return AlertDialog(
              title: Text(context.l10n.chatMembers),
              content: SizedBox(
                width: 460,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (loading) const LinearProgressIndicator(minHeight: 2),
                    // The core refuses to change who is in a direct chat.
                    if (widget.isGroup)
                      TextField(
                        controller: searchCtrl,
                        decoration: InputDecoration(
                          labelText: context.l10n.chatAddMember,
                          hintText: context.l10n.chatAddMemberHint,
                        ),
                        onChanged: runSearch,
                        onSubmitted: (v) => addMember(v),
                      ),
                    if (suggestions.isNotEmpty)
                      Padding(
                        padding: const EdgeInsets.only(top: 8),
                        child: Container(
                          constraints: const BoxConstraints(maxHeight: 160),
                          decoration: BoxDecoration(
                            borderRadius: BorderRadius.circular(12),
                            color: Theme.of(context)
                                .colorScheme
                                .surfaceContainerHighest,
                          ),
                          child: ListView.separated(
                            shrinkWrap: true,
                            itemCount: suggestions.length,
                            separatorBuilder: (_, __) =>
                                const Divider(height: 1),
                            itemBuilder: (context, index) {
                              final profile = suggestions[index];
                              return ListTile(
                                dense: true,
                                title: Text(profile.displayName,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis),
                                subtitle: Text('@${profile.handle}',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis),
                                onTap: () => addMember(profile.id),
                              );
                            },
                          ),
                        ),
                      ),
                    const SizedBox(height: 12),
                    if (error != null)
                      Text(error!,
                          style: TextStyle(
                              color: Theme.of(context).colorScheme.error)),
                    const SizedBox(height: 8),
                    SizedBox(
                      height: 260,
                      child: ListView.builder(
                        itemCount: members.length,
                        itemBuilder: (context, index) {
                          final actor = members[index];
                          final profile = memberProfiles[actor];
                          final role = roles[actor] ?? 'member';
                          final isOwner = role == 'owner';
                          final canManage =
                              roles[selfActor] == 'owner' && actor != selfActor;
                          final canRemove = widget.isGroup &&
                              actor != selfActor &&
                              const {'owner', 'admin'}
                                  .contains(roles[selfActor]);
                          return ListTile(
                            dense: true,
                            leading: StatusAvatar(
                              imageUrl: profile?.iconUrl ?? '',
                              size: 34,
                              showStatus: true,
                              statusKey: profile?.statusKey ?? actor,
                            ),
                            title: Text(
                              profile == null
                                  ? _usernameFromActor(actor)
                                  : (profile.displayName.trim().isEmpty
                                      ? profile.preferredUsername
                                      : profile.displayName),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                            subtitle: Text(
                              () {
                                final host = Uri.tryParse(actor)?.host ?? '';
                                final user = profile?.preferredUsername ??
                                    _usernameFromActor(actor);
                                final handle =
                                    host.isEmpty ? '@$user' : '@$user@$host';
                                return handle;
                              }(),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                            trailing: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                // Show the role chip only for privileged members so
                                // plain member rows keep enough room for the name.
                                if (role != 'member')
                                  Container(
                                    padding: const EdgeInsets.symmetric(
                                        horizontal: 6, vertical: 2),
                                    decoration: BoxDecoration(
                                      color: Theme.of(context)
                                          .colorScheme
                                          .surfaceContainerHighest,
                                      borderRadius: BorderRadius.circular(6),
                                    ),
                                    child: Text(
                                      role == 'owner'
                                          ? context.l10n.chatRoleOwner
                                          : context.l10n.chatRoleAdmin,
                                      style: const TextStyle(fontSize: 10),
                                    ),
                                  ),
                                if (canManage)
                                  PopupMenuButton<String>(
                                    enabled: !working,
                                    tooltip: context.l10n.chatRoleChange,
                                    onSelected: (r) => setRole(actor, r),
                                    itemBuilder: (context) => [
                                      PopupMenuItem(
                                        value: 'admin',
                                        child: MenuRow(
                                            icon: Icons.shield_outlined,
                                            label: context.l10n.chatRoleAdmin),
                                      ),
                                      PopupMenuItem(
                                        value: 'member',
                                        child: MenuRow(
                                            icon: Icons.person_outline_rounded,
                                            label: context.l10n.chatRoleMember),
                                      ),
                                    ],
                                    child: const Padding(
                                      padding:
                                          EdgeInsets.symmetric(horizontal: 4),
                                      child: Icon(Icons.more_vert, size: 18),
                                    ),
                                  ),
                                if (canRemove && !isOwner)
                                  IconButton(
                                    tooltip: context.l10n.chatRemoveMember,
                                    onPressed: working
                                        ? null
                                        : () => removeMember(actor),
                                    icon: const Icon(Icons.person_remove,
                                        size: 18),
                                  ),
                              ],
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
              actions: [
                TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: Text(context.l10n.cancel)),
              ],
            );
          },
        );
      },
    );
    searchCtrl.dispose();
    debounce?.cancel();
  }

  Future<void> _openGifPicker() async {
    await showAppSheet<void>(
      context: context,
      isScrollControlled: true,
      builder: (context) {
        return _GifPicker(
          prefs: widget.appState.prefs,
          onPick: (gif) async {
            Navigator.of(context).pop();
            try {
              final resp = await http.get(Uri.parse(gif.originalUrl));
              if (resp.statusCode < 200 || resp.statusCode >= 300) {
                throw StateError('gif download failed');
              }
              final bytes = resp.bodyBytes;
              final name = 'gif-${gif.id}.gif';
              setState(() => _media.add(PickedMedia(name: name, bytes: bytes)));
            } catch (e) {
              if (mounted) setState(() => _error = e.toString());
            }
          },
        );
      },
    );
  }

  Future<void> _forwardMessage(ChatMessageItem message) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    List<ChatThreadItem> threads = const [];
    try {
      final resp = await api.fetchChatThreads(limit: 100);
      final raw = resp['items'];
      if (raw is List) {
        threads = raw
            .whereType<Map>()
            .map((m) => ChatThreadItem.fromJson(m.cast<String, dynamic>()))
            .where((t) => t.threadId != widget.threadId)
            .toList();
      }
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
      return;
    }
    if (!mounted) return;
    final target = await showDialog<ChatThreadItem>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.chatForwardTitle),
        content: SizedBox(
          width: 380,
          height: 360,
          child: threads.isEmpty
              ? Center(child: Text(context.l10n.chatEmpty))
              : ListView.builder(
                  itemCount: threads.length,
                  itemBuilder: (context, index) {
                    final t = threads[index];
                    final title = t.title?.trim().isNotEmpty == true
                        ? t.title!.trim()
                        : (t.kind == 'dm'
                            ? t.peerUsernames.join(', ')
                            : context.l10n.chatGroup);
                    return ListTile(
                      leading: Icon(t.kind == 'dm'
                          ? Icons.person_outline_rounded
                          : Icons.group_outlined),
                      title: Text(
                        title.isEmpty ? t.threadId : title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                      onTap: () => Navigator.of(context).pop(t),
                    );
                  },
                ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(context.l10n.cancel),
          ),
        ],
      ),
    );
    if (target == null) return;
    if (!mounted) return;
    final payload = message.payload;
    final attachments = [
      for (final a in payload?.attachments ?? const <ChatAttachment>[])
        a.toJson(),
    ];
    final text = _messageText(message).trim().isNotEmpty
        ? _messageText(message).trim()
        : context.l10n.chatMediaFallback;
    try {
      await api.sendChatMessage(
        threadId: target.threadId,
        recipients: const [],
        text: text,
        attachments: attachments,
      );
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.chatForwarded)),
      );
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _editMessage(ChatMessageItem message) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final payload = message.payload;
    final ctrl = TextEditingController(text: payload?.text ?? '');
    final result = await showDialog<String>(
      context: context,
      builder: (context) {
        return AlertDialog(
          title: Text(context.l10n.chatEditTitle),
          content: TextField(
            controller: ctrl,
            minLines: 2,
            maxLines: 6,
            decoration: InputDecoration(hintText: context.l10n.chatMessageHint),
          ),
          actions: [
            TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: Text(context.l10n.cancel)),
            FilledButton(
              onPressed: () => Navigator.of(context).pop(ctrl.text.trim()),
              child: Text(context.l10n.chatSave),
            ),
          ],
        );
      },
    );
    ctrl.dispose();
    if (result == null || result.trim().isEmpty) return;
    try {
      await CoreApi(config: cfg).editChatMessage(
          messageId: message.messageId,
          text: result.trim(),
          emojis: _emojiFor(result.trim()));
    } on CoreApiException catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(e.message)));
    }
    await _loadMessages(reset: true);
  }

  Future<void> _deleteMessage(ChatMessageItem message) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.chatDeleteTitle),
        content: Text(context.l10n.chatDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(context.l10n.cancel)),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.chatDelete),
          ),
        ],
      ),
    );
    if (ok != true) return;
    try {
      await CoreApi(config: cfg)
          .deleteChatMessage(messageId: message.messageId);
    } on CoreApiException catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(e.message)),
      );
    }
    await _loadMessages(reset: true);
  }

  Future<void> _deleteChat() => _removeChat(
        title: context.l10n.chatDeleteThread,
        hint: context.l10n.chatDeleteThreadHint,
        actionLabel: context.l10n.chatDeleteThread,
        leave: false,
      );

  Future<void> _deleteGroup() => _removeChat(
        title: context.l10n.chatDeleteGroup,
        hint: context.l10n.chatDeleteGroupHint,
        actionLabel: context.l10n.chatDeleteGroup,
        leave: false,
      );

  Future<void> _leaveChat() => _removeChat(
        title: context.l10n.chatLeaveGroup,
        hint: context.l10n.chatLeaveGroupHint,
        actionLabel: context.l10n.chatLeaveGroup,
        leave: true,
      );

  Future<void> _removeChat({
    required String title,
    required String hint,
    required String actionLabel,
    required bool leave,
  }) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        content: Text(hint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(context.l10n.cancel)),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(actionLabel),
          ),
        ],
      ),
    );
    if (ok != true) return;
    final api = CoreApi(config: cfg);
    try {
      if (leave) {
        await api.leaveChatThread(threadId: widget.threadId);
      } else {
        await api.deleteChatThread(threadId: widget.threadId);
      }
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.err('$e'))));
      return;
    }
    if (!mounted) return;
    final onClosed = widget.onClosed;
    if (onClosed != null) {
      // Embedded in a pane: let the parent clear its selection. Popping here
      // would tear down the shell route and leave a black screen.
      onClosed();
    } else if (Navigator.of(context).canPop()) {
      Navigator.of(context).pop();
    }
  }

  void _openProfile(String actorUrl) {
    final url = actorUrl.trim();
    if (url.isEmpty) return;
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ProfileScreen(
          appState: widget.appState,
          actorUrl: url,
        ),
      ),
    );
  }

  String _presenceLabel(BuildContext context, PresenceStatus status) {
    return switch (status) {
      PresenceStatus.online => context.l10n.presenceOnline,
      PresenceStatus.busy => context.l10n.presenceBusy,
      PresenceStatus.afk => context.l10n.presenceAfk,
      PresenceStatus.offline => context.l10n.presenceOffline,
    };
  }

  Color _presenceColor(PresenceStatus status) {
    return switch (status) {
      PresenceStatus.online => const Color(0xFF3DDC97),
      PresenceStatus.busy => const Color(0xFFFF5A6E),
      PresenceStatus.afk => const Color(0xFFF2A33A),
      PresenceStatus.offline => const Color(0xFF8B93A5),
    };
  }

  @override
  Widget build(BuildContext context) {
    // In a group every member has to be verified.
    final verified = _recipients.isNotEmpty &&
        _contactKeys.length == _recipients.length &&
        _contactKeys.every((key) => key.verified);
    return Scaffold(
      appBar: AppBar(
        titleSpacing: Navigator.canPop(context) ? 0 : null,
        title: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: (!widget.isGroup && _recipients.isNotEmpty)
              ? () => _openProfile(_recipients.first)
              : widget.isGroup
                  ? _openMembersDialog
                  : null,
          child: Row(
            children: [
              if (widget.isGroup || _recipients.length == 1) ...[
                ChatAvatar(
                  name: _title,
                  group: widget.isGroup,
                  size: 36,
                  imageUrl: widget.isGroup
                      ? ''
                      : _profiles[_recipients.first]?.iconUrl ?? '',
                  statusKey: widget.isGroup
                      ? null
                      : _profiles[_recipients.first]?.statusKey ??
                          _recipients.first,
                ),
                const SizedBox(width: 10),
              ],
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(_title,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(fontSize: 17, height: 1.25)),
                    ListenableBuilder(
                      listenable: _typing,
                      builder: (context, line) {
                        final writing = _typing.of(widget.threadId);
                        if (writing.isEmpty) return line!;
                        return TypingLine(
                          names: writing.map(_nameOf).toList(growable: false),
                          group: widget.isGroup || _recipients.length > 1,
                          style: Theme.of(context).textTheme.labelSmall,
                        );
                      },
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          if (!widget.isGroup && _recipients.length == 1)
                            Flexible(
                              child: ValueListenableBuilder<
                                  Map<String, PresenceStatus>>(
                                valueListenable:
                                    PeerPresenceStore.instance.statusByActor,
                                builder: (context, map, _) {
                                  final actor = presenceActorKey(
                                      _profiles[_recipients.first]?.statusKey ??
                                          _recipients.first);
                                  final status =
                                      map[actor] ?? PresenceStatus.offline;
                                  return Row(
                                    mainAxisSize: MainAxisSize.min,
                                    children: [
                                      Container(
                                        width: 7,
                                        height: 7,
                                        decoration: BoxDecoration(
                                          shape: BoxShape.circle,
                                          color: _presenceColor(status),
                                        ),
                                      ),
                                      const SizedBox(width: 4),
                                      Flexible(
                                          child: Text(
                                        _presenceLabel(context, status),
                                        maxLines: 1,
                                        overflow: TextOverflow.ellipsis,
                                        style: Theme.of(context)
                                            .textTheme
                                            .labelSmall
                                            ?.copyWith(
                                              color: Theme.of(context)
                                                  .colorScheme
                                                  .onSurfaceVariant,
                                            ),
                                      )),
                                      const SizedBox(width: 6),
                                      Text('·',
                                          style: Theme.of(context)
                                              .textTheme
                                              .labelSmall
                                              ?.copyWith(
                                                color: Theme.of(context)
                                                    .colorScheme
                                                    .onSurfaceVariant,
                                              )),
                                      const SizedBox(width: 6),
                                    ],
                                  );
                                },
                              ),
                            )
                          else if (widget.isGroup || _recipients.isNotEmpty)
                            Text(
                              '${context.l10n.chatMembers} ${_recipients.length + 1} · ',
                              style: Theme.of(context)
                                  .textTheme
                                  .labelSmall
                                  ?.copyWith(
                                    color: Theme.of(context)
                                        .colorScheme
                                        .onSurfaceVariant,
                                  ),
                            ),
                          Icon(
                              verified
                                  ? Icons.verified_user_outlined
                                  : Icons.lock_outline_rounded,
                              size: 11,
                              semanticLabel: verified
                                  ? context.l10n.chatVerifiedBadge
                                  : context.l10n.chatE2eBadge,
                              color: Theme.of(context)
                                  .colorScheme
                                  .onSurfaceVariant),
                          const SizedBox(width: 3),
                          // Every chat is encrypted: a phone shows the padlock.
                          if (verified ||
                              MediaQuery.sizeOf(context).width >=
                                  UiTokens.desktopBreakpoint)
                            Flexible(
                              child: Text(
                                verified
                                    ? context.l10n.chatVerifiedBadge
                                    : context.l10n.chatE2eBadge,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: Theme.of(context)
                                    .textTheme
                                    .labelSmall
                                    ?.copyWith(
                                      color: Theme.of(context)
                                          .colorScheme
                                          .onSurfaceVariant,
                                    ),
                              ),
                            ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
        actions: [
          IconButton(
            tooltip: context.l10n.callAudio,
            onPressed: () => _startCall('audio'),
            icon: const Icon(Icons.call_outlined),
          ),
          IconButton(
            tooltip: context.l10n.callVideo,
            onPressed: () => _startCall('video'),
            icon: const Icon(Icons.videocam_outlined),
          ),
          PopupMenuButton<Object>(
            tooltip: context.l10n.noteActions,
            onSelected: (value) {
              if (value is AccountAction) {
                runAccountAction(context, widget.appState, value, _peerTarget!);
              } else if (value == 'search') {
                setState(() {
                  _searchOpen = !_searchOpen;
                  if (!_searchOpen) {
                    _searchCtrl.clear();
                    _searchQuery = '';
                  }
                });
              } else if (value == 'refresh') {
                _loadMessages(reset: true);
                _loadThreadMeta();
              }
              if (value == 'rename') {
                _openRenameDialog();
              } else if (value == 'verify') {
                unawaited(_verifyContact(_recipients.first));
              } else if (value == 'members') {
                _openMembersDialog();
              } else if (value == 'invite') {
                _copyInviteLink();
              } else if (value == 'unpin') {
                _unpinCurrent();
              } else if (value == 'leave') {
                _leaveChat();
              } else if (value == 'delete_group') {
                _deleteGroup();
              } else if (value == 'delete') {
                _deleteChat();
              }
            },
            itemBuilder: (context) => [
              PopupMenuItem(
                  value: 'search',
                  child: MenuRow(
                      icon: Icons.search_rounded,
                      label: context.l10n.chatSearchTooltip)),
              PopupMenuItem(
                  value: 'refresh',
                  child: MenuRow(
                      icon: Icons.refresh_rounded,
                      label: context.l10n.chatRefresh)),
              PopupMenuItem(
                  value: 'members',
                  child: MenuRow(
                      icon: Icons.group_outlined,
                      label: context.l10n.chatMembers)),
              if (!widget.isGroup && _recipients.length == 1)
                PopupMenuItem(
                    value: 'verify',
                    child: MenuRow(
                        icon: Icons.verified_user_outlined,
                        label: context.l10n.verifyTitle)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'rename',
                    child: MenuRow(
                        icon: Icons.edit_outlined,
                        label: context.l10n.chatRename)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'invite',
                    child: MenuRow(
                        icon: Icons.link_rounded,
                        label: context.l10n.chatInviteLink)),
              if (_canPin && _pin != null)
                PopupMenuItem(
                    value: 'unpin',
                    child: MenuRow(
                        icon: Icons.push_pin_outlined,
                        label: context.l10n.chatUnpinMessage)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'leave',
                    child: MenuRow(
                        icon: Icons.logout_rounded,
                        label: context.l10n.chatLeaveGroup,
                        danger: true)),
              if (widget.isGroup && _myRole == 'owner')
                PopupMenuItem(
                    value: 'delete_group',
                    child: MenuRow(
                        icon: Icons.delete_outline_rounded,
                        label: context.l10n.chatDeleteGroup,
                        danger: true)),
              if (!widget.isGroup)
                PopupMenuItem(
                    value: 'delete',
                    child: MenuRow(
                        icon: Icons.delete_outline_rounded,
                        label: context.l10n.chatDeleteThread,
                        danger: true)),
              if (_peerTarget != null) ...[
                const PopupMenuDivider(),
                ...accountMenuEntries(context, _peerTarget!),
              ],
            ],
          ),
        ],
      ),
      body: Column(
        children: [
          if (_searchOpen)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
              child: TextField(
                controller: _searchCtrl,
                autofocus: true,
                decoration: InputDecoration(
                  hintText: context.l10n.chatSearchHint,
                  prefixIcon: const Icon(Icons.search_rounded),
                  suffixIcon: _searchQuery.isEmpty
                      ? null
                      : IconButton(
                          onPressed: () {
                            _searchCtrl.clear();
                            setState(() => _searchQuery = '');
                          },
                          icon: const Icon(Icons.close_rounded),
                        ),
                  isDense: true,
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(UiTokens.radiusInput),
                  ),
                ),
                onChanged: _onSearchChanged,
              ),
            ),
          if (_searching) const LinearProgressIndicator(minHeight: 2),
          for (final key in _contactKeys)
            if (key.changed) _buildKeyWarning(key),
          if (_pin != null) _buildPinBanner(),
          Expanded(child: _buildMessages()),
          SafeArea(top: false, child: _buildComposer()),
        ],
      ),
    );
  }

  Widget _buildMessages() {
    final outgoing = {
      if (_searchQuery.trim().isEmpty)
        for (final m in _outgoing()) m.item: m,
    };
    final nothing = _messages.isEmpty && outgoing.isEmpty;
    if (_loading && nothing) return const ConversationSkeleton();
    if (_error != null && nothing) {
      return Padding(
        padding: const EdgeInsets.all(16),
        child: NetworkErrorCard(
          message: _error,
          onRetry: () => _loadMessages(reset: true),
        ),
      );
    }
    if (nothing) {
      return Center(child: Text(context.l10n.chatEmpty));
    }
    final selfActor = _selfActor();
    final query = _searchQuery.trim().toLowerCase();
    final found = query.isEmpty
        ? [...outgoing.keys, ..._messages]
        : (_searchResults.isNotEmpty
            ? _searchResults
            : _messages
                .where((m) => _messageText(m).toLowerCase().contains(query)));
    // Reactions are drawn under the message they belong to.
    final visible =
        found.where((m) => m.payload?.op != 'react').toList(growable: false);
    if (visible.isEmpty && query.isNotEmpty && !_searching) {
      return Center(child: Text(context.l10n.chatSearchNoResults));
    }
    final seenCutoffMs = _seenCutoffMs(selfActor);
    final list = ListView.builder(
      controller: _scroll,
      reverse: true,
      padding: const EdgeInsets.only(top: 8, bottom: 6),
      itemCount: visible.length + (_next != null && query.isEmpty ? 1 : 0),
      // A voice message keeps playing when a new message moves it up.
      findChildIndexCallback: (key) {
        final index = visible
            .indexWhere((m) => key == ValueKey<String>('m-${m.messageId}'));
        return index < 0 ? null : index;
      },
      itemBuilder: (context, index) {
        if (index >= visible.length) {
          // Scrolling up to the oldest loaded message fetches the next page,
          // like every messenger; the button stays as a manual retry.
          if (!_loading && !_olderRequested && _error == null) {
            _olderRequested = true;
            WidgetsBinding.instance.addPostFrameCallback((_) async {
              if (!mounted) return;
              try {
                await _loadMessages(reset: false);
              } finally {
                _olderRequested = false;
              }
            });
          }
          return Padding(
            padding: const EdgeInsets.all(12),
            child: Center(
              child: OutlinedButton(
                onPressed: _loading ? null : () => _loadMessages(reset: false),
                child: Text(context.l10n.listLoadMore),
              ),
            ),
          );
        }
        final message = visible[index];
        final place = MessagePlace.of(visible, index);
        final isSelf = message.senderActor == selfActor;
        final payload = message.payload;
        final day = place.day;
        return KeyedSubtree(
          key: ValueKey<String>('m-${message.messageId}'),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (day != null) DaySeparator(day),
              if (payload?.op == 'system')
                _systemNotice(context, payload!, message, isSelf)
              else
                _buildMessage(message, place,
                    isSelf: isSelf,
                    allSeen: isSelf && message.createdAtMs <= seenCutoffMs,
                    outgoing: outgoing[message]),
              if (outgoing[message] case final waiting? when waiting.failed)
                _buildNotSent(waiting),
            ],
          ),
        );
      },
    );
    return Stack(
      children: [
        Positioned.fill(child: list),
        Positioned(
          right: 14,
          bottom: 12,
          child: _LatestButton(
            state: _latest,
            onPressed: _scrollToLatest,
          ),
        ),
      ],
    );
  }

  /// Follows the distance from the newest message, at the bottom.
  void _onScroll() {
    final away = _scroll.offset > _scroll.position.viewportDimension * 0.6;
    if (!away) {
      _latest.value = _Latest.near;
    } else if (_latest.value == _Latest.near) {
      _latest.value = _Latest.away;
    }
  }

  void _scrollToLatest() {
    if (!_scroll.hasClients) return;
    final view = _scroll.position.viewportDimension;
    if (_scroll.offset > view * 2) _scroll.jumpTo(view * 2);
    unawaited(_scroll.animateTo(0,
        duration: const Duration(milliseconds: 320),
        curve: Curves.easeOutCubic));
  }

  String _nameOf(String actor) {
    final profile = _profiles[actor];
    final name = profile?.displayName.trim() ?? '';
    if (name.isNotEmpty) return name;
    final username = profile?.preferredUsername ?? '';
    return username.isNotEmpty ? username : _usernameFromActor(actor);
  }

  void _reply(ChatMessageItem message) {
    setState(() => _replyTo = message);
    _composerFocus.requestFocus();
  }

  Widget _buildMessage(ChatMessageItem message, MessagePlace place,
      {required bool isSelf,
      required bool allSeen,
      OutgoingMessage? outgoing}) {
    final scheme = Theme.of(context).colorScheme;
    final payload = message.payload;
    final text = outgoing?.text ?? _messageText(message);
    final files = outgoing?.media ?? const <PickedMedia>[];
    final attachments = message.deleted
        ? const <ChatAttachment>[]
        : payload?.attachments ?? const <ChatAttachment>[];
    final replyId = message.deleted ? '' : payload?.replyTo ?? '';
    final replyMsg = replyId.isEmpty ? null : _findMessageById(replyId);
    final media = attachments.any((a) =>
        !_isVideoNote(a) &&
        _isMedia(a.mediaType, a.url, a.name) &&
        !_isAudio(a.mediaType, a.url, a.name));
    // The emoji the message carries win over the shared cache, so two servers
    // that use the same shortcode each show their own picture.
    final msgEmojis = payload == null || payload.emojis.isEmpty
        ? _customEmoji
        : {..._customEmoji, ...payload.emojis};
    final bigEmoji = attachments.isEmpty &&
        files.isEmpty &&
        replyId.isEmpty &&
        !message.deleted &&
        (_fewEmoji.hasMatch(text) ||
            (_fewCustomEmoji.hasMatch(text) &&
                CustomEmojiText.has(text, msgEmojis)));
    // In a direct chat the picture at the top of the page is enough.
    final group = widget.isGroup || _recipients.length > 1;
    final senderProfile = _profiles[message.senderActor];
    final senderName = _nameOf(message.senderActor);
    final quietColor = isSelf && !bigEmoji
        ? Colors.white.withAlpha(190)
        : scheme.onSurfaceVariant;

    final body = <Widget>[
      if (replyId.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(bottom: 6),
          child: QuotedMessage(
            author: replyMsg == null ? '' : _nameOf(replyMsg.senderActor),
            preview: replyMsg == null
                ? context.l10n.chatReplyUnknown
                : _replyPreview(replyMsg),
            onDark: isSelf,
          ),
        ),
      if (attachments.isNotEmpty)
        _buildAttachments(attachments, isSelf: isSelf),
      for (final file in files) _buildLeavingFile(file),
      Padding(
        padding: media
            ? const EdgeInsets.fromLTRB(8, 5, 8, 2)
            : EdgeInsets.only(top: attachments.isEmpty ? 0 : 4),
        // The time stays on the line of a short message.
        child: Wrap(
          alignment: WrapAlignment.end,
          crossAxisAlignment: WrapCrossAlignment.end,
          spacing: 8,
          runSpacing: 2,
          children: [
            if (text.isNotEmpty)
              CustomEmojiText(
                text,
                emojis: msgEmojis,
                emojiSize: bigEmoji ? 40 : null,
                style: bigEmoji
                    ? const TextStyle(fontSize: 42, height: 1.2)
                    : TextStyle(
                        color: message.deleted
                            ? quietColor
                            : isSelf
                                ? Colors.white
                                : scheme.onSurface,
                        fontStyle: message.deleted ? FontStyle.italic : null,
                        fontSize: 15.5,
                        height: 1.32,
                      ),
              ),
            _buildMessageInfo(message, quietColor,
                isSelf: isSelf, allSeen: allSeen),
          ],
        ),
      ),
    ];

    final content = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: text.isEmpty && attachments.isNotEmpty
          ? CrossAxisAlignment.end
          : CrossAxisAlignment.start,
      children: body,
    );
    final canAct =
        outgoing == null && !message.deleted && message.messageId.isNotEmpty;
    Widget bubble = Semantics(
      onLongPressHint: canAct ? context.l10n.chatMoreActions : null,
      child: GestureDetector(
        onLongPress: canAct ? () => _openMessageMenu(message, isSelf) : null,
        onSecondaryTap: canAct ? () => _openMessageMenu(message, isSelf) : null,
        child: bigEmoji
            ? Padding(
                padding: const EdgeInsets.symmetric(horizontal: 4),
                child: content)
            : MessageBubble(
                mine: isSelf, place: place, media: media, child: content),
      ),
    );
    if (canAct && RendererBinding.instance.mouseTracker.mouseIsConnected) {
      bubble = MessageHover(
        actionsFirst: isSelf,
        actions: [
          IconButton(
            visualDensity: VisualDensity.compact,
            tooltip: context.l10n.chatReply,
            onPressed: () => _reply(message),
            icon: const Icon(Icons.reply_rounded, size: 18),
          ),
          IconButton(
            visualDensity: VisualDensity.compact,
            tooltip: context.l10n.chatReact,
            onPressed: () => _openReactionPicker(message),
            icon: const Icon(Icons.add_reaction_outlined, size: 18),
          ),
        ],
        child: bubble,
      );
    }

    return SwipeAction(
      icon: Icons.reply_rounded,
      onTriggered: canAct ? () => _reply(message) : null,
      child: Padding(
        padding: EdgeInsets.fromLTRB(
            isSelf ? 48 : 10, place.first ? 8 : 2, isSelf ? 10 : 48, 0),
        child: Row(
          mainAxisAlignment:
              isSelf ? MainAxisAlignment.end : MainAxisAlignment.start,
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            if (!isSelf && group) ...[
              if (place.last)
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => _openProfile(message.senderActor),
                  child: ChatAvatar(
                    name: senderName,
                    imageUrl: senderProfile?.iconUrl ?? '',
                    size: 30,
                    statusKey: senderProfile?.statusKey ?? message.senderActor,
                  ),
                )
              else
                const SizedBox(width: 30),
              const SizedBox(width: 7),
            ],
            Flexible(
              child: Column(
                crossAxisAlignment:
                    isSelf ? CrossAxisAlignment.end : CrossAxisAlignment.start,
                children: [
                  if (!isSelf && group && place.first)
                    Padding(
                      padding: const EdgeInsets.only(left: 13, bottom: 3),
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () => _openProfile(message.senderActor),
                        child: Text(
                          senderName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12.5,
                            fontWeight: FontWeight.w700,
                            color: ChatAvatar.nameColor(context, senderName),
                          ),
                        ),
                      ),
                    ),
                  ConstrainedBox(
                    // Longer lines are hard to read on a computer.
                    constraints: const BoxConstraints(maxWidth: 560),
                    child: MessageArrival(
                      animate: _arrived.remove(message.messageId),
                      mine: isSelf,
                      child: bubble,
                    ),
                  ),
                  _buildReactionRow(message, isSelf),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// A file of a message that is leaving: it has no address yet.
  Widget _buildLeavingFile(PickedMedia file) => Padding(
        padding: const EdgeInsets.only(bottom: 4),
        child: _looksLikeImage(file.name)
            ? ClipRRect(
                borderRadius: BorderRadius.circular(12),
                child: Image.memory(
                  file.bytes,
                  width: 248,
                  height: 186,
                  cacheWidth: 640,
                  fit: BoxFit.cover,
                  gaplessPlayback: true,
                  errorBuilder: (_, __, ___) => _leavingFileName(file.name),
                ),
              )
            : _leavingFileName(file.name),
      );

  Widget _leavingFileName(String name) => Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(Icons.insert_drive_file, color: Colors.white, size: 20),
          const SizedBox(width: 8),
          Flexible(
            child: Text(name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(color: Colors.white)),
          ),
        ],
      );

  /// A symbol with its colour and presentation marks.
  static const _symbol =
      r'\p{Extended_Pictographic}[\u{FE0F}\u{1F3FB}-\u{1F3FF}]*';
  static const _emoji =
      '(?:\\p{Regional_Indicator}{2}|$_symbol(?:\\u{200D}$_symbol)*)';

  /// One to three emoji and nothing else.
  static final _fewEmoji = RegExp('^(?:$_emoji\\s*){1,3}\$', unicode: true);

  /// One to three custom `:shortcode:` emoji and nothing else.
  static final _fewCustomEmoji = RegExp(r'^(?::[A-Za-z0-9_+-]+:\s*){1,3}$');

  /// Time, edit and delivery of a message.
  Widget _buildMessageInfo(ChatMessageItem message, Color color,
      {required bool isSelf, required bool allSeen}) {
    final when = DateTime.fromMillisecondsSinceEpoch(message.createdAtMs);
    final summary = isSelf ? _statusMap[message.messageId] : null;
    final seen = allSeen || (summary != null && summary.seen > 0);
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (message.editedAtMs != null && !message.deleted) ...[
          Text(
            context.l10n.chatEdited,
            style: TextStyle(
                fontSize: 11, fontStyle: FontStyle.italic, color: color),
          ),
          const SizedBox(width: 4),
        ],
        Text(
          MaterialLocalizations.of(context).formatTimeOfDay(
            TimeOfDay.fromDateTime(when),
            alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context),
          ),
          style: TextStyle(fontSize: 11, color: color),
        ),
        if (isSelf) ...[
          const SizedBox(width: 4),
          Tooltip(
            message: summary == null
                ? context.l10n.chatStatusPending
                : _statusTooltip(summary, seen: seen),
            child: _DeliveryCheck(
              summary: summary,
              allSeen: seen,
              color: color,
            ),
          ),
        ],
      ],
    );
  }

  /// In a group the ticks light up with the first reader: here is how many.
  String _statusTooltip(_StatusSummary summary, {required bool seen}) {
    if (!seen) return summary.tooltip(context);
    if (_recipients.length < 2) return context.l10n.chatStatusSeen;
    final count = summary.readAt.length;
    if (count >= _recipients.length) return context.l10n.chatStatusSeenAll;
    return count == 0
        ? context.l10n.chatStatusSeen
        : context.l10n.chatSeenBy(count);
  }

  static const _quickReactions = ['👍', '❤️', '😂', '😮', '😢', '🙏'];

  Future<void> _openMessageMenu(ChatMessageItem message, bool isSelf) async {
    unawaited(HapticFeedback.selectionClick());
    final mine = {
      for (final r in _reactions[message.messageId] ?? const <_ReactionItem>[])
        if (r.me) r.reaction,
    };
    final pinned = _pin?['message_id'] == message.messageId;
    final text = message.payload?.text?.trim() ?? '';
    final readers = _readersOf(message).readers;
    final group = widget.isGroup || _recipients.length > 1;
    final action = await showAppSheet<VoidCallback>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) {
        final l10n = context.l10n;
        final scheme = Theme.of(context).colorScheme;
        Widget tile(IconData icon, String label, VoidCallback run,
                {Color? color}) =>
            ListTile(
              leading: Icon(icon, color: color),
              title: Text(label, style: TextStyle(color: color)),
              onTap: () => Navigator.of(context).pop(run),
            );
        return SafeArea(
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                  child: Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    children: [
                      for (final emoji in _quickReactions)
                        Flexible(
                          child: InkResponse(
                            radius: 26,
                            onTap: () => Navigator.of(context).pop(() =>
                                _sendReaction(message, emoji,
                                    remove: mine.contains(emoji))),
                            child: Container(
                              width: 44,
                              height: 44,
                              alignment: Alignment.center,
                              decoration: BoxDecoration(
                                shape: BoxShape.circle,
                                color: mine.contains(emoji)
                                    ? scheme.primary.withAlpha(50)
                                    : null,
                              ),
                              child: Text(emoji,
                                  textScaler: TextScaler.noScaling,
                                  style: const TextStyle(fontSize: 26)),
                            ),
                          ),
                        ),
                      IconButton(
                        tooltip: l10n.chatReact,
                        onPressed: () => Navigator.of(context)
                            .pop(() => _openReactionPicker(message)),
                        icon: const Icon(Icons.add_reaction_outlined),
                      ),
                    ],
                  ),
                ),
                const Divider(height: 1),
                if (isSelf && group)
                  ListTile(
                    leading: const Icon(Icons.done_all_rounded),
                    title: Text(readers.isEmpty
                        ? l10n.chatSeenByNobody
                        : l10n.chatSeenBy(readers.length)),
                    trailing: ReaderAvatars(readers),
                    onTap: () => Navigator.of(context)
                        .pop(() => unawaited(_openReaders(message))),
                  )
                else if (isSelf && readers.isNotEmpty)
                  ListTile(
                    leading: const Icon(Icons.done_all_rounded),
                    title: Text(l10n.chatSeenAt(
                        readTime(context, readers.first.readAtMs!))),
                  ),
                tile(
                    Icons.reply_rounded, l10n.chatReply, () => _reply(message)),
                tile(Icons.forward_rounded, l10n.chatForward,
                    () => _forwardMessage(message)),
                if (text.isNotEmpty)
                  tile(Icons.copy_rounded, l10n.copy, () {
                    Clipboard.setData(ClipboardData(text: text));
                    ScaffoldMessenger.of(this.context).showSnackBar(
                        SnackBar(content: Text(this.context.l10n.copied)));
                  }),
                if (_canPin)
                  tile(
                      pinned ? Icons.push_pin_rounded : Icons.push_pin_outlined,
                      pinned ? l10n.chatUnpinMessage : l10n.chatPinMessage,
                      () => _togglePin(message)),
                if (isSelf) ...[
                  tile(Icons.edit_outlined, l10n.chatEdit,
                      () => _editMessage(message)),
                  tile(Icons.delete_outline_rounded, l10n.chatDelete,
                      () => _deleteMessage(message),
                      color: scheme.error),
                ],
              ],
            ),
          ),
        );
      },
    );
    if (mounted) action?.call();
  }

  Widget _buildReactionRow(ChatMessageItem message, bool isSelf) {
    final items = _reactions[message.messageId] ?? const [];
    if (items.isEmpty || message.deleted) return const SizedBox.shrink();
    final scheme = Theme.of(context).colorScheme;
    // Resting on the edge of the bubble.
    return Transform.translate(
      offset: const Offset(0, -5),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8),
        child: Wrap(
          spacing: 4,
          runSpacing: 4,
          alignment: isSelf ? WrapAlignment.end : WrapAlignment.start,
          children: [
            for (final r in items)
              Material(
                color: r.me
                    ? Color.alphaBlend(
                        scheme.primary.withAlpha(60), scheme.surface)
                    : scheme.surfaceContainerHigh,
                shape: StadiumBorder(
                    side: BorderSide(color: scheme.surface, width: 2)),
                clipBehavior: Clip.antiAlias,
                child: InkWell(
                  onTap: () => _sendReaction(message, r.reaction, remove: r.me),
                  child: Padding(
                    padding:
                        const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
                    child: Text(
                      r.count > 1 ? '${r.reaction} ${r.count}' : r.reaction,
                      style: const TextStyle(
                          fontSize: 13, fontWeight: FontWeight.w600),
                    ),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }

  /// The other person of a direct chat.
  ModerationTarget? get _peerTarget {
    if (widget.isGroup || _recipients.length != 1) return null;
    final actor = _recipients.first;
    final name = _profiles[actor]?.displayName ?? '';
    return ModerationTarget(
      actor: actor,
      name: name.isEmpty
          ? Uri.parse(actor).pathSegments.lastOrNull ?? actor
          : name,
    );
  }

  Future<void> _loadModeration() async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    try {
      await ModerationStore.instance.load(CoreApi(config: cfg));
    } catch (_) {
      // The core still refuses what a blocked account sends.
    }
  }

  void _onModeration() {
    if (mounted) setState(() {});
  }

  Widget _buildBlockedBar(ModerationTarget target) => SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 10, 16, 12),
          child: Row(
            children: [
              Icon(Icons.block_rounded,
                  color: Theme.of(context).colorScheme.onSurfaceVariant),
              const SizedBox(width: 12),
              Expanded(child: Text(context.l10n.accountBlockedNotice)),
              TextButton(
                onPressed: () => runAccountAction(
                    context, widget.appState, AccountAction.block, target),
                child: Text(context.l10n.accountUnblockAction),
              ),
            ],
          ),
        ),
      );

  Widget _buildComposer() {
    final peer = _peerTarget;
    if (peer != null && ModerationStore.instance.isBlocked(peer.actor)) {
      return _buildBlockedBar(peer);
    }
    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 12),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          for (final unsent in _unsentNotes) _buildUnsentNote(unsent),
          if (_replyTo != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Row(
                children: [
                  Expanded(
                    child: QuotedMessage(
                      author: _nameOf(_replyTo!.senderActor),
                      preview: _replyPreview(_replyTo!),
                    ),
                  ),
                  IconButton(
                    tooltip: context.l10n.chatReplyClear,
                    onPressed: () => setState(() => _replyTo = null),
                    icon: const Icon(Icons.close),
                  ),
                ],
              ),
            ),
          const VideoProgress(),
          if (_media.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  for (var i = 0; i < _media.length; i++)
                    InputChip(
                      avatar: _media[i].bytes.isNotEmpty &&
                              _looksLikeImage(_media[i].name)
                          ? CircleAvatar(
                              backgroundImage: MemoryImage(_media[i].bytes),
                            )
                          : const Icon(Icons.insert_drive_file, size: 18),
                      label: Text(_media[i].name,
                          maxLines: 1, overflow: TextOverflow.ellipsis),
                      onDeleted: () => setState(() => _media.removeAt(i)),
                    ),
                ],
              ),
            ),
          Container(
            padding: const EdgeInsets.fromLTRB(6, 4, 6, 4),
            decoration: BoxDecoration(
              color: Theme.of(context).colorScheme.surfaceContainerHigh,
              borderRadius: BorderRadius.circular(28),
              border: Border.all(
                color: Theme.of(context).colorScheme.outlineVariant,
              ),
            ),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                IconButton(
                  tooltip: context.l10n.composeAttachments,
                  visualDensity: VisualDensity.compact,
                  onPressed: _openAttachMenu,
                  icon: const Icon(Icons.add_circle_outline_rounded, size: 22),
                ),
                Expanded(
                  child: MentionSuggestions(
                    controller: _composerCtrl, focusNode: _composerFocus,
                    first: _profiles.values,
// What is written in a chat is private: the relay is not asked.
                    network: false,
                    child: TextField(
                      controller: _composerCtrl,
                      focusNode: _composerFocus,
                      minLines: 1,
                      maxLines: 5,
                      textCapitalization: TextCapitalization.sentences,
                      textInputAction: TextInputAction.send,
                      decoration: InputDecoration(
                        hintText: context.l10n.chatMessageHint,
                        filled: false,
                        isDense: true,
                        border: InputBorder.none,
                        enabledBorder: InputBorder.none,
                        focusedBorder: InputBorder.none,
                        contentPadding:
                            const EdgeInsets.symmetric(vertical: 10),
                      ),
                      onSubmitted: (_) => _sendMessage(),
                    ),
                  ),
                ),
                IconButton(
                  tooltip: context.l10n.composeEmojiButton,
                  visualDensity: VisualDensity.compact,
                  onPressed: _insertEmoji,
                  icon: const Icon(Icons.emoji_emotions_outlined, size: 20),
                ),
                const SizedBox(width: 4),
                ValueListenableBuilder(
                  valueListenable: _composerCtrl,
                  builder: (context, draft, _) {
                    final empty = draft.text.trim().isEmpty && _media.isEmpty;
                    return _ChatSendButton(
                      sending: empty && _sendingNotes > 0,
                      record: empty,
                      onPressed: empty ? _recordVoice : _sendMessage,
                    );
                  },
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Future<void> _openAttachMenu() async {
    final action = await showAppSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _AttachOption(
              icon: Icons.attach_file_rounded,
              label: context.l10n.composeAttachments,
              value: 'file',
            ),
            _AttachOption(
              icon: Icons.mic_none_rounded,
              label: context.l10n.chatAudioNote,
              value: 'audio',
            ),
            _AttachOption(
              icon: Icons.videocam_outlined,
              label: context.l10n.chatVideoNote,
              value: 'video',
            ),
            _AttachOption(
              icon: Icons.gif_box_outlined,
              label: context.l10n.chatGif,
              value: 'gif',
            ),
          ],
        ),
      ),
    );
    if (!mounted || action == null) return;
    switch (action) {
      case 'audio':
        await _recordNote(video: false);
      case 'video':
        await _recordNote(video: true);
      case 'gif':
        await _openGifPicker();
      default:
        await _pickFiles();
    }
  }

  Widget _systemNotice(BuildContext context, ChatPayload payload,
      ChatMessageItem message, bool isSelf) {
    final label = chatSystemNotice(context.l10n, payload.action) ??
        payload.text?.trim() ??
        '';
    if (label.isEmpty) return const SizedBox.shrink();
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 8),
      child: Center(
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          decoration: BoxDecoration(
            color: Theme.of(context).colorScheme.surfaceContainerHigh,
            borderRadius: BorderRadius.circular(14),
          ),
          child: Text(
            label,
            textAlign: TextAlign.center,
            style: Theme.of(context).textTheme.labelSmall?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
          ),
        ),
      ),
    );
  }

  void _focusComposer() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _composerFocus.requestFocus();
    });
  }

  KeyEventResult _handleComposerKey(FocusNode node, KeyEvent event) {
    if (event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key != LogicalKeyboardKey.enter &&
        key != LogicalKeyboardKey.numpadEnter) {
      return KeyEventResult.ignored;
    }
    if (HardwareKeyboard.instance.isAltPressed) {
      _insertNewline();
      return KeyEventResult.handled;
    }
    // A key held down is one send.
    if (event is KeyDownEvent) _sendMessage();
    return KeyEventResult.handled;
  }

  void _insertNewline() {
    final text = _composerCtrl.text;
    final selection = _composerCtrl.selection;
    final start = selection.isValid ? selection.start : text.length;
    final end = selection.isValid ? selection.end : text.length;
    final next = text.replaceRange(start, end, '\n');
    _composerCtrl.value = TextEditingValue(
      text: next,
      selection: TextSelection.collapsed(offset: start + 1),
    );
  }

  String _messageText(ChatMessageItem message) {
    if (message.deleted) return context.l10n.chatMessageDeleted;
    final payload = message.payload;
    if (payload == null) return message.bodyJson;
    if (payload.op == 'message' || payload.op == 'edit') {
      final text = payload.text?.trim() ?? '';
      if (text.isNotEmpty) return text;
      if ((payload.attachments?.isNotEmpty ?? false)) return '';
      return context.l10n.chatMessageEmpty;
    }
    return payload.text ?? context.l10n.chatMessageEmpty;
  }

  String _replyPreview(ChatMessageItem message) {
    if (message.deleted) return context.l10n.chatMessageDeleted;
    final payload = message.payload;
    if (payload == null) return message.bodyJson;
    final text = payload.text?.trim();
    if (text != null && text.isNotEmpty) return text;
    return chatAttachmentsLabel(
            context.l10n, payload.attachments ?? const <ChatAttachment>[]) ??
        context.l10n.chatMessageEmpty;
  }

  ChatMessageItem? _findMessageById(String id) {
    for (final m in _messages) {
      if (m.messageId == id) return m;
    }
    return null;
  }

  Widget _buildAttachments(List<ChatAttachment> attachments,
      {bool isSelf = false}) {
    final audio =
        attachments.where((a) => _isAudio(a.mediaType, a.url, a.name)).toList();
    final videoNotes = attachments.where(_isVideoNote).toList();
    final media = attachments
        .where((a) =>
            !_isVideoNote(a) &&
            _isMedia(a.mediaType, a.url, a.name) &&
            !_isAudio(a.mediaType, a.url, a.name))
        .toList();
    final docs = attachments
        .where((a) => !_isMedia(a.mediaType, a.url, a.name))
        .toList();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final a in audio)
          Padding(
            padding: const EdgeInsets.only(bottom: 6),
            child: VoiceTile(
              key: ValueKey(_attachmentUrl(a)),
              url: _attachmentUrl(a),
              isSelf: isSelf,
              duration: a.duration,
              waveform: a.waveform,
            ),
          ),
        for (final a in videoNotes)
          VideoNoteTile(
            key: ValueKey(_attachmentUrl(a)),
            url: _attachmentUrl(a),
            duration: a.duration,
          ),
        if (media.isNotEmpty)
          Wrap(
            spacing: 4,
            runSpacing: 4,
            children: [
              for (final a in media)
                SizedBox.fromSize(
                  size: _tileSize(a, alone: media.length == 1),
                  child: InlineMediaTile(
                    url: _attachmentUrl(a),
                    mediaType: _effectiveMediaType(a),
                    name: a.name,
                    cacheWidth: media.length == 1 ? 640 : 320,
                    autoplay: false,
                    muted: false,
                    poster: true,
                    onOpen: () => _openMediaViewer(attachments, a),
                  ),
                ),
            ],
          ),
        if (docs.isNotEmpty) ...[
          if (media.isNotEmpty) const SizedBox(height: 8),
          for (final a in docs)
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              leading: const Icon(Icons.insert_drive_file),
              title: Text(a.name ?? context.l10n.composeAttachments,
                  maxLines: 1, overflow: TextOverflow.ellipsis),
              onTap: () => _openDocument(a),
            ),
        ],
      ],
    );
  }

  /// One photo keeps its shape, several are squares side by side.
  static Size _tileSize(ChatAttachment media, {required bool alone}) {
    if (!alone) return const Size(122, 122);
    final width = media.width ?? 0;
    final height = media.height ?? 0;
    final ratio = width > 0 && height > 0 ? width / height : 4 / 3;
    return Size(248, 248 / ratio.clamp(0.75, 1.9));
  }

  bool _looksLikeImage(String name) => _hasExtension(name, _imageExtensions);

  static const Set<String> _imageExtensions = {
    '.png',
    '.jpg',
    '.jpeg',
    '.gif',
    '.webp',
    '.bmp',
    '.heic',
    '.avif',
  };

  static const Set<String> _videoExtensions = {
    '.mp4',
    '.webm',
    '.mov',
    '.m4v',
    '.mkv',
    '.ogv',
  };

  static const Set<String> _audioExtensions = {
    '.m4a',
    '.mp3',
    '.ogg',
    '.opus',
    '.wav',
    '.aac',
    '.flac',
    '.oga',
  };

  bool _hasExtension(String? value, Set<String> extensions) {
    var v = (value ?? '').toLowerCase().trim();
    if (v.isEmpty) return false;
    final query = v.indexOf('?');
    if (query >= 0) v = v.substring(0, query);
    final fragment = v.indexOf('#');
    if (fragment >= 0) v = v.substring(0, fragment);
    return extensions.any(v.endsWith);
  }

  bool _isGenericMediaType(String mediaType) {
    final mt = mediaType.toLowerCase().trim();
    return mt.isEmpty ||
        mt == 'application/octet-stream' ||
        mt == 'binary/octet-stream';
  }

  bool _isAudio(String mediaType, String url, [String? name]) {
    final mt = mediaType.toLowerCase().trim();
    if (mt.startsWith('audio/')) return true;
    if (mt.startsWith('video/')) return false;
    if (!_isGenericMediaType(mediaType)) return false;
    return _hasExtension(url, _audioExtensions) ||
        _hasExtension(name, _audioExtensions);
  }

  bool _isVideo(String mediaType, String url, [String? name]) {
    final mt = mediaType.toLowerCase().trim();
    if (mt.startsWith('video/')) return true;
    if (mt.startsWith('audio/')) return false;
    if (!_isGenericMediaType(mediaType)) return false;
    return _hasExtension(url, _videoExtensions) ||
        _hasExtension(name, _videoExtensions);
  }

  bool _isImage(String mediaType, String url, [String? name]) {
    final mt = mediaType.toLowerCase().trim();
    if (mt.startsWith('image/')) return true;
    if (mt.startsWith('video/') || mt.startsWith('audio/')) return false;
    if (!_isGenericMediaType(mediaType)) return false;
    return _hasExtension(url, _imageExtensions) ||
        _hasExtension(name, _imageExtensions);
  }

  bool _isVideoNote(ChatAttachment a) =>
      a.note && _isVideo(a.mediaType, a.url, a.name);

  bool _isMedia(String mediaType, String url, [String? name]) =>
      _isAudio(mediaType, url, name) ||
      _isVideo(mediaType, url, name) ||
      _isImage(mediaType, url, name);

  /// Uploads report the type as camelCase, but older payloads and generic
  /// `application/octet-stream` values are common. Fall back to the attachment
  /// name and URL extension so a media note never turns into a plain file.
  String _effectiveMediaType(ChatAttachment attachment) {
    final mt = attachment.mediaType.toLowerCase().trim();
    if (mt.isNotEmpty && !_isGenericMediaType(attachment.mediaType)) {
      return mt;
    }
    if (_isVideo(mt, attachment.url, attachment.name)) return 'video/mp4';
    if (_isAudio(mt, attachment.url, attachment.name)) return 'audio/mp4';
    if (_isImage(mt, attachment.url, attachment.name)) return 'image/jpeg';
    return mt;
  }

  void _openDocument(ChatAttachment attachment) {
    if (!isEncryptedMediaReference(attachment.url)) {
      openUrlExternal(attachment.url);
      return;
    }
    unawaited(saveMediaFile(context,
        url: _attachmentUrl(attachment), mediaType: attachment.mediaType));
  }

  void _openMediaViewer(
      List<ChatAttachment> attachments, ChatAttachment focus) {
    // An encrypted file is only known to the viewer by its local address.
    String viewerUrl(ChatAttachment a) =>
        isEncryptedMediaReference(a.url) ? _attachmentUrl(a) : a.url;
    final items = attachments
        .where((a) => _isMedia(a.mediaType, a.url, a.name))
        .map((a) => NoteAttachment(
              url: viewerUrl(a),
              mediaType: _effectiveMediaType(a),
            ))
        .toList();
    if (items.isEmpty) {
      _openDocument(focus);
      return;
    }
    Navigator.of(context).push(
      mediaViewerRoute(
        MediaViewerScreen(
          appState: widget.appState,
          url: viewerUrl(focus),
          mediaType: _effectiveMediaType(focus),
          attachments: items,
          initialIndex: items.indexWhere((a) => a.url == viewerUrl(focus)),
        ),
      ),
    );
  }
}

class _UnsentNote {
  _UnsentNote(this.note, this.clientId, this.replyTo);

  final RecordedNote note;

  /// The same for every try, so that it is not delivered twice.
  final String clientId;
  final String? replyTo;

  /// The attachment, once the file was uploaded.
  Map<String, dynamic>? uploaded;
  String error = '';
}

/// How far the newest message is.
enum _Latest { near, away, unread }

/// Back to the newest message, with a mark when it has not been seen.
class _LatestButton extends StatelessWidget {
  const _LatestButton({required this.state, required this.onPressed});

  final ValueListenable<_Latest> state;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
        valueListenable: state,
        builder: (context, value, _) => IgnorePointer(
          ignoring: value == _Latest.near,
          child: AnimatedScale(
            scale: value == _Latest.near ? 0 : 1,
            duration: const Duration(milliseconds: 180),
            curve: Curves.easeOut,
            child: Badge(
              isLabelVisible: value == _Latest.unread,
              smallSize: 11,
              child: IconButton.filledTonal(
                tooltip: context.l10n.chatLatest,
                onPressed: onPressed,
                icon: const Icon(Icons.keyboard_arrow_down_rounded),
              ),
            ),
          ),
        ),
      );
}

class _ChatSendButton extends StatelessWidget {
  const _ChatSendButton({
    required this.sending,
    required this.record,
    required this.onPressed,
  });

  final bool sending;

  /// With nothing to send it records a voice message.
  final bool record;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final enabled = onPressed != null;
    return Padding(
      padding: const EdgeInsets.only(bottom: 2),
      child: Opacity(
        opacity: enabled ? 1 : 0.5,
        child: Material(
          color: Colors.transparent,
          child: InkWell(
            borderRadius: BorderRadius.circular(999),
            onTap: onPressed,
            child: Container(
              width: 40,
              height: 40,
              decoration: const BoxDecoration(
                shape: BoxShape.circle,
                gradient: LinearGradient(
                  begin: Alignment.topLeft,
                  end: Alignment.bottomRight,
                  colors: [
                    Color(UiTokens.brandViolet),
                    Color(UiTokens.brandCyan),
                  ],
                ),
              ),
              child: sending
                  ? const Padding(
                      padding: EdgeInsets.all(10),
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: Colors.white,
                      ),
                    )
                  : Icon(record ? Icons.mic_rounded : Icons.send_rounded,
                      color: Colors.white, size: 20),
            ),
          ),
        ),
      ),
    );
  }
}

class _DeliveryCheck extends StatelessWidget {
  const _DeliveryCheck({
    required this.summary,
    required this.allSeen,
    required this.color,
  });

  final _StatusSummary? summary;
  final bool allSeen;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Icon(summary?.icon ?? Icons.schedule,
        size: 15, color: allSeen ? const Color(0xFF67E8F9) : color);
  }
}

class _StatusSummary {
  int sent = 0;
  int delivered = 0;
  int seen = 0;
  int queued = 0;

  bool sameAs(_StatusSummary? other) =>
      other != null &&
      sent == other.sent &&
      delivered == other.delivered &&
      seen == other.seen &&
      queued == other.queued &&
      mapEquals(readAt, other.readAt) &&
      mapEquals(reached, other.reached);

  /// When each member read the message.
  final Map<String, int> readAt = {};

  /// How far it got for each of the others.
  final Map<String, String> reached = {};

  void add(String status, {String actor = '', int atMs = 0}) {
    final s = status.toLowerCase();
    final read = s == 'seen' || s == 'read';
    if (actor.isNotEmpty) {
      if (read) {
        readAt[actor] = atMs;
      } else {
        reached[actor] = s;
      }
    }
    if (read) {
      seen += 1;
    } else if (s == 'delivered') {
      delivered += 1;
    } else if (s == 'sent') {
      sent += 1;
    } else if (s == 'queued') {
      queued += 1;
    }
  }

  IconData get icon {
    if (seen > 0) return Icons.done_all;
    if (delivered > 0) return Icons.done_all;
    if (sent > 0) return Icons.check;
    if (queued > 0) return Icons.schedule;
    return Icons.schedule;
  }

  String get bestStatus {
    if (seen > 0) return 'seen';
    if (delivered > 0) return 'delivered';
    if (sent > 0) return 'sent';
    if (queued > 0) return 'queued';
    return '';
  }

  String tooltip(BuildContext context) {
    if (seen > 0) return context.l10n.chatStatusSeen;
    if (delivered > 0) return context.l10n.chatStatusDelivered;
    if (sent > 0) return context.l10n.chatStatusSent;
    if (queued > 0) return context.l10n.chatStatusQueued;
    return context.l10n.chatStatusPending;
  }
}

class _ReactionItem {
  _ReactionItem({
    required this.reaction,
    required this.count,
    required this.me,
  });

  final String reaction;
  final int count;
  final bool me;
}

class _GifPicker extends StatefulWidget {
  const _GifPicker({required this.prefs, required this.onPick});

  final UiPrefs prefs;
  final Future<void> Function(GifResult) onPick;

  @override
  State<_GifPicker> createState() => _GifPickerState();
}

class _GifPickerState extends State<_GifPicker> {
  final TextEditingController _search = TextEditingController();
  bool _loading = false;
  bool _missingKey = false;
  List<GifResult> _items = const [];
  Timer? _debounce;
  final List<String> _suggestions = const [
    'funny',
    'love',
    'wow',
    'party',
    'sad',
    'cat',
    'dog'
  ];

  @override
  void initState() {
    super.initState();
    _load();
    _search.addListener(_onQuery);
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _search.dispose();
    super.dispose();
  }

  void _onQuery() {
    _debounce?.cancel();
    _debounce = Timer(const Duration(milliseconds: 300), _load);
  }

  Future<void> _load() async {
    final query = _search.text.trim();
    if (widget.prefs.gifApiKey.trim().isEmpty) {
      if (mounted) {
        setState(() {
          _missingKey = true;
          _items = const [];
          _loading = false;
        });
      }
      return;
    }
    _missingKey = false;
    setState(() => _loading = true);
    try {
      final items = await GifService.search(
        query,
        apiKey: widget.prefs.gifApiKey,
      );
      if (mounted) setState(() => _items = items);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final height = MediaQuery.of(context).size.height * 0.6;
    return SafeArea(
      child: SizedBox(
        height: height,
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 12, 16, 8),
              child: TextField(
                controller: _search,
                decoration: InputDecoration(
                  hintText: context.l10n.chatGifSearchHint,
                  prefixIcon: const Icon(Icons.search),
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Wrap(
                spacing: 8,
                runSpacing: 6,
                children: [
                  for (final s in _suggestions)
                    ActionChip(
                      label: Text(s),
                      onPressed: () {
                        _search.text = s;
                        _search.selection =
                            TextSelection.collapsed(offset: s.length);
                        _load();
                      },
                    ),
                ],
              ),
            ),
            if (_loading) const LinearProgressIndicator(minHeight: 2),
            Expanded(
              child: _missingKey
                  ? Center(child: Text(context.l10n.chatGifMissingKey))
                  : _items.isEmpty
                      ? Center(child: Text(context.l10n.chatGifEmpty))
                      : GridView.builder(
                          padding: const EdgeInsets.all(12),
                          gridDelegate:
                              const SliverGridDelegateWithFixedCrossAxisCount(
                            crossAxisCount: 3,
                            crossAxisSpacing: 8,
                            mainAxisSpacing: 8,
                          ),
                          itemCount: _items.length,
                          itemBuilder: (context, index) {
                            final gif = _items[index];
                            return InkWell(
                              onTap: () => widget.onPick(gif),
                              child: ClipRRect(
                                borderRadius: BorderRadius.circular(10),
                                child: Image.network(
                                  gif.previewUrl,
                                  cacheWidth: 320,
                                  fit: BoxFit.cover,
                                  filterQuality: FilterQuality.low,
                                  errorBuilder: (_, __, ___) => Container(
                                    color: Theme.of(context)
                                        .colorScheme
                                        .surfaceContainerHighest,
                                    child:
                                        const Icon(Icons.broken_image_outlined),
                                  ),
                                ),
                              ),
                            );
                          },
                        ),
            ),
          ],
        ),
      ),
    );
  }
}

class _AttachOption extends StatelessWidget {
  const _AttachOption({
    required this.icon,
    required this.label,
    required this.value,
  });

  final IconData icon;
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return ListTile(
      leading: Icon(icon),
      title: Text(label),
      onTap: () => Navigator.of(context).pop(value),
    );
  }
}
