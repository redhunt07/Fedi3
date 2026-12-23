import '../utils/app_sheet.dart';
import '../../services/user_activity.dart';
import '../../services/app_activity.dart';
import '../../services/media_upload_service.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:file_selector/file_selector.dart';
import 'package:audioplayers/audioplayers.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_models.dart';
import '../../model/contact_key.dart';
import '../../model/core_config.dart';
import '../../model/note_models.dart';
import '../../model/ui_prefs.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../services/incoming_call_notifications.dart';
import '../../services/sound_service.dart';
import '../../services/gif_service.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/time_ago.dart';
import '../utils/open_url.dart';
import '../utils/chat_media_url.dart';
import '../utils/media_url.dart';
import '../utils/save_media.dart';
import '../widgets/network_error_card.dart';
import '../widgets/inline_media_tile.dart';
import '../screens/media_viewer_screen.dart';
import 'call_screen.dart';
import 'profile_screen.dart';
import 'verify_contact_screen.dart';
import '../widgets/account_moderation.dart';
import '../widgets/emoji_picker.dart';
import '../widgets/audio_note_recorder.dart';
import '../widgets/media_note_recorder.dart';
import '../widgets/status_avatar.dart';
import '../../state/peer_presence_store.dart';
import '../../state/chat_status_store.dart';
import '../../state/moderation_store.dart';
import 'package:http/http.dart' as http;
import '../widgets/video_progress.dart';

class ChatThreadScreen extends StatefulWidget {
  const ChatThreadScreen({
    super.key,
    required this.appState,
    required this.threadId,
    required this.title,
    this.isGroup = false,
    this.initialSearch,
  });

  final AppState appState;
  final String threadId;
  final String title;
  final bool isGroup;
  final String? initialSearch;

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
  Timer? _callPollTimer;
  Timer? _messagePoll;
  StreamSubscription<bool>? _activity;
  bool _pendingMessageRefresh = false;
  // Last loaded messages and their edits: the safety-net poll skips rebuilding
  // the list when nothing changed.
  String _lastSnapshot = '';
  final Set<String> _reactedIds = {};
  int _lastCallSignalMs = 0;
  int _lastCallSignalId = 0;
  String? _incomingCallId;
  String? _incomingCallFrom;
  bool _callPromptOpen = false;
  bool _callAnsweredElsewhere = false;
  Timer? _incomingCallTimer;
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  Timer? _loadRetry;
  Timer? _typingDebounce;
  final List<_PickedMedia> _media = [];
  String? _sendClientId;
  String? _sendFingerprint;
  bool _sending = false;
  Map<String, _StatusSummary> _statusMap = const {};
  bool _olderRequested = false;
  final Set<String> _seenMessageIds = <String>{};
  Map<String, List<_ReactionItem>> _reactions = const {};
  ChatMessageItem? _replyTo;
  final Map<String, int> _typingActors = {};
  List<String> _recipients = const [];
  Map<String, ActorProfile> _profiles = const {};
  List<ContactKey> _contactKeys = const [];
  int _lastTypingSentMs = 0;
  CoreConfig? _streamConfig;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;

