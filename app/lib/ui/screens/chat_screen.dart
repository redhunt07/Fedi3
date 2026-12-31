/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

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
import '../utils/reselect.dart';
import '../utils/time_ago.dart';
import 'chat_search_screen.dart';
import 'chat_thread_screen.dart';
import 'new_chat_screen.dart';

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
    _streamSub = CoreEventStream(config: cfg).stream(kind: 'chat').listen((ev) {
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
    if (!mounted || _loading) return;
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
      if (mounted) setState(() => _loading = false);
    }
  }

  /// Resolves the peer actor of every direct thread so the list can show the
  /// interlocutor's real avatar and nickname instead of the bare @handle.
  Future<void> _resolvePeerProfiles(List<ChatThreadItem> items) async {
    final targets = <String>{};
    for (final thread in items) {
      if (thread.kind != 'dm') continue;
      final actor = _peerActorForThread(thread);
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
    final prefs = widget.appState.prefs;
    var unread = 0;
    for (final t in items) {
      if (t.isUnread(prefs.threadSeenMs(t.threadId), _selfActor)) unread += 1;
    }
    widget.appState.setUnreadChats(unread);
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
    final controller = TextEditingController(text: clip?.text?.trim() ?? '');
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
    if (raw == null || raw.trim().isEmpty) return;
    final match =
        RegExp(r'urn:fedi3:chat:[A-Za-z0-9:_-]+').firstMatch(raw.trim());
    final threadId = match?.group(0) ?? '';
    if (threadId.isEmpty) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.chatJoinInvalid)),
      );
      return;
    }
    final cfg = widget.appState.config;
    if (cfg == null) return;
    try {
      await CoreApi(config: cfg).joinChatThread(threadId: threadId);
      await _loadThreads(reset: true);
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.chatJoinSuccess)),
      );
      await Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (context) => ChatThreadScreen(
            appState: widget.appState,
            threadId: threadId,
            title: context.l10n.chatGroup,
            isGroup: true,
          ),
        ),
      );
      if (!mounted) return;
      await _loadThreads(reset: true);
    } catch (e) {
      if (!mounted) return;
      setState(() => _error = e.toString());
    }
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
        final preview = chatThreadPreview(context.l10n, thread) ??
            context.l10n.chatNoMessages;
        final previewIcon = chatThreadPreviewIcon(thread);
        final ts = thread.lastMessageMs ?? thread.updatedAtMs;
        final when =
            ts > 0 ? DateTime.fromMillisecondsSinceEpoch(ts) : DateTime.now();
        final seenMs = widget.appState.prefs.threadSeenMs(thread.threadId);
        final isUnread = thread.isUnread(seenMs, _selfActor);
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
                          : '',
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
                                    fontSize: 16,
                                    letterSpacing: -0.2,
                                    fontWeight: isUnread
                                        ? FontWeight.w700
                                        : FontWeight.w600,
                                  ),
                                ),
                              ),
                              const SizedBox(width: 8),
                              Text(
                                formatTimeShort(context, when),
                                style: TextStyle(
                                  fontSize: 12,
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
                                  previewIcon,
                                  CustomEmojiText(
                                    preview,
                                    emojis: {
                                      ..._customEmoji,
                                      ...thread.lastMessageEmojis,
                                    },
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 14,
                                      height: 1.35,
                                      color: isUnread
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
                                Container(
                                  margin: const EdgeInsets.only(left: 8),
                                  width: 10,
                                  height: 10,
                                  decoration: BoxDecoration(
                                    shape: BoxShape.circle,
                                    color: scheme.primary,
                                  ),
                                ),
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
          style: const TextStyle(fontSize: 14, height: 1.35),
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
    await widget.appState
        .updatePrefs((current) => current.copyWith(chatThreadSeenMs: next));
    if (mounted) setState(() {});
  }

  Future<void> _showThreadMenu(ChatThreadItem thread, bool pinned) async {
    final isGroup = thread.kind == 'group';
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
          child: Wrap(
            children: [
              ListTile(
                leading:
                    Icon(pinned ? Icons.push_pin_outlined : Icons.push_pin),
                title: Text(
                    pinned ? context.l10n.chatUnpin : context.l10n.chatPin),
                onTap: () => Navigator.of(context).pop('pin'),
              ),
              ListTile(
                leading: Icon(isGroup
                    ? Icons.logout_rounded
                    : Icons.delete_outline_rounded),
                title: Text(isGroup
                    ? context.l10n.chatLeaveGroup
                    : context.l10n.chatDeleteThread),
                subtitle: Text(isGroup
                    ? context.l10n.chatLeaveGroupHint
                    : context.l10n.chatDeleteThreadHint),
                onTap: () => Navigator.of(context).pop(
                  isGroup ? 'leave' : 'delete',
                ),
              ),
            ],
          ),
        );
      },
    );
    if (action == null) return;
    if (action == 'pin') {
      await _togglePin(thread);
      return;
    }

    final cfg = widget.appState.config;
    if (cfg == null || !mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(action == 'leave'
            ? context.l10n.chatLeaveGroup
            : context.l10n.chatDeleteThread),
        content: Text(action == 'leave'
            ? context.l10n.chatLeaveGroupHint
            : context.l10n.chatDeleteThreadHint),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(context.l10n.cancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(action == 'leave'
                ? context.l10n.chatLeaveGroup
                : context.l10n.chatDeleteThread),
          ),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    try {
      final api = CoreApi(config: cfg);
      if (action == 'leave') {
        await api.leaveChatThread(threadId: thread.threadId);
      } else {
        await api.deleteChatThread(threadId: thread.threadId);
      }
      if (mounted && _selectedThreadId == thread.threadId) {
        setState(() => _selectedThreadId = null);
      }
      if (mounted) await _loadThreads(reset: true);
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(e.toString())),
      );
    }
  }
}
