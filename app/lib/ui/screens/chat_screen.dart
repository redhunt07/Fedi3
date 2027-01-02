/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import '../utils/chat_notice.dart';
import '../utils/chat_preview.dart';
import '../utils/app_sheet.dart';
import 'dart:async';
import 'dart:math' as math;
import '../utils/visible_polling.dart';
import '../../services/app_activity.dart';

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/chat_link.dart';
import '../../model/chat_models.dart';
import '../../model/core_config.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../state/chat_typing.dart';
import '../../state/emoji_store.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/chat/swipe_action.dart';
import '../widgets/chat/typing_line.dart';
import '../widgets/custom_emoji_text.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/skeleton.dart';
import '../widgets/network_error_card.dart';
import '../theme/ui_tokens.dart';
import '../utils/chat_actions.dart';
import '../utils/chat_media_url.dart';
import '../utils/reselect.dart';
import '../utils/time_ago.dart';
import 'chat_search_screen.dart';
import 'chat_thread_screen.dart';
import 'group_info_screen.dart';
import 'new_chat_screen.dart';
import 'profile_screen.dart';

class ChatScreen extends StatefulWidget {
  const ChatScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<ChatScreen> createState() => _ChatScreenState();
}

class _ChatScreenState extends State<ChatScreen>
    with VisiblePolling, ReselectAware {
  /// Wide windows show the conversation next to the list instead of pushing
  /// a new page (see [build]).
  static const double _twoPaneMinWidth = 760;
  static const double _listPaneWidth = 360;
  bool _twoPane = false;
  double _paneWidth = 0;
  String? _selectedThreadId;
  String _selectedTitle = '';
  bool _selectedIsGroup = false;

  final ScrollController _scroll = ScrollController();

  @override
  void onReselect() => scrollToStart(_scroll);

  @override
  void onVisibleAgain() {
    _loadThreads(reset: true);
  }

  bool _loading = false;
  Timer? _poll;
  StreamSubscription<bool>? _activity;
  String? _error;
  String? _next;
  List<ChatThreadItem> _threads = const [];
  final Map<String, ActorProfile> _peerProfiles = {};
  final ChatTyping _typing = ChatTyping();

  /// Custom emoji seen across the app, for messages that carry none.
  Map<String, String> _customEmoji = const {};
  final Set<String> _peerProfilesInFlight = <String>{};
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  Timer? _loadRetry;

  /// Something changed while the list was being read.
  bool _loadAgain = false;
  CoreConfig? _streamConfig;
  late bool _lastRunning;
  late final VoidCallback _appStateListener;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance
        .addPostFrameCallback((_) => _loadThreads(reset: true));
    _markSeen();
    unawaited(_loadCustomEmoji());
    _poll = visiblePeriodic(
        const Duration(seconds: 20), () => _loadThreads(reset: true));
    _activity = AppActivity.changes.listen((foreground) {
      if (foreground && mounted) _loadThreads(reset: true);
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
        if (mounted && _threads.isEmpty) {
          _loadThreads(reset: true);
        }
      }
      _lastRunning = running;
    };
    widget.appState.addListener(_appStateListener);
    if (widget.appState.isRunning) {
      _startStream();
    }
  }

  @override
  void dispose() {
    _scroll.dispose();
    _typing.dispose();
    _poll?.cancel();
    _activity?.cancel();
    _streamSub?.cancel();
    _streamDebounce?.cancel();
    _streamRetry?.cancel();
    _loadRetry?.cancel();
    widget.appState.removeListener(_appStateListener);
    super.dispose();
  }

  Future<void> _loadCustomEmoji() async {
    final map = await EmojiStore.read();
    if (!mounted || map.isEmpty) return;
    setState(() => _customEmoji = map);
  }

  Future<void> _markSeen() async {
    final now = DateTime.now().millisecondsSinceEpoch;
    await widget.appState
        .updatePrefs((current) => current.copyWith(lastChatSeenMs: now));
    widget.appState.clearUnreadChats();
  }

  void _startStream() {
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    if (identical(_streamConfig, cfg) && _streamSub != null) return;
    _streamConfig = cfg;
    _streamSub?.cancel();
    _streamSub = CoreEventStream(config: cfg)
        .stream(
            kind: 'chat',
            // What came while nothing was connected is not told again.
            onOpen: () => _loadThreads(reset: true))
        .listen((ev) {
      if (!mounted) return;
      if (ev.kind != 'chat') return;
      final ty = ev.activityType ?? '';
      if (_typing.handle(ev.activityId, ty)) {
        unawaited(_nameWriters(ev.activityId!));
        return;
      }
      _streamDebounce?.cancel();
      _streamDebounce = Timer(const Duration(milliseconds: 400), () {
        if (!mounted) return;
        _loadThreads(reset: true);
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

  Future<void> _loadThreads({required bool reset}) async {
    if (!mounted) return;
    if (_loading) {
      _loadAgain |= reset;
      return;
    }
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    setState(() {
      _loading = true;
      _error = null;
      if (reset) _next = null;
    });
    try {
      final api = CoreApi(config: cfg);
      final resp =
          await api.fetchChatThreads(cursor: reset ? null : _next, limit: 50);
      final items = reset ? <ChatThreadItem>[] : List.of(_threads);
      final raw = resp['items'];
      if (raw is List) {
        for (final it in raw) {
          if (it is! Map) continue;
          items.add(ChatThreadItem.fromJson(it.cast<String, dynamic>()));
        }
      }
      final next = resp['next'];
      if (mounted) {
        setState(() {
          _threads = items;
          _next = next is String && next.trim().isNotEmpty ? next : null;
        });
        _updateUnreadCounts(items);
        unawaited(_resolvePeerProfiles(items));
      }
    } catch (e) {
      final msg = e.toString();
      if (mounted) setState(() => _error = msg);
      _scheduleRetryIfOffline(msg);
    } finally {
      if (mounted) {
        setState(() => _loading = false);
        if (_loadAgain) {
          _loadAgain = false;
          unawaited(_loadThreads(reset: true));
        }
      }
    }
  }

  /// Resolves the peer actor of every direct thread so the list can show the
  /// interlocutor's real avatar and nickname instead of the bare @handle.
  Future<void> _resolvePeerProfiles(List<ChatThreadItem> items) async {
    final targets = <String>{};
    for (final thread in items) {
      // In a group the list names who wrote last.
      final actor = thread.kind == 'dm'
          ? _peerActorForThread(thread)
          : thread.lastMessageSender;
      if (actor == _selfActor) continue;
      if (actor.isEmpty || _peerProfiles.containsKey(actor)) continue;
      if (_peerProfilesInFlight.contains(actor)) continue;
      targets.add(actor);
      if (targets.length >= 40) break;
    }
    if (targets.isEmpty) return;
    _peerProfilesInFlight.addAll(targets);
    try {
      final entries = await Future.wait(targets.map((actor) async {
        try {
          return MapEntry(
              actor, await ActorRepository.instance.getActor(actor));
        } catch (_) {
          return MapEntry<String, ActorProfile?>(actor, null);
        }
      }));
      if (!mounted) return;
      final found = <String, ActorProfile>{
        for (final entry in entries)
          if (entry.value != null) entry.key: entry.value!,
      };
      if (found.isEmpty) return;
      setState(() => _peerProfiles.addAll(found));
    } finally {
      _peerProfilesInFlight.removeAll(targets);
    }
  }

  /// Looks up the names of the people that write in a group. A direct chat is
  /// already called like the other person.
  Future<void> _nameWriters(String threadId) async {
    final thread = _threads.where((t) => t.threadId == threadId).firstOrNull;
    if (thread == null || thread.kind == 'dm') return;
    for (final actor in _typing.of(threadId)) {
      if (_peerProfiles.containsKey(actor)) continue;
      if (!_peerProfilesInFlight.add(actor)) continue;
      try {
        final profile = await ActorRepository.instance.getActor(actor);
        if (!mounted) return;
        if (profile != null) setState(() => _peerProfiles[actor] = profile);
      } catch (_) {
        // The user name is shown instead.
      } finally {
        _peerProfilesInFlight.remove(actor);
      }
    }
  }

  String _writerName(String actor) {
    final name = _peerProfiles[actor]?.displayName.trim() ?? '';
    if (name.isNotEmpty) return name;
    return Uri.tryParse(actor)
            ?.pathSegments
            .where((part) => part.isNotEmpty)
            .lastOrNull ??
        actor;
  }

  /// Best-effort actor URL for a direct thread. Older cores only return the
  /// peer username, so fall back to the local actor URL in that case.
  String _peerActorForThread(ChatThreadItem thread) {
    if (thread.peerActors.isNotEmpty) return thread.peerActors.first.trim();
    if (thread.peerUsernames.isEmpty) return '';
    final username =
        thread.peerUsernames.first.trim().replaceFirst(RegExp(r'^@+'), '');
    if (username.isEmpty) return '';
    final cfg = widget.appState.config;
    final base = cfg?.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '') ?? '';
    if (base.isEmpty) return '';
    return '$base/users/${Uri.encodeComponent(username)}';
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
      _loadThreads(reset: true);
    });
  }

  String get _selfActor {
    final cfg = widget.appState.config;
    if (cfg == null) return '';
    return '${cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';
  }

  void _updateUnreadCounts(List<ChatThreadItem> items) {
    final muted = widget.appState.prefs.mutedChats;
    final unread =
        items.where((t) => _isUnread(t) && !muted.contains(t.threadId)).length;
    widget.appState.setUnreadChats(unread);
  }

  bool _isUnread(ChatThreadItem thread) {
    final prefs = widget.appState.prefs;
    return prefs.unreadChatMarks.contains(thread.threadId) ||
        thread.isUnread(prefs.threadSeenMs(thread.threadId), _selfActor);
  }

  /// In a group the last message says who wrote it.
  String _preview(ChatThreadItem thread) {
    final l = context.l10n;
    final text = chatThreadPreview(l, thread) ?? l.chatNoMessages;
    final sender = thread.lastMessageSender;
    if (thread.kind != 'group' ||
        sender.isEmpty ||
        thread.lastMessageDeleted ||
        chatSystemNotice(l, thread.lastMessageAction) != null) {
      return text;
    }
    final name = sender == _selfActor ? l.chatPreviewYou : _writerName(sender);
    return l.chatPreviewBy(name, text);
  }

  Future<void> _openNewChatDialog() async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => NewChatScreen(appState: widget.appState),
      ),
    );
    if (mounted) await _loadThreads(reset: true);
  }

  Future<void> _openJoinDialog() async {
    final clip = await Clipboard.getData(Clipboard.kTextPlain);
    // Only a link is worth proposing.
    final pasted = clip?.text?.trim() ?? '';
    final controller = TextEditingController(
        text: ChatLink.tryParse(pasted) == null ? '' : pasted);
    if (!mounted) {
      controller.dispose();
      return;
    }
    final raw = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.l10n.chatJoinTitle),
        content: TextField(
          controller: controller,
          autofocus: true,
          decoration: InputDecoration(
            hintText: context.l10n.chatJoinHint,
            border: OutlineInputBorder(
              borderRadius: BorderRadius.circular(UiTokens.radiusInput),
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(controller.text),
            child: Text(context.l10n.chatJoinAction),
          ),
        ],
      ),
    );
    controller.dispose();
    if (raw == null || raw.trim().isEmpty || !mounted) return;
    final link = ChatLink.tryParse(raw);
    if (link == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.chatJoinInvalid)),
      );
      return;
    }
    if (!await joinGroup(context, widget.appState, link) || !mounted) return;
    final known =
        _threads.where((t) => t.threadId == link.threadId).firstOrNull;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => ChatThreadScreen(
          appState: widget.appState,
          threadId: link.threadId,
          title: known?.title ?? context.l10n.chatGroup,
          isGroup: true,
        ),
      ),
    );
    if (mounted) await _loadThreads(reset: true);
  }

  @override
  Widget build(BuildContext context) {
    final title = context.l10n.chatTitle;
    return Scaffold(
      appBar: AppBar(
        title: Text(title),
        actions: [
          IconButton(
            tooltip: context.l10n.chatSearchAllTitle,
            onPressed: () => Navigator.of(context).push(
              MaterialPageRoute<void>(
                builder: (context) =>
                    ChatSearchScreen(appState: widget.appState),
              ),
            ),
            icon: const Icon(Icons.search_rounded),
          ),
          if (MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint)
            IconButton(
              tooltip: context.l10n.chatNewTooltip,
              onPressed: _openNewChatDialog,
              icon: const Icon(Icons.add_comment_outlined),
            ),
          IconButton(
            tooltip: context.l10n.chatJoinTitle,
            onPressed: _openJoinDialog,
            icon: const Icon(Icons.group_add_outlined),
          ),
          // A phone pulls the list down.
          if (MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint)
            IconButton(
              tooltip: context.l10n.chatRefresh,
              onPressed: _loading ? null : () => _loadThreads(reset: true),
              icon: const Icon(Icons.refresh_rounded),
            ),
        ],
      ),
      floatingActionButton:
          MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint
              ? null
              : FloatingActionButton(
                  tooltip: context.l10n.chatNewTooltip,
                  onPressed: _openNewChatDialog,
                  child: const Icon(Icons.add_comment),
                ),
      body: LayoutBuilder(
        builder: (context, constraints) {
          _twoPane = constraints.maxWidth >= _twoPaneMinWidth;
          _paneWidth = _twoPane ? _listPaneWidth : constraints.maxWidth;
          final list = RefreshIndicator(
            onRefresh: () async {
              await _loadThreads(reset: true);
              await _markSeen();
            },
            child: _buildBody(),
          );
          if (!_twoPane) return list;
          final selected = _selectedThreadId;
          final scheme = Theme.of(context).colorScheme;
          return Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              SizedBox(width: _listPaneWidth, child: list),
              VerticalDivider(width: 1, color: scheme.outlineVariant),
              Expanded(
                child: selected == null
                    ? Center(
                        child: EmptyState(
                          icon: Icons.forum_outlined,
                          title: context.l10n.chatTitle,
                          message: context.l10n.chatSelectThreadHint,
                        ),
                      )
                    : ChatThreadScreen(
                        key: ValueKey('embedded-$selected'),
                        appState: widget.appState,
                        threadId: selected,
                        title: _selectedTitle,
                        isGroup: _selectedIsGroup,
                        onClosed: () async {
                          if (!mounted) return;
                          setState(() => _selectedThreadId = null);
                          await _loadThreads(reset: true);
                        },
                      ),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _buildBody() {
    if (_loading && _threads.isEmpty) {
      return SingleChildScrollView(
        physics: const NeverScrollableScrollPhysics(),
        child: Skeleton.rows(),
      );
    }
    if (_error != null && _threads.isEmpty) {
      return Padding(
        padding: const EdgeInsets.all(16),
        child: NetworkErrorCard(
          message: _error,
          onRetry: () => _loadThreads(reset: true),
        ),
      );
    }
    if (_threads.isEmpty) {
      return ListView(children: [
        const SizedBox(height: 120),
        EmptyState(
          icon: Icons.forum_outlined,
          title: context.l10n.chatThreadsEmpty,
          message: context.l10n.chatEmptyHint,
        )
      ]);
    }
    final pinnedIds = widget.appState.prefs.pinnedChatThreads.toSet();
    final pinned = <ChatThreadItem>[];
    final rest = <ChatThreadItem>[];
    for (final t in _threads) {
      if (pinnedIds.contains(t.threadId)) {
        pinned.add(t);
      } else {
        rest.add(t);
      }
    }
    final all = [...pinned, ...rest];
    // Centre the list in its own pane (not the window) on wide layouts.
    final hPad = math.max(4.0, (_paneWidth - UiTokens.contentMaxWidth) / 2);
    return ListView.builder(
      controller: _scroll,
      padding: EdgeInsets.fromLTRB(hPad, 8, hPad, 96),
      itemCount: all.length + (_next != null ? 1 : 0),
      itemBuilder: (context, index) {
        if (index >= all.length) {
          return Padding(
            padding: const EdgeInsets.only(top: 12),
            child: Center(
              child: OutlinedButton(
                onPressed: _loading ? null : () => _loadThreads(reset: false),
                child: Text(context.l10n.listLoadMore),
              ),
            ),
          );
        }
        final thread = all[index];
        final peer = thread.peerUsernames.isNotEmpty
            ? thread.peerUsernames.first.trim().replaceFirst(RegExp(r'^@+'), '')
            : '';
        final peerActor = _peerActorForThread(thread);
        final peerProfile = peerActor.isEmpty ? null : _peerProfiles[peerActor];
        final peerNickname = peerProfile?.displayName.trim() ?? '';
        final name = thread.kind == 'dm'
            ? (peerNickname.isNotEmpty
                ? peerNickname
                : (peer.isEmpty ? context.l10n.chatDirectMessage : peer))
            : (thread.title?.trim().isNotEmpty == true
                ? thread.title!.trim()
                : context.l10n.chatGroup);
        final draft =
            widget.appState.prefs.chatDrafts[thread.threadId]?.trim() ?? '';
        final preview = _preview(thread);
        final previewIcon = chatThreadPreviewIcon(thread);
        final ts = thread.lastMessageMs ?? thread.updatedAtMs;
        final when =
            ts > 0 ? DateTime.fromMillisecondsSinceEpoch(ts) : DateTime.now();
        final isUnread = _isUnread(thread);
        final muted =
            widget.appState.prefs.mutedChats.contains(thread.threadId);
        final isPinned = pinnedIds.contains(thread.threadId);
        final scheme = Theme.of(context).colorScheme;
        final wide =
            MediaQuery.sizeOf(context).width >= UiTokens.desktopBreakpoint;
        final selected = _twoPane && _selectedThreadId == thread.threadId;
        Future<void> open() async {
          if (_twoPane) {
            // Switch immediately; marking as read happens in the background.
            setState(() {
              _selectedThreadId = thread.threadId;
              _selectedTitle = name;
              _selectedIsGroup = thread.kind == 'group';
            });
            await _markThreadSeen(thread, ts);
            return;
          }
          await _markThreadSeen(thread, ts);
          if (!context.mounted) return;
          await Navigator.of(context).push(
            MaterialPageRoute(
              builder: (_) => ChatThreadScreen(
                appState: widget.appState,
                threadId: thread.threadId,
                title: name,
                isGroup: thread.kind == 'group',
              ),
            ),
          );
          if (mounted) {
            await _loadThreads(reset: true);
          }
        }

        // Messenger-style row: big avatar, name and time on the first line,
        // one line of preview, an unread marker people spot at a glance.
        return Material(
          color: selected ? scheme.primary.withAlpha(28) : Colors.transparent,
          borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
          child: SwipeAction(
            key: ValueKey(thread.threadId),
            icon: isPinned ? Icons.push_pin_outlined : Icons.push_pin_rounded,
            onTriggered: () => _togglePin(thread),
            child: InkWell(
              borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
              onTap: open,
              onSecondaryTap: () => _showThreadMenu(thread, isPinned),
              onLongPress: () => _showThreadMenu(thread, isPinned),
              child: Padding(
                padding:
                    const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                child: Row(
                  children: [
                    ChatAvatar(
                      name: name,
                      imageUrl: thread.kind == 'dm'
                          ? (peerProfile?.iconUrl ?? '')
                          : groupPhotoUrl(widget.appState.config, thread.photo),
                      group: thread.kind == 'group',
                      statusKey: thread.kind == 'dm'
                          ? peerProfile?.statusKey ?? peerActor
                          : null,
                    ),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Row(
                            children: [
                              if (isPinned) ...[
                                Icon(Icons.push_pin_rounded,
                                    size: 14, color: scheme.onSurfaceVariant),
                                const SizedBox(width: 5),
                              ],
                              Expanded(
                                child: Text(
                                  name,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: TextStyle(
                                    fontSize: UiTokens.textTitle,
                                    letterSpacing: -0.2,
                                    fontWeight: isUnread
                                        ? FontWeight.w700
                                        : FontWeight.w600,
                                  ),
                                ),
                              ),
                              if (muted) ...[
                                const SizedBox(width: 5),
                                Icon(Icons.notifications_off_rounded,
                                    size: 14,
                                    semanticLabel: context.l10n.chatMuted,
                                    color: scheme.onSurfaceVariant),
                              ],
                              const SizedBox(width: 8),
                              Text(
                                formatTimeShort(context, when),
                                style: TextStyle(
                                  fontSize: UiTokens.textCaption,
                                  fontWeight: isUnread
                                      ? FontWeight.w600
                                      : FontWeight.w400,
                                  color: isUnread
                                      ? scheme.primary
                                      : scheme.onSurfaceVariant,
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(height: 3),
                          Row(
                            children: [
                              Expanded(
                                child: _lastLine(
                                  thread,
                                  draft.isEmpty ? previewIcon : null,
                                  CustomEmojiText(
                                    draft.isEmpty
                                        ? preview
                                        : context.l10n.chatDraft(
                                            draft.replaceAll('\n', ' ')),
                                    emojis: {
                                      ..._customEmoji,
                                      ...thread.lastMessageEmojis,
                                    },
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: UiTokens.textLabel,
                                      height: 1.35,
                                      color: draft.isNotEmpty
                                          ? scheme.error
                                          : isUnread
                                              ? scheme.onSurface
                                              : scheme.onSurfaceVariant,
                                      fontWeight: isUnread
                                          ? FontWeight.w500
                                          : FontWeight.w400,
                                    ),
                                  ),
                                ),
                              ),
                              if (isUnread)
                                _UnreadBadge(
                                    count: thread.unread, muted: muted),
                              if (wide)
                                IconButton(
                                  tooltip: context.l10n.chatMoreActions,
                                  onPressed: () =>
                                      _showThreadMenu(thread, isPinned),
                                  visualDensity: VisualDensity.compact,
                                  padding: EdgeInsets.zero,
                                  constraints: const BoxConstraints(
                                      minWidth: 28, minHeight: 24),
                                  icon: const Icon(Icons.more_horiz_rounded,
                                      size: 18),
                                ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }

  /// The last message of a chat, or who is writing the next one.
  Widget _lastLine(ChatThreadItem thread, IconData? icon, Widget preview) {
    return ListenableBuilder(
      listenable: _typing,
      builder: (context, line) {
        final writing = _typing.of(thread.threadId);
        if (writing.isEmpty) return line!;
        return TypingLine(
          names: writing.map(_writerName).toList(growable: false),
          group: thread.kind != 'dm',
          style: const TextStyle(fontSize: UiTokens.textLabel, height: 1.35),
        );
      },
      child: Row(
        children: [
          if (icon != null) ...[
            Icon(icon,
                size: 16,
                color: Theme.of(context).colorScheme.onSurfaceVariant),
            const SizedBox(width: 5),
          ],
          Expanded(child: preview),
        ],
      ),
    );
  }

  Future<void> _togglePin(ChatThreadItem thread) async {
    await widget.appState.updatePrefs((current) {
      final pins = List<String>.from(current.pinnedChatThreads);
      if (!pins.remove(thread.threadId)) pins.add(thread.threadId);
      return current.copyWith(pinnedChatThreads: pins);
    });
    if (mounted) setState(() {});
  }

  Future<void> _markThreadSeen(ChatThreadItem thread, int ts) async {
    final prefs = widget.appState.prefs;
    final now = DateTime.now().millisecondsSinceEpoch;
    final next = Map<String, int>.from(prefs.chatThreadSeenMs);
    next[thread.threadId] = ts > now ? ts + 1 : now;
    await widget.appState.updatePrefs((current) => current.copyWith(
          chatThreadSeenMs: next,
          unreadChatMarks: List.of(current.unreadChatMarks)
            ..remove(thread.threadId),
        ));
    if (mounted) setState(() {});
  }

  /// Like opening the chat: the others learn that it was read.
  Future<void> _markRead(ChatThreadItem thread) async {
    await _markThreadSeen(thread, thread.lastMessageMs ?? 0);
    _updateUnreadCounts(_threads);
    final cfg = widget.appState.config;
    if (cfg == null || thread.unread == 0) return;
    try {
      final api = CoreApi(config: cfg);
      final page =
          await api.fetchChatMessages(threadId: thread.threadId, limit: 1);
      final last = (page['items'] as List?)?.whereType<Map>().firstOrNull;
      final id = last?['message_id']?.toString() ?? '';
      if (id.isEmpty) return;
      await api.markChatSeen(threadId: thread.threadId, messageId: id);
      await _loadThreads(reset: true);
    } catch (_) {
      // Read here; the others learn it when the chat is opened.
    }
  }

  Future<void> _markUnread(ChatThreadItem thread) async {
    await widget.appState.updatePrefs((current) => current.copyWith(
        unreadChatMarks:
            {...current.unreadChatMarks, thread.threadId}.toList()));
    if (mounted) setState(() {});
    _updateUnreadCounts(_threads);
  }

  Future<void> _openGroupInfo(ChatThreadItem thread) async {
    final result = await Navigator.of(context).push(
      MaterialPageRoute<GroupInfoResult>(
        builder: (context) => GroupInfoScreen(
          appState: widget.appState,
          threadId: thread.threadId,
          title: thread.title ?? context.l10n.chatGroup,
        ),
      ),
    );
    if (!mounted) return;
    if (result == GroupInfoResult.removed) _forget(thread);
    await _loadThreads(reset: true);
  }

  void _forget(ChatThreadItem thread) {
    if (_selectedThreadId != thread.threadId) return;
    setState(() => _selectedThreadId = null);
  }

  Future<void> _showThreadMenu(ChatThreadItem thread, bool pinned) async {
    final isGroup = thread.kind == 'group';
    final muted = widget.appState.prefs.mutedChats.contains(thread.threadId);
    final unread = _isUnread(thread);
    final peer = isGroup ? '' : _peerActorForThread(thread);
    final action = await showAppSheet<String>(
      context: context,
      backgroundColor: Theme.of(context).colorScheme.surface,
      showDragHandle: true,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(
          top: Radius.circular(UiTokens.radiusCard),
        ),
      ),
      builder: (context) {
        return SafeArea(
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (final (action, icon, label, danger) in [
                  (
                    'pin',
                    pinned ? Icons.push_pin_outlined : Icons.push_pin,
                    pinned ? context.l10n.chatUnpin : context.l10n.chatPin,
                    false,
                  ),
                  (
                    'mute',
                    muted
                        ? Icons.notifications_outlined
                        : Icons.notifications_off_outlined,
                    muted ? context.l10n.chatUnmute : context.l10n.chatMute,
                    false,
                  ),
                  (
                    'read',
                    unread
                        ? Icons.mark_chat_read_outlined
                        : Icons.mark_chat_unread_outlined,
                    unread
                        ? context.l10n.chatMarkRead
                        : context.l10n.chatMarkUnread,
                    false,
                  ),
                  if (isGroup)
                    (
                      'info',
                      Icons.info_outline_rounded,
                      context.l10n.groupInfo,
                      false,
                    )
                  else if (peer.isNotEmpty)
                    (
                      'profile',
                      Icons.person_outline_rounded,
                      context.l10n.reelsViewProfile,
                      false,
                    ),
                  (
                    'clear',
                    Icons.cleaning_services_outlined,
                    context.l10n.chatClear,
                    false,
                  ),
                  (
                    'remove',
                    isGroup && thread.member
                        ? Icons.logout_rounded
                        : Icons.delete_outline_rounded,
                    isGroup && thread.member
                        ? context.l10n.chatLeaveGroup
                        : context.l10n.chatDeleteThread,
                    true,
                  ),
                ])
                  ListTile(
                    leading: Icon(icon,
                        color: danger
                            ? Theme.of(context).colorScheme.error
                            : null),
                    title: Text(label,
                        style: danger
                            ? TextStyle(
                                color: Theme.of(context).colorScheme.error)
                            : null),
                    onTap: () => Navigator.of(context).pop(action),
                  ),
              ],
            ),
          ),
        );
      },
    );
    if (action == null || !mounted) return;
    switch (action) {
      case 'pin':
        await _togglePin(thread);
      case 'mute':
        await toggleChatMuted(widget.appState, thread.threadId);
        if (mounted) setState(() {});
        _updateUnreadCounts(_threads);
      case 'read':
        await (unread ? _markRead(thread) : _markUnread(thread));
      case 'info':
        await _openGroupInfo(thread);
      case 'profile':
        await Navigator.of(context).push(MaterialPageRoute<void>(
          builder: (_) =>
              ProfileScreen(appState: widget.appState, actorUrl: peer),
        ));
      case 'clear':
        if (await clearChat(context, widget.appState, thread.threadId)) {
          await _loadThreads(reset: true);
        }
      case 'remove':
        final gone = await removeChat(context, widget.appState,
            threadId: thread.threadId, group: isGroup, member: thread.member);
        if (!gone || !mounted) return;
        _forget(thread);
        await _loadThreads(reset: true);
    }
  }
}

/// How many messages wait in a chat; a dot when the number is not known.
class _UnreadBadge extends StatelessWidget {
  const _UnreadBadge({required this.count, required this.muted});

  final int count;
  final bool muted;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final color = muted ? scheme.outline : scheme.primary;
    if (count <= 0) {
      return Container(
        margin: const EdgeInsets.only(left: 8),
        width: 10,
        height: 10,
        decoration: BoxDecoration(shape: BoxShape.circle, color: color),
      );
    }
    return Container(
      margin: const EdgeInsets.only(left: 8),
      padding: const EdgeInsets.symmetric(horizontal: 6),
      constraints: const BoxConstraints(minWidth: 20, minHeight: 20),
      alignment: Alignment.center,
      decoration: ShapeDecoration(shape: const StadiumBorder(), color: color),
      child: Text(
        count > 99 ? '99+' : '$count',
        textScaler: TextScaler.noScaling,
        style: TextStyle(
          fontSize: UiTokens.textCaption,
          height: 1.1,
          fontWeight: FontWeight.w700,
          color: muted ? scheme.surface : scheme.onPrimary,
        ),
      ),
    );
  }
}