  @override
  void initState() {
    super.initState();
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
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _loadMessages(reset: true);
      _loadThreadMeta();
      if (initialSearch.isNotEmpty) {
        _runSearch(initialSearch);
      }
    });
    _markSeen();
    _markThreadSeen();
    _lastCallSignalMs = DateTime.now().millisecondsSinceEpoch - 30000;
    // Call signals for this thread also arrive through the chat event
    // stream; the poll is a fallback, so it does not need a 2 s heartbeat.
    _callPollTimer = AppActivity.periodic(const Duration(seconds: 4), (_) {
      _pollCallSignals();
    });
    // The chat SSE stream already pushes new messages; this poll is only a
    // safety net, so it does not need to refetch everything every 5 seconds.
    _messagePoll = AppActivity.periodic(
        const Duration(seconds: 15), (_) => _loadMessages(reset: true));
    _activity = AppActivity.changes.listen((foreground) {
      if (foreground && mounted) {
        _loadMessages(reset: true);
        _pollCallSignals();
      }
    });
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
    unawaited(_loadModeration());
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
    _streamSub?.cancel();
    _streamDebounce?.cancel();
    _streamRetry?.cancel();
    _loadRetry?.cancel();
    _typingDebounce?.cancel();
    _searchDebounce?.cancel();
    _callPollTimer?.cancel();
    _messagePoll?.cancel();
    _activity?.cancel();
    ModerationStore.instance.removeListener(_onModeration);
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
      if (ty.startsWith('typing:')) {
        final actor = ty.substring('typing:'.length).trim();
        if (actor.isNotEmpty) {
          _markTyping(actor);
        }
        return;
      }
      if (ty == 'call') {
        _pollCallSignals();
        return;
      }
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

  void _markTyping(String actor) {
    final now = DateTime.now().millisecondsSinceEpoch;
    setState(() => _typingActors[actor] = now + 4000);
    Future.delayed(const Duration(seconds: 4), () {
      if (!mounted) return;
      final expires = _typingActors[actor];
      if (expires != null && expires <= DateTime.now().millisecondsSinceEpoch) {
        setState(() => _typingActors.remove(actor));
      }
    });
  }

  void _onComposerChanged() {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final text = _composerCtrl.text.trim();
    if (text.isEmpty) return;
    // An on-screen keyboard sends no key events.
    UserActivity.touch();
    _typingDebounce?.cancel();
    _typingDebounce = Timer(const Duration(milliseconds: 600), () async {
      final now = DateTime.now().millisecondsSinceEpoch;
      if (now - _lastTypingSentMs < 2000) return;
      _lastTypingSentMs = now;
      try {
        await CoreApi(config: cfg).sendChatTyping(threadId: widget.threadId);
      } catch (_) {}
    });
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

  Future<void> _startCall(String mediaType) async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => CallScreen(
          appState: widget.appState,
          threadId: widget.threadId,
          title: _title,
          mediaType: mediaType,
          isGroup: widget.isGroup,
        ),
      ),
    );
    _incomingCallId = null;
  }

  Future<void> _pollCallSignals() async {
    if (!mounted || CallScreen.active > 0 || !AppActivity.foreground) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      final items = await CoreApi(config: cfg).fetchChatCallSignals(
        threadId: widget.threadId,
        afterMs: _lastCallSignalMs,
        afterId: _lastCallSignalId,
      );
      final ended = items.where(endsCall).map((s) => s.callId).toSet();
      // Another client of the same account answered: stop ringing here and do
      // not send a busy decline for a call that is already owned elsewhere.
      final accepted =
          items.where((s) => s.action == 'accept').map((s) => s.callId).toSet();
      for (final s in items) {
        if (s.id > _lastCallSignalId) _lastCallSignalId = s.id;
        if (s.createdAtMs > _lastCallSignalMs) {
          _lastCallSignalMs = s.createdAtMs;
        }
      }
      if (_callPromptOpen) {
        if (mounted &&
            items.any((s) => stopsRinging(s,
                callId: _incomingCallId,
                caller: _incomingCallFrom,
                self: _selfActor()))) {
          _callAnsweredElsewhere = true;
          Navigator.of(context, rootNavigator: true).pop(false);
        }
        return;
      }
      for (final s in items) {
        // Joining is open: the SFU flag gates hosting, not accepting an invite.
        if (s.action == 'conference_start') {
          if (_incomingCallId == s.callId) continue;
          if (s.fromActor == _selfActor()) continue;
          final roomId = s.data['room_id']?.toString() ?? '';
          if (roomId.isEmpty) continue;
          _incomingCallId = s.callId;
          unawaited(_showIncomingConference(s, roomId));
          break;
        }
        if (s.action != 'invite') continue;
        // Skip invites whose call was already settled in this same batch.
        if (accepted.contains(s.callId) || ended.contains(s.callId)) continue;
        if (_incomingCallId == s.callId) continue;
        if (s.fromActor == _selfActor()) continue;
        final media = s.data['media']?.toString() ?? 'audio';
        _incomingCallId = s.callId;
        unawaited(_showIncomingCall(s, media));
        break;
      }
    } catch (_) {}
  }

  Future<void> _showIncomingConference(
    ChatCallSignal signal,
    String roomId,
  ) async {
    if (_callPromptOpen || !mounted || !IncomingCallGate.claim(signal.callId)) {
      return;
    }
    _callPromptOpen = true;
    _incomingCallFrom = signal.fromActor;
    unawaited(SoundService.playCallLoop());
    _incomingCallTimer?.cancel();
    _incomingCallTimer = Timer(const Duration(seconds: 60), () {
      if (!mounted || !_callPromptOpen) return;
      Navigator.of(context, rootNavigator: true).pop(false);
    });
    final from = signal.fromActor;
    final accepted = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.callIncoming),
        content: Row(
          children: [
            CircleAvatar(
              radius: 24,
              backgroundColor:
                  Theme.of(context).colorScheme.primary.withAlpha(35),
              child: Icon(Icons.hub_rounded,
                  color: Theme.of(context).colorScheme.primary),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(_usernameFromActor(from)),
                  Text(
                    context.l10n.conferenceSectionTitle,
                    style: Theme.of(context).textTheme.labelSmall,
                  ),
                ],
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.callDecline),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.callAccept),
          ),
        ],
      ),
    );
    _incomingCallTimer?.cancel();
    _incomingCallTimer = null;
    await SoundService.stopCall();
    _callPromptOpen = false;
    if (accepted != true) {
      _incomingCallId = null;
      return;
    }
    debugPrint('[conf] invite accepted room=$roomId host=$from');
    if (!mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => CallScreen(
          appState: widget.appState,
          threadId: widget.threadId,
          title: _title,
          mediaType: 'video',
          isGroup: true,
          incoming: true,
          conference: true,
          callId: signal.callId,
          remoteActor: from,
          conferenceRoomId: roomId,
          conferenceHostActor: from,
        ),
      ),
    );
    _incomingCallId = null;
  }

  Future<void> _showIncomingCall(ChatCallSignal signal, String media) async {
    if (_callPromptOpen || !mounted || !IncomingCallGate.claim(signal.callId)) {
      return;
    }
    _callPromptOpen = true;
    _callAnsweredElsewhere = false;
    _incomingCallFrom = signal.fromActor;
    unawaited(SoundService.playCallLoop());
    _incomingCallTimer?.cancel();
    _incomingCallTimer = Timer(const Duration(seconds: 60), () {
      if (!mounted || !_callPromptOpen) return;
      Navigator.of(context, rootNavigator: true).pop(false);
    });
    final from = signal.fromActor;
    final accepted = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.callIncoming),
        content: Row(
          children: [
            CircleAvatar(
              radius: 24,
              backgroundColor:
                  Theme.of(context).colorScheme.primary.withAlpha(35),
              child: Icon(
                media == 'video' ? Icons.videocam_rounded : Icons.call_rounded,
                color: Theme.of(context).colorScheme.primary,
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(_usernameFromActor(from)),
                  Text(
                    media == 'video'
                        ? context.l10n.callIncomingVideo
                        : context.l10n.callIncomingAudio,
                    style: Theme.of(context).textTheme.labelSmall,
                  ),
                ],
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.callDecline),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(context.l10n.callAccept),
          ),
        ],
      ),
    );
    _incomingCallTimer?.cancel();
    _incomingCallTimer = null;
    await SoundService.stopCall();
    _callPromptOpen = false;
    final answeredElsewhere = _callAnsweredElsewhere;
    _callAnsweredElsewhere = false;
    if (accepted != true) {
      _incomingCallId = null;
      // The caller left or another linked client replied: closing the dialog
      // here must not send a decline.
      if (!answeredElsewhere) {
        try {
          await CoreApi(config: widget.appState.config!).sendChatCallSignal(
            threadId: widget.threadId,
            callId: signal.callId,
            action: 'decline',
            to: from,
          );
        } catch (_) {}
      }
      return;
    }
    if (!mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => CallScreen(
          appState: widget.appState,
          threadId: widget.threadId,
          title: _title,
          mediaType: media,
          isGroup: widget.isGroup,
          incoming: true,
          callId: signal.callId,
          remoteActor: from,
        ),
      ),
    );
    _incomingCallId = null;
  }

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
      }
      if (items.isNotEmpty) {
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
          unawaited(Future.wait(receipts.map((m) async {
            _seenMessageIds.add(m.messageId);
            try {
              await api.markChatSeen(
                  threadId: m.threadId, messageId: m.messageId);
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

  /// Newest own message that every recipient has seen. Receipts are
  /// cumulative: reading a message means having read everything before it.
  int _seenCutoffMs(String selfActor) {
    var cutoff = 0;
    for (final m in _messages) {
      if (m.senderActor != selfActor || m.createdAtMs <= cutoff) continue;
      final summary = _statusMap[m.messageId];
      if (summary != null && summary.seen >= _seenTarget) {
        cutoff = m.createdAtMs;
      }
    }
    return cutoff;
  }

  /// Readers needed for "seen by everyone". Until the member list loads (or
  /// when it cannot be loaded) a direct chat needs one reader: the ticks
  /// used to stay grey forever when the member request failed.
  int get _seenTarget => _recipients.isEmpty ? 1 : _recipients.length;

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
      for (final it in raw) {
        if (it is! Map) continue;
        final msgId = it['message_id']?.toString() ?? '';
        final status = it['status']?.toString() ?? '';
        if (msgId.isEmpty || status.isEmpty) continue;
        final current = fresh[msgId] ?? _StatusSummary();
        current.add(status);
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

  Future<void> _sendMessage() async {
    if (_sending) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final draft = _composerCtrl.text;
    final text = draft.trim();
    if (text.isEmpty && _media.isEmpty) return;
    final media = List.of(_media);
    final reply = _replyTo;
    _focusComposer();
    setState(() => _sending = true);
    try {
      final api = CoreApi(config: cfg);
      final attachments = <Map<String, dynamic>>[];
      for (final m in media) {
        // Kept for a retry, so that a failed send does not upload it again.
        attachments.add(m.uploaded ??= await MediaUploadService.uploadChat(api,
            bytes: m.bytes, filename: m.name));
      }
      final fingerprint =
          jsonEncode([widget.threadId, text, attachments, reply?.messageId]);
      if (_sendFingerprint != fingerprint || _sendClientId == null) {
        _sendFingerprint = fingerprint;
        _sendClientId = base64UrlEncode(
                List<int>.generate(18, (_) => Random.secure().nextInt(256)))
            .replaceAll('=', '');
      }
      await api.sendChatMessage(
        threadId: widget.threadId,
        clientMessageId: _sendClientId,
        recipients: const [],
        text: text,
        attachments: attachments,
        replyTo: reply?.messageId,
      );
      if (!mounted) return;
      _sendClientId = null;
      _sendFingerprint = null;
      _error = null;
      ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar();
      if (_composerCtrl.text == draft) _composerCtrl.clear();
      if (identical(_replyTo, reply)) _replyTo = null;
      _media.removeWhere(media.contains);
      await _loadMessages(reset: true);
    } catch (e) {
      if (mounted) {
        // The draft and the attachments stay so the send can be retried; the
        // error must be visible even when the thread already has messages.
        final reason = e is MediaTooLargeException
            ? context.l10n.visualFileTooLarge
            : e.toString();
        setState(() => _error = reason);
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(context.l10n.chatSendFailed(reason)),
            action: SnackBarAction(
              label: context.l10n.retry,
              onPressed: _sendMessage,
            ),
          ),
        );
      }
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  Future<void> _recordNote(bool video) async {
    if (video && Platform.isLinux) {
      await _pickVideoNote();
      return;
    }
    final path = await showDialog<String>(
      context: context,
      barrierDismissible: false,
      builder: (context) => video
          ? const MediaNoteRecorder(video: true)
          : const AudioNoteRecorder(),
    );
    if (path == null || path.trim().isEmpty) {
      if (mounted) setState(() => _error = context.l10n.chatRecordingEmpty);
      return;
    }
    try {
      final bytes = await File(path).readAsBytes();
      if (!mounted) return;
      setState(() {
        _media.add(_PickedMedia(
          name: path.split(Platform.pathSeparator).last,
          bytes: bytes,
        ));
      });
      await _sendMessage();
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _pickVideoNote() async {
    try {
      final file = await openFile(
        acceptedTypeGroups: const [
          XTypeGroup(
            label: 'video',
            extensions: ['mp4', 'mov', 'webm', 'mkv', 'm4v'],
          ),
        ],
      );
      if (file == null) return;
      final bytes = await file.readAsBytes();
      if (!mounted) return;
      setState(() {
        _media.add(_PickedMedia(name: file.name, bytes: bytes));
      });
      await _sendMessage();
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    }
  }

  Future<void> _pickFiles() async {
    try {
      final files = await openFiles();
      for (final f in files) {
        final bytes = await f.readAsBytes();
        final name = f.name.isNotEmpty ? f.name : 'file';
        _media.add(_PickedMedia(name: name, bytes: bytes));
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
                try {
                  final resp = await api.searchUsers(
                    query: query,
                    source: 'all',
                    consistency: 'best',
                    limit: 6,
                  );
                  final rawItems = resp['items'];
                  final list = <ActorProfile>[];
                  if (rawItems is List) {
                    for (final it in rawItems) {
                      if (it is! Map) continue;
                      final profile =
                          ActorProfile.tryParse(it.cast<String, dynamic>());
                      if (profile != null) list.add(profile);
                    }
                  }
                  if (context.mounted) setState(() => suggestions = list);
                } catch (_) {
                  if (context.mounted) setState(() => suggestions = const []);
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
                                subtitle: Text(profile.id,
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
                                        child: Text(context.l10n.chatRoleAdmin),
                                      ),
                                      PopupMenuItem(
                                        value: 'member',
                                        child:
                                            Text(context.l10n.chatRoleMember),
                                      ),
                                    ],
                                    child: const Padding(
                                      padding:
                                          EdgeInsets.symmetric(horizontal: 4),
                                      child: Icon(Icons.more_vert, size: 18),
                                    ),
                                  ),
                                if (!isOwner)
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
              setState(
                  () => _media.add(_PickedMedia(name: name, bytes: bytes)));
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
      await CoreApi(config: cfg)
          .editChatMessage(messageId: message.messageId, text: result.trim());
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
    if (mounted) {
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
        title: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: (!widget.isGroup && _recipients.isNotEmpty)
              ? () => _openProfile(_recipients.first)
              : null,
          child: Row(
            children: [
              if (_recipients.length == 1) ...[
                StatusAvatar(
                  imageUrl: _profiles[_recipients.first]?.iconUrl ?? '',
                  size: 34,
                  showStatus: true,
                  statusKey: _profiles[_recipients.first]?.statusKey ??
                      _recipients.first,
                ),
                const SizedBox(width: 10),
              ],
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(_title, maxLines: 1, overflow: TextOverflow.ellipsis),
                    Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        if (!widget.isGroup && _recipients.length == 1)
                          ValueListenableBuilder<Map<String, PresenceStatus>>(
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
                                  Text(
                                    _presenceLabel(context, status),
                                    style: Theme.of(context)
                                        .textTheme
                                        .labelSmall
                                        ?.copyWith(
                                          color: Theme.of(context)
                                              .colorScheme
                                              .onSurfaceVariant,
                                        ),
                                  ),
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
                            color:
                                Theme.of(context).colorScheme.onSurfaceVariant),
                        const SizedBox(width: 3),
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
                  value: 'search', child: Text(context.l10n.chatSearchTooltip)),
              PopupMenuItem(
                  value: 'refresh', child: Text(context.l10n.chatRefresh)),
              PopupMenuItem(
                  value: 'members', child: Text(context.l10n.chatMembers)),
              if (!widget.isGroup && _recipients.length == 1)
                PopupMenuItem(
                    value: 'verify', child: Text(context.l10n.verifyTitle)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'rename', child: Text(context.l10n.chatRename)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'invite', child: Text(context.l10n.chatInviteLink)),
              if (_canPin && _pin != null)
                PopupMenuItem(
                    value: 'unpin', child: Text(context.l10n.chatUnpinMessage)),
              if (widget.isGroup)
                PopupMenuItem(
                    value: 'leave', child: Text(context.l10n.chatLeaveGroup)),
              if (widget.isGroup && _myRole == 'owner')
                PopupMenuItem(
                    value: 'delete_group',
                    child: Text(context.l10n.chatDeleteGroup)),
              if (!widget.isGroup)
                PopupMenuItem(
                    value: 'delete',
                    child: Text(context.l10n.chatDeleteThread)),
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
          if (_typingActors.isNotEmpty)
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 4, 16, 4),
              child: Align(
                alignment: Alignment.centerLeft,
                child: Text(
                  _typingLabel(context),
                  style: TextStyle(
                      color: Theme.of(context)
                          .colorScheme
                          .onSurface
                          .withAlpha(150),
                      fontSize: 12),
                ),
              ),
            ),
          SafeArea(top: false, child: _buildComposer()),
        ],
      ),
    );
  }

  String _typingLabel(BuildContext context) {
    final names = _typingActors.keys.toList();
    if (names.isEmpty) return '';
    if (names.length == 1) {
      return context.l10n.chatTyping(names.first);
    }
    if (names.length == 2) {
      return context.l10n.chatTypingMany('${names[0]} & ${names[1]}');
    }
    return context.l10n.chatTypingMany('${names[0]} +${names.length - 1}');
  }

  Widget _buildMessages() {
    if (_loading && _messages.isEmpty) {
      return const Center(child: CircularProgressIndicator());
    }
    if (_error != null && _messages.isEmpty) {
      return Padding(
        padding: const EdgeInsets.all(16),
        child: NetworkErrorCard(
          message: _error,
          onRetry: () => _loadMessages(reset: true),
        ),
      );
    }
    if (_messages.isEmpty) {
      return Center(child: Text(context.l10n.chatEmpty));
    }
    final selfActor = _selfActor();
    final query = _searchQuery.trim().toLowerCase();
    final visible = query.isEmpty
        ? _messages
        : (_searchResults.isNotEmpty
            ? _searchResults
            : _messages
                .where((m) => _messageText(m).toLowerCase().contains(query))
                .toList(growable: false));
    if (visible.isEmpty && query.isNotEmpty && !_searching) {
      return Center(child: Text(context.l10n.chatSearchNoResults));
    }
    final seenCutoffMs = _seenCutoffMs(selfActor);
    return ListView.builder(
      reverse: true,
      itemCount: visible.length + (_next != null && query.isEmpty ? 1 : 0),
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
        final payload = message.payload;
        if (payload?.op == 'react') {
          return const SizedBox.shrink();
        }
        final isSelf = message.senderActor == selfActor;
        final text = _messageText(message);
        if (payload?.op == 'system') {
          return _systemNotice(context, payload!, message, isSelf);
        }
        final attachments = payload?.attachments ?? const [];
        final replyId = payload?.replyTo;
        final replyMsg = (replyId != null && replyId.isNotEmpty)
            ? _findMessageById(replyId)
            : null;
        final when = DateTime.fromMillisecondsSinceEpoch(message.createdAtMs);
        final summary = isSelf ? _statusMap[message.messageId] : null;
        final allSeen = (summary != null && summary.seen >= _seenTarget) ||
            (isSelf && message.createdAtMs <= seenCutoffMs);
        final align =
            isSelf ? CrossAxisAlignment.end : CrossAxisAlignment.start;
        final radius = BorderRadius.only(
          topLeft: const Radius.circular(18),
          topRight: const Radius.circular(18),
          bottomLeft: Radius.circular(isSelf ? 18 : 4),
          bottomRight: Radius.circular(isSelf ? 4 : 18),
        );
        final senderProfile = _profiles[message.senderActor];
        final senderUsername =
            senderProfile?.preferredUsername.isNotEmpty == true
                ? senderProfile!.preferredUsername
                : _usernameFromActor(message.senderActor);
        final senderName = senderProfile?.displayName.isNotEmpty == true
            ? senderProfile!.displayName
            : senderUsername;
        final showSender = !isSelf && _recipients.length > 1;
        final timeColor = isSelf
            ? Colors.white.withAlpha(190)
            : Theme.of(context).colorScheme.onSurfaceVariant;
        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          child: Row(
            mainAxisAlignment:
                isSelf ? MainAxisAlignment.end : MainAxisAlignment.start,
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              if (!isSelf) ...[
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () => _openProfile(message.senderActor),
                  child: StatusAvatar(
                    imageUrl: senderProfile?.iconUrl ?? '',
                    size: 30,
                    showStatus: true,
                    statusKey: senderProfile?.statusKey ?? message.senderActor,
                  ),
                ),
                const SizedBox(width: 6),
              ],
              Flexible(
                child: Column(
                  crossAxisAlignment: align,
                  children: [
                    if (showSender)
                      Padding(
                        padding: const EdgeInsets.only(left: 4, bottom: 3),
                        child: GestureDetector(
                          behavior: HitTestBehavior.opaque,
                          onTap: () => _openProfile(message.senderActor),
                          child: Text(
                            senderName,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 11.5,
                              fontWeight: FontWeight.w700,
                              color: Theme.of(context).colorScheme.primary,
                            ),
                          ),
                        ),
                      ),
                    GestureDetector(
                      onLongPress: () async {
                        await showAppSheet<void>(
                          context: context,
                          builder: (context) => SafeArea(
                            child: Wrap(
                              children: [
                                ListTile(
                                  leading:
                                      const Icon(Icons.emoji_emotions_outlined),
                                  title: Text(context.l10n.chatReact),
                                  onTap: () async {
                                    Navigator.of(context).pop();
                                    await _openReactionPicker(message);
                                  },
                                ),
                                ListTile(
                                  leading: const Icon(Icons.reply),
                                  title: Text(context.l10n.chatReply),
                                  onTap: () {
                                    Navigator.of(context).pop();
                                    setState(() => _replyTo = message);
                                  },
                                ),
                                ListTile(
                                  leading: const Icon(Icons.forward_rounded),
                                  title: Text(context.l10n.chatForward),
                                  onTap: () async {
                                    Navigator.of(context).pop();
                                    await _forwardMessage(message);
                                  },
                                ),
                                if (_canPin)
                                  ListTile(
                                    leading: Icon(
                                      _pin?['message_id'] == message.messageId
                                          ? Icons.push_pin
                                          : Icons.push_pin_outlined,
                                    ),
                                    title: Text(
                                      _pin?['message_id'] == message.messageId
                                          ? context.l10n.chatUnpinMessage
                                          : context.l10n.chatPinMessage,
                                    ),
                                    onTap: () async {
                                      Navigator.of(context).pop();
                                      await _togglePin(message);
                                    },
                                  ),
                                if (isSelf)
                                  ListTile(
                                    leading: const Icon(Icons.edit),
                                    title: Text(context.l10n.chatEdit),
                                    onTap: () async {
                                      Navigator.of(context).pop();
                                      await _editMessage(message);
                                    },
                                  ),
                                if (isSelf)
                                  ListTile(
                                    leading: const Icon(Icons.delete),
                                    title: Text(context.l10n.chatDelete),
                                    onTap: () async {
                                      Navigator.of(context).pop();
                                      await _deleteMessage(message);
                                    },
                                  ),
                              ],
                            ),
                          ),
                        );
                      },
                      child: Container(
                        decoration: BoxDecoration(
                          gradient: isSelf
                              ? const LinearGradient(
                                  begin: Alignment.topLeft,
                                  end: Alignment.bottomRight,
                                  colors: [
                                    Color(0xFF6D5DF5),
                                    Color(0xFF4C7BF4)
                                  ],
                                )
                              : null,
                          color: isSelf
                              ? null
                              : Theme.of(context)
                                  .colorScheme
                                  .surfaceContainerHighest,
                          borderRadius: radius,
                          boxShadow: [
                            BoxShadow(
                              color: Colors.black.withAlpha(isSelf ? 40 : 18),
                              blurRadius: 12,
                              offset: const Offset(0, 4),
                            ),
                          ],
                        ),
                        padding: const EdgeInsets.symmetric(
                            horizontal: 12, vertical: 8),
                        child: Column(
                          crossAxisAlignment: align,
                          children: [
                            if (replyId != null && replyId.isNotEmpty)
                              Container(
                                margin: const EdgeInsets.only(bottom: 6),
                                padding: const EdgeInsets.symmetric(
                                    horizontal: 8, vertical: 4),
                                decoration: BoxDecoration(
                                  color: isSelf
                                      ? Colors.white.withAlpha(30)
                                      : Theme.of(context)
                                          .colorScheme
                                          .surfaceContainerHighest,
                                  borderRadius: BorderRadius.circular(8),
                                ),
                                child: Text(
                                  replyMsg == null
                                      ? context.l10n.chatReplyUnknown
                                      : _replyPreview(replyMsg),
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context).textTheme.labelSmall,
                                ),
                              ),
                            Text(
                              text,
                              style: TextStyle(
                                color: isSelf ? Colors.white : null,
                                height: 1.35,
                              ),
                            ),
                            if (attachments.isNotEmpty) ...[
                              const SizedBox(height: 8),
                              _buildAttachments(attachments, isSelf: isSelf),
                            ],
                            const SizedBox(height: 4),
                            Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                Text(
                                  formatTimeAgo(context, when),
                                  style:
                                      TextStyle(fontSize: 10, color: timeColor),
                                ),
                                if (message.editedAtMs != null &&
                                    !message.deleted) ...[
                                  const SizedBox(width: 4),
                                  Text(
                                    context.l10n.chatEdited,
                                    style: TextStyle(
                                        fontSize: 10,
                                        fontStyle: FontStyle.italic,
                                        color: timeColor),
                                  ),
                                ],
                                if (isSelf) ...[
                                  const SizedBox(width: 5),
                                  Tooltip(
                                    message: summary == null
                                        ? context.l10n.chatStatusPending
                                        : allSeen
                                            ? context.l10n.chatStatusSeenAll
                                            : summary.tooltip(context),
                                    child: _DeliveryCheck(
                                      summary: summary,
                                      allSeen: allSeen,
                                      color: timeColor,
                                    ),
                                  ),
                                ],
                              ],
                            ),
                          ],
                        ),
                      ),
                    ),
                    _buildReactionRow(message, isSelf),
                  ],
                ),
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildReactionRow(ChatMessageItem message, bool isSelf) {
    final items = _reactions[message.messageId] ?? const [];
    if (items.isEmpty && message.deleted) return const SizedBox.shrink();
    final bg = Theme.of(context).colorScheme.surfaceContainerHighest;
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Wrap(
        spacing: 6,
        runSpacing: 6,
        alignment: isSelf ? WrapAlignment.end : WrapAlignment.start,
        children: [
          for (final r in items)
            InkWell(
              onTap: () => _sendReaction(message, r.reaction, remove: r.me),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: r.me
                      ? Theme.of(context).colorScheme.primary.withAlpha(30)
                      : bg,
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(
                    color: r.me
                        ? Theme.of(context).colorScheme.primary
                        : Colors.transparent,
                    width: 1,
                  ),
                ),
                child: Text('${r.reaction} ${r.count}'),
              ),
            ),
          if (!message.deleted)
            InkWell(
              onTap: () => _openReactionPicker(message),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: bg,
                  borderRadius: BorderRadius.circular(12),
                ),
                child: const Icon(Icons.add_reaction_outlined, size: 16),
              ),
            ),
        ],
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
          if (_replyTo != null)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Row(
                children: [
                  Expanded(
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 10, vertical: 6),
                      decoration: BoxDecoration(
                        color: Theme.of(context)
                            .colorScheme
                            .surfaceContainerHighest,
                        borderRadius: BorderRadius.circular(12),
                      ),
                      child: Text(
                        _replyPreview(_replyTo!),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: context.l10n.chatReplyClear,
                    onPressed:
                        _sending ? null : () => setState(() => _replyTo = null),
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
                      onDeleted: _sending
                          ? null
                          : () => setState(() => _media.removeAt(i)),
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
                  onPressed: _sending ? null : _openAttachMenu,
                  icon: const Icon(Icons.add_circle_outline_rounded, size: 22),
                ),
                Expanded(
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
                      contentPadding: const EdgeInsets.symmetric(vertical: 10),
                    ),
                    onSubmitted: (_) => _sendMessage(),
                  ),
                ),
                IconButton(
                  tooltip: context.l10n.composeEmojiButton,
                  visualDensity: VisualDensity.compact,
                  onPressed: _sending ? null : _insertEmoji,
                  icon: const Icon(Icons.emoji_emotions_outlined, size: 20),
                ),
                const SizedBox(width: 4),
                _ChatSendButton(
                  sending: _sending,
                  onPressed: _sending ? null : _sendMessage,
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
        await _recordNote(false);
      case 'video':
        await _recordNote(true);
      case 'gif':
        await _openGifPicker();
      default:
        await _pickFiles();
    }
  }

  Widget _systemNotice(BuildContext context, ChatPayload payload,
      ChatMessageItem message, bool isSelf) {
    final label = switch (payload.action) {
      'create_group' => context.l10n.chatGroupCreated,
      'rename' => context.l10n.chatGroupRenamed,
      'add_member' => context.l10n.chatMemberAdded,
      'remove_member' => context.l10n.chatMemberRemoved,
      'leave' => context.l10n.chatMemberLeft,
      'delete_thread' => context.l10n.chatThreadDeleted,
      _ => payload.text?.trim() ?? '',
    };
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
      final length = _composerCtrl.text.length;
      _composerCtrl.selection = TextSelection.collapsed(offset: length);
    });
  }

  KeyEventResult _handleComposerKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key != LogicalKeyboardKey.enter &&
        key != LogicalKeyboardKey.numpadEnter) {
      return KeyEventResult.ignored;
    }
    if (HardwareKeyboard.instance.isAltPressed) {
      _insertNewline();
      return KeyEventResult.handled;
    }
    unawaited(_sendMessage());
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
    final payload = message.payload;
    if (payload == null) return message.bodyJson;
    final text = payload.text?.trim();
    if (text != null && text.isNotEmpty) return text;
    if (payload.attachments?.isNotEmpty ?? false) {
      return context.l10n.chatReplyAttachment;
    }
    return context.l10n.chatMessageEmpty;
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
    final media = attachments
        .where((a) =>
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
            child: _ChatAudioTile(
              key: ValueKey(_attachmentUrl(a)),
              url: _attachmentUrl(a),
              isSelf: isSelf,
            ),
          ),
        if (media.isNotEmpty)
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final a in media)
                SizedBox(
                  width: 180,
                  height: 120,
                  child: InlineMediaTile(
                    url: _attachmentUrl(a),
                    mediaType: _effectiveMediaType(a),
                    name: a.name,
                    cacheWidth: 320,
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
      MaterialPageRoute(
        builder: (_) => MediaViewerScreen(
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

class _ChatSendButton extends StatelessWidget {
  const _ChatSendButton({required this.sending, required this.onPressed});

  final bool sending;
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
                boxShadow: [
                  BoxShadow(
                    color: Color(0x667C6CF6),
                    blurRadius: 12,
                    offset: Offset(0, 4),
                  ),
                ],
              ),
              child: sending
                  ? const Padding(
                      padding: EdgeInsets.all(10),
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: Colors.white,
                      ),
                    )
                  : const Icon(Icons.send_rounded,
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
    final icon = summary?.icon ?? Icons.schedule;
    final seenColor = allSeen ? const Color(0xFF67E8F9) : color;
    return Stack(
      clipBehavior: Clip.none,
      children: [
        Icon(icon, size: 15, color: seenColor),
        if (allSeen)
          Positioned(
            right: -4,
            top: -4,
            child: Container(
              width: 8,
              height: 8,
              decoration: const BoxDecoration(
                color: Color(0xFF67E8F9),
                shape: BoxShape.circle,
              ),
              child: const Icon(
                Icons.add,
                size: 6,
                color: Color(0xFF06121A),
              ),
            ),
          ),
      ],
    );
  }
}

class _PickedMedia {
  _PickedMedia({required this.name, required this.bytes});

  final String name;
  final Uint8List bytes;
  Map<String, dynamic>? uploaded;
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
      queued == other.queued;

  void add(String status) {
    final s = status.toLowerCase();
    if (s == 'seen') {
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

/// Voice note bubble: play/pause, progress and duration for audio attachments.
class _ChatAudioTile extends StatefulWidget {
  const _ChatAudioTile({super.key, required this.url, this.isSelf = false});

  final String url;
  final bool isSelf;

  @override
  State<_ChatAudioTile> createState() => _ChatAudioTileState();
}

class _ChatAudioTileState extends State<_ChatAudioTile> {
  final AudioPlayer _player = AudioPlayer();
  Duration _duration = Duration.zero;
  Duration _position = Duration.zero;
  bool _playing = false;
  bool _loading = false;
  bool _failed = false;
  bool _completed = false;
  Future<void>? _preparation;

  @override
  void initState() {
    super.initState();
    _player.onDurationChanged.listen((d) {
      if (mounted) setState(() => _duration = d);
    });
    _player.onPositionChanged.listen((p) {
      if (mounted) setState(() => _position = p);
    });
    _player.onPlayerStateChanged.listen((state) {
      if (!mounted) return;
      setState(() => _playing = state == PlayerState.playing);
    });
    _player.onPlayerComplete.listen((_) {
      if (!mounted) return;
      setState(() {
        _playing = false;
        _position = Duration.zero;
        _completed = true;
      });
    });
    // Keep preparation serialized with play/retry; a failed preload must not
    // permanently remove the recipient's play button.
    _preparation = _prepare();
  }

  @override
  void dispose() {
    _player.dispose();
    super.dispose();
  }

  Future<void> _prepare() async {
    try {
      await _player.setReleaseMode(ReleaseMode.stop);
      await _player.setSourceUrl(widget.url);
      final duration = await _player.getDuration();
      if (mounted) {
        setState(() {
          _failed = false;
          if (duration != null && duration > Duration.zero) {
            _duration = duration;
          }
        });
      }
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  Future<void> _toggle() async {
    if (_loading) return;
    setState(() => _loading = true);
    try {
      await _preparation;
      if (!mounted) return;
      if (_failed) {
        _preparation = _prepare();
        await _preparation;
        if (!mounted || _failed) return;
      }
      if (_playing) {
        await _player.pause();
        return;
      }
      if (_completed || (_duration > Duration.zero && _position >= _duration)) {
        await _player.seek(Duration.zero);
        _completed = false;
      }
      await _player.resume();
    } catch (_) {
      if (!mounted) return;
      setState(() {
        _loading = false;
        _failed = true;
      });
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  String _label(Duration d) {
    final total = d.inSeconds;
    final m = (total ~/ 60).toString().padLeft(2, '0');
    final s = (total % 60).toString().padLeft(2, '0');
    return '$m:$s';
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final fg = widget.isSelf ? Colors.white : scheme.onSurface;
    final track =
        widget.isSelf ? Colors.white.withAlpha(70) : scheme.outlineVariant;
    final total = _duration.inMilliseconds;
    final progress =
        total <= 0 ? 0.0 : (_position.inMilliseconds / total).clamp(0.0, 1.0);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: widget.isSelf
            ? Colors.white.withAlpha(28)
            : scheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(14),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            width: 40,
            height: 40,
            child: IconButton(
              padding: EdgeInsets.zero,
              tooltip:
                  _failed ? context.l10n.retry : (_playing ? 'Pause' : 'Play'),
              onPressed: _loading ? null : _toggle,
              icon: _loading
                  ? SizedBox(
                      width: 18,
                      height: 18,
                      child: CircularProgressIndicator(
                        strokeWidth: 2,
                        color: fg,
                      ),
                    )
                  : Icon(
                      _playing ? Icons.pause_rounded : Icons.play_arrow_rounded,
                      color: fg,
                      size: 26,
                    ),
            ),
          ),
          const SizedBox(width: 4),
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              SizedBox(
                width: 150,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(4),
                  child: LinearProgressIndicator(
                    value: progress,
                    minHeight: 4,
                    backgroundColor: track,
                    color: fg,
                  ),
                ),
              ),
              const SizedBox(height: 4),
              Text(
                _duration == Duration.zero
                    ? 'Audio'
                    : '${_label(_position)} / ${_label(_duration)}',
                style: TextStyle(fontSize: 10, color: fg.withAlpha(190)),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
