/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../utils/html_entities.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/core_config.dart';
import '../../model/note_models.dart';
import '../../services/core_event_stream.dart';
import '../../services/app_activity.dart';
import '../../state/app_state.dart';
import '../screens/note_detail_screen.dart';
import '../screens/profile_screen.dart';
import '../../services/actor_repository.dart';
import '../widgets/status_avatar.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/skeleton.dart';
import '../utils/media_url.dart';
import '../utils/reselect.dart';
import '../utils/time_ago.dart';
import '../theme/ui_tokens.dart';
import '../widgets/network_picture.dart';

class NotificationsScreen extends StatefulWidget {
  const NotificationsScreen(
      {super.key, required this.appState, this.active = true});

  final AppState appState;
  final bool active;

  @override
  State<NotificationsScreen> createState() => _NotificationsScreenState();
}

class _NotificationsScreenState extends State<NotificationsScreen>
    with ReselectAware {
  final _scroll = ScrollController();

  /// What came after this was not seen when the page was opened.
  late int _newSince = widget.appState.prefs.lastNotificationsSeenMs;

  @override
  void onReselect() => scrollToStart(_scroll);

  bool _loading = false;
  bool _incrementalLoading = false;
  Timer? _poll;
  StreamSubscription<bool>? _activity;
  bool _pendingIncremental = false;
  String? _error;
  String? _cursor;

  /// The oldest notification was read: only a refresh starts again.
  bool _reachedEnd = false;
  final _items = <Map<String, dynamic>>[];
  bool _coreUnreachable = false;
  String _filter = 'all';
  late bool _lastRunning;
  late final VoidCallback _appStateListener;
  late final AppLifecycleListener _lifecycle;
  StreamSubscription<CoreEvent>? _streamSub;
  Timer? _streamDebounce;
  Timer? _streamRetry;
  Timer? _loadRetry;
  CoreConfig? _streamConfig;

  @override
  void initState() {
    super.initState();
    if (widget.active) widget.appState.clearUnreadNotifications();
    _lastRunning = widget.appState.isRunning;
    _appStateListener = () {
      final running = widget.appState.isRunning;
      final cfg = widget.appState.config;
      final configChanged = !identical(_streamConfig, cfg);
      if (!running) {
        _stopStream();
      }
      if (running && (!_lastRunning || configChanged)) {
        _coreUnreachable = false;
        if (mounted) {
          // H-53: keep the list and cursor when resuming; only the first load
          // resets the paging state.
          if (_items.isEmpty) {
            _refresh();
          } else {
            _refreshIncremental();
          }
        }
        _startStream();
      }
      _lastRunning = running;
    };
    widget.appState.addListener(_appStateListener);
    _poll = AppActivity.periodic(
        const Duration(seconds: 15), (_) => _refreshIncremental());
    _activity = AppActivity.changes.listen((active) {
      if (active && mounted) _refreshIncremental();
    });
    // What arrived while the window was behind others is in front of the user.
    _lifecycle = AppLifecycleListener(onResume: () {
      if (!widget.active || widget.appState.unreadNotifications == 0) return;
      widget.appState.clearUnreadNotifications();
      unawaited(_markSeenNow());
    });

    if (widget.appState.isRunning) {
      _refresh();
      _startStream();
    }
  }

  @override
  void didUpdateWidget(covariant NotificationsScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.active && !oldWidget.active) {
      _newSince = widget.appState.prefs.lastNotificationsSeenMs;
      unawaited(_refreshIncremental());
      widget.appState.clearUnreadNotifications();
      unawaited(_markSeenNow());
    }
  }

  @override
  void dispose() {
    _poll?.cancel();
    _activity?.cancel();
    _lifecycle.dispose();
    _streamDebounce?.cancel();
    _streamRetry?.cancel();
    _loadRetry?.cancel();
    _streamSub?.cancel();
    _scroll.dispose();
    widget.appState.removeListener(_appStateListener);
    super.dispose();
  }

  void _startStream() {
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    if (identical(_streamConfig, cfg) && _streamSub != null) return;
    _streamConfig = cfg;
    _streamSub?.cancel();
    _streamSub = CoreEventStream(config: cfg).stream().listen((ev) {
      if (!mounted) return;
      if (ev.kind != 'notification' && ev.kind != 'notifications_sync') return;
      // Debounce refresh bursts.
      _streamDebounce?.cancel();
      _streamDebounce = Timer(const Duration(milliseconds: 350), () {
        if (!mounted) return;
        if (widget.appState.isRunning) _refreshIncremental();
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

  /// Stable identity for a notification row. The core returns `{activity, ts}`
  /// without a top-level id, so merging pages used to re-add every row and the
  /// list showed duplicates.
  String _notificationKey(Map<String, dynamic> m) {
    final activity = m['activity'];
    if (activity is Map) {
      final id = activity['id']?.toString() ?? '';
      if (id.isNotEmpty) return id;
    }
    final direct = m['id']?.toString() ?? '';
    if (direct.isNotEmpty) return direct;
    final actor = (activity is Map ? activity['actor'] : null)?.toString() ??
        m['actor']?.toString() ??
        '';
    final type = (activity is Map ? activity['type'] : null)?.toString() ??
        m['type']?.toString() ??
        '';
    final object = activity is Map ? activity['object'] : null;
    final objectId = object is Map
        ? (object['id']?.toString() ?? '')
        : (object?.toString() ?? '');
    return '$actor|$type|$objectId|${m['ts'] ?? ''}';
  }

  Future<void> _refresh() async {
    if (_loading || _incrementalLoading) return;
    setState(() {
      _items.clear();
      _cursor = null;
      _reachedEnd = false;
      _coreUnreachable = false;
    });
    await _loadMore();
    if (mounted && widget.active && AppActivity.inUse) {
      await _markSeenNow();
      widget.appState.clearUnreadNotifications();
    }
  }

  /// H-53/AW-11: fetch page 1 and merge unseen items at the head without
  /// clearing the existing list or resetting the pagination cursor.
  Future<void> _refreshIncremental() async {
    if (_incrementalLoading) return;
    if (_loading) {
      // H-53/AW-11: a notification can arrive while the first page is loading;
      // remember it so the merge is not silently dropped.
      _pendingIncremental = true;
      return;
    }
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    _incrementalLoading = true;
    try {
      final resp = await api.fetchNotifications(limit: 50);
      final items = (resp['items'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .toList();
      if (!mounted) return;
      var freshCount = 0;
      setState(() {
        _coreUnreachable = false;
        _error = null;
        final known = _items.map(_notificationKey).toSet();
        final fresh =
            items.where((m) => !known.contains(_notificationKey(m))).toList();
        // Older ones come from the other devices: they were seen there.
        final seen = widget.appState.prefs.lastNotificationsSeenMs;
        freshCount = fresh.where((m) {
          final ts = m['ts'];
          return ts is! num || ts > seen;
        }).length;
        _items.insertAll(0, fresh);
        final next = (resp['next'] as String?)?.trim();
        if (_cursor == null &&
            !_reachedEnd &&
            next != null &&
            next.isNotEmpty) {
          _cursor = next;
        }
      });
      if (widget.active && AppActivity.inUse) {
        widget.appState.clearUnreadNotifications();
        if (freshCount > 0) await _markSeenNow();
      } else if (freshCount > 0) {
        widget.appState.incrementUnreadNotifications(freshCount);
      }
    } catch (_) {
      // Best-effort: keep showing the current list on transient failures.
    } finally {
      _incrementalLoading = false;
    }
  }

  Future<void> _markSeenNow() async {
    final now = DateTime.now().millisecondsSinceEpoch;
    await widget.appState.updatePrefs(
        (current) => current.copyWith(lastNotificationsSeenMs: now));
  }

  /// Pages read in a row when none has something to show.
  static const _maxEmptyPages = 5;

  /// The core reads the activities of everybody and returns the ones that
  /// concern the account: a page can be empty with more behind it.
  Future<void> _loadMore() async {
    if (_loading) return;
    int shown() => _items.where(_matchesFilter).length;
    final before = shown();
    for (var page = 0; page < _maxEmptyPages; page++) {
      await _loadPage();
      if (!mounted || _error != null || _cursor == null) return;
      if (_loading || shown() > before) return;
    }
  }

  void _selectFilter(String filter) {
    setState(() => _filter = filter);
    if (_cursor != null && !_items.any(_matchesFilter)) unawaited(_loadMore());
  }

  Future<void> _loadPage() async {
    if (_loading) return;
    if (!widget.appState.isRunning) return;
    final cfg = widget.appState.config!;
    final firstPage = _cursor == null;
    final api = CoreApi(config: cfg);
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final resp = await api.fetchNotifications(cursor: _cursor, limit: 50);
      final items = (resp['items'] as List<dynamic>? ?? const [])
          .whereType<Map>()
          .map((m) => m.cast<String, dynamic>())
          .toList();
      final next = (resp['next'] as String?)?.trim();
      if (!mounted) return;
      setState(() {
        final known = _items.map(_notificationKey).toSet();
        _items.addAll(items.where((m) => !known.contains(_notificationKey(m))));
        _cursor = (next != null && next.isNotEmpty) ? next : null;
        _reachedEnd = _cursor == null;
      });
      if (firstPage && (!widget.active || !AppActivity.inUse)) {
        final seen = widget.appState.prefs.lastNotificationsSeenMs;
        final unread = items.where((item) {
          final ts = item['ts'];
          return (ts is num ? ts.toInt() : int.tryParse('$ts') ?? 0) > seen;
        }).length;
        final delta = unread - widget.appState.unreadNotifications;
        if (delta > 0) widget.appState.incrementUnreadNotifications(delta);
      }
    } catch (e) {
      final msg = e.toString();
      if (msg.contains('SocketException') ||
          msg.contains('Connection refused') ||
          msg.contains('errno = 1225')) {
        if (mounted) {
          setState(() {
            _coreUnreachable = true;
            _error = msg;
          });
        }
        _scheduleRetryIfOffline(msg);
        return;
      }
      if (!mounted) return;
      setState(() => _error = msg);
    } finally {
      if (mounted) {
        setState(() => _loading = false);
        if (_pendingIncremental) {
          _pendingIncremental = false;
          unawaited(_refreshIncremental());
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
        lower.contains('errno=111') ||
        lower.contains('errno = 1225');
    if (!shouldRetry) return;
    if (_loadRetry != null && _loadRetry!.isActive) return;
    _loadRetry = Timer(const Duration(seconds: 1), () {
      if (!mounted) return;
      if (!widget.appState.isRunning) return;
      _refresh();
    });
  }

  List<Widget> _groupedNotifications(
      BuildContext context, List<Map<String, dynamic>> items) {
    final out = <Widget>[];
    String? last;
    final cluster = <Map<String, dynamic>>[];
    String? clusterActor;
    String? clusterType;

    void flush() {
      if (cluster.isEmpty) return;
      if (cluster.length == 1) {
        out.add(_NotificationItem(
          key: ValueKey('notification:${_notificationKey(cluster.first)}'),
          appState: widget.appState,
          item: cluster.first,
          fresh: _ts(cluster.first) > _newSince,
        ));
      } else {
        out.add(_NotificationCluster(
          key: ValueKey(
              'notification-cluster:$clusterActor:$clusterType:${_notificationKey(cluster.first)}'),
          appState: widget.appState,
          items: List<Map<String, dynamic>>.of(cluster),
          fresh: _ts(cluster.first) > _newSince,
        ));
      }
      cluster.clear();
      clusterActor = null;
      clusterType = null;
    }

    for (final item in items) {
      final bucket = _bucket(_ts(item));
      if (bucket != last) {
        flush();
        out.add(Padding(
          padding: const EdgeInsets.fromLTRB(16, 18, 16, 6),
          child: Text(
            bucket,
            style: const TextStyle(
                fontSize: UiTokens.textSection, fontWeight: FontWeight.w700),
          ),
        ));
        last = bucket;
      }
      final activity = (item['activity'] is Map)
          ? (item['activity'] as Map).cast<String, dynamic>()
          : const <String, dynamic>{};
      final type = _normalizeNotificationType(activity);
      final actor = (activity['actor'] as String?)?.trim() ?? '';
      final groupable =
          type == 'Like' || type == 'Announce' || type == 'EmojiReact';
      if (groupable &&
          actor.isNotEmpty &&
          actor == clusterActor &&
          type == clusterType) {
        cluster.add(item);
      } else {
        flush();
        cluster.add(item);
        clusterActor = groupable ? actor : null;
        clusterType = groupable ? type : null;
      }
    }
    flush();
    return out;
  }

  String _bucket(int ts) {
    if (ts <= 0) return context.l10n.notificationsEarlier;
    final when = DateTime.fromMillisecondsSinceEpoch(ts).toLocal();
    final now = DateTime.now();
    final today = DateTime(now.year, now.month, now.day);
    final day = DateTime(when.year, when.month, when.day);
    if (day == today) return context.l10n.notificationsToday;
    if (day == today.subtract(const Duration(days: 1))) {
      return context.l10n.notificationsYesterday;
    }
    if (when.isAfter(today.subtract(const Duration(days: 6)))) {
      return context.l10n.notificationsThisWeek;
    }
    return context.l10n.notificationsEarlier;
  }

  bool _matchesFilter(Map<String, dynamic> item) {
    if (_filter == 'all') return true;
    final activity = (item['activity'] is Map)
        ? (item['activity'] as Map).cast<String, dynamic>()
        : const <String, dynamic>{};
    final type = _normalizeNotificationType(activity);
    return switch (_filter) {
      'mentions' => type == 'Create',
      'reactions' => type == 'EmojiReact',
      'follows' => type == 'Follow' || type == 'Accept' || type == 'Reject',
      'boosts' => type == 'Announce',
      'likes' => type == 'Like',
      _ => true,
    };
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.appState,
      builder: (context, _) {
        if (!widget.appState.isRunning || _coreUnreachable) {
          return Scaffold(
            appBar: AppBar(title: Text(context.l10n.notificationsTitle)),
            body: Center(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(context.l10n.notificationsCoreNotRunning,
                            style:
                                const TextStyle(fontWeight: FontWeight.w800)),
                        const SizedBox(height: 12),
                        FilledButton(
                          onPressed: () async {
                            await widget.appState.startCore();
                            if (!mounted) return;
                            if (widget.appState.isRunning) {
                              await _refresh();
                            } else if (widget.appState.lastError != null) {
                              setState(
                                  () => _error = widget.appState.lastError);
                            }
                          },
                          child: Text(context.l10n.coreStart),
                        ),
                        if (_error != null) ...[
                          const SizedBox(height: 10),
                          Text(_error!,
                              style: TextStyle(
                                  color: Theme.of(context).colorScheme.error)),
                        ],
                      ],
                    ),
                  ),
                ),
              ),
            ),
          );
        }

        final canLoadMore = _cursor != null && !_loading;
        final filtered = _items.where(_matchesFilter).toList(growable: false);
        return Scaffold(
          appBar: AppBar(
            title: Text(context.l10n.notificationsTitle),
            actions: [
              IconButton(
                tooltip: context.l10n.notificationsMarkAllRead,
                onPressed: () async {
                  await _markSeenNow();
                  widget.appState.clearUnreadNotifications();
                  if (mounted) {
                    setState(() => _newSince =
                        widget.appState.prefs.lastNotificationsSeenMs);
                  }
                },
                icon: const Icon(Icons.done_all_rounded),
              ),
              // A phone pulls the list down.
              if (MediaQuery.sizeOf(context).width >=
                  UiTokens.desktopBreakpoint)
                IconButton(
                    tooltip: context.l10n.chatRefresh,
                    onPressed: _loading ? null : _refresh,
                    icon: const Icon(Icons.refresh_rounded)),
            ],
          ),
          body: Column(
            children: [
              SizedBox(
                width: double.infinity,
                child: SingleChildScrollView(
                  scrollDirection: Axis.horizontal,
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  child: Row(
                    children: [
                      for (final f in const [
                        ('all', 'notificationsFilterAll'),
                        ('mentions', 'notificationsFilterMentions'),
                        ('reactions', 'notificationsFilterReactions'),
                        ('follows', 'notificationsFilterFollows'),
                        ('boosts', 'notificationsFilterBoosts'),
                        ('likes', 'notificationsFilterLikes'),
                      ])
                        Padding(
                          padding: const EdgeInsets.only(right: 8),
                          child: ChoiceChip(
                            showCheckmark: false,
                            label: Text(_filterLabel(context, f.$2)),
                            selected: _filter == f.$1,
                            onSelected: (_) => _selectFilter(f.$1),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
              Expanded(
                child: RefreshIndicator(
                  onRefresh: _refresh,
                  child: NotificationListener<ScrollUpdateNotification>(
                    onNotification: (scroll) {
                      // Older ones load before the end is reached.
                      if (canLoadMore &&
                          _error == null &&
                          scroll.metrics.axis == Axis.vertical &&
                          (scroll.scrollDelta ?? 0) > 0 &&
                          scroll.metrics.extentAfter < 800) {
                        unawaited(_loadMore());
                      }
                      return false;
                    },
                    child: ListView(
                      controller: _scroll,
                      physics: const AlwaysScrollableScrollPhysics(),
                      padding: const EdgeInsets.only(bottom: 24),
                      children: [
                        if (_error != null)
                          Padding(
                            padding: const EdgeInsets.all(12),
                            child: NetworkErrorCard(
                              message: _error,
                              onRetry: _refresh,
                              compact: true,
                            ),
                          ),
                        if (filtered.isEmpty && _loading) Skeleton.rows(),
                        if (filtered.isEmpty && !_loading && _error == null)
                          Padding(
                            padding: const EdgeInsets.symmetric(vertical: 20),
                            child: EmptyState(
                              icon: Icons.notifications_none_rounded,
                              title: context.l10n.notificationsEmpty,
                            ),
                          ),
                        ..._groupedNotifications(context, filtered),
                        if (_cursor != null ||
                            (_loading && filtered.isNotEmpty))
                          Padding(
                            padding: const EdgeInsets.symmetric(vertical: 12),
                            child: Center(
                              child: _loading
                                  ? const SizedBox.square(
                                      dimension: 24,
                                      child: CircularProgressIndicator(
                                          strokeWidth: 2.5),
                                    )
                                  : OutlinedButton(
                                      onPressed: canLoadMore ? _loadMore : null,
                                      child: Text(context.l10n.listLoadMore),
                                    ),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),
        );
      },
    );
  }
}

int _ts(Map<String, dynamic> item) => item['ts'] is num
    ? (item['ts'] as num).toInt()
    : int.tryParse(item['ts']?.toString() ?? '') ?? 0;

/// What a notification does, on the corner of the picture of who did it.
(IconData, Color) _typeLook(String type) => switch (type) {
      'Follow' || 'Accept' => (
          Icons.person_add_alt_1_rounded,
          const Color(UiTokens.brandViolet)
        ),
      'Reject' => (Icons.person_remove_rounded, const Color(UiTokens.offline)),
      'Like' => (Icons.favorite_rounded, const Color(UiTokens.like)),
      'EmojiReact' => (
          Icons.emoji_emotions_rounded,
          const Color(UiTokens.warning)
        ),
      'Announce' => (Icons.repeat_rounded, const Color(UiTokens.boost)),
      'Create' => (Icons.alternate_email_rounded, const Color(0xFF3B82F6)),
      _ => (Icons.notifications_rounded, const Color(UiTokens.offline)),
    };

/// One line of the list, from edge to edge.
class _NotificationRow extends StatelessWidget {
  const _NotificationRow({
    required this.fresh,
    required this.type,
    required this.imageUrl,
    required this.actorUrl,
    required this.onTap,
    required this.children,
    this.onAvatarTap,
    this.trailing,
  });

  final bool fresh;
  final String type;
  final String imageUrl;
  final String actorUrl;
  final VoidCallback onTap;
  final VoidCallback? onAvatarTap;
  final List<Widget> children;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (icon, color) = _typeLook(type);
    return Card(
      margin: EdgeInsets.zero,
      elevation: 0,
      shape: const RoundedRectangleBorder(),
      color: fresh ? scheme.primary.withAlpha(20) : Colors.transparent,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 11),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              GestureDetector(
                onTap: onAvatarTap,
                child: Stack(
                  clipBehavior: Clip.none,
                  children: [
                    StatusAvatar(
                        imageUrl: imageUrl, size: 46, statusKey: actorUrl),
                    Positioned(
                      right: -4,
                      bottom: -4,
                      child: Container(
                        width: 22,
                        height: 22,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: color,
                          border: Border.all(
                              color: Theme.of(context).scaffoldBackgroundColor,
                              width: 2),
                        ),
                        child: Icon(icon, size: 12, color: Colors.white),
                      ),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: children,
                ),
              ),
              if (trailing != null) ...[const SizedBox(width: 10), trailing!],
            ],
          ),
        ),
      ),
    );
  }
}

/// Name, then how long ago.
class _NotificationTitle extends StatelessWidget {
  const _NotificationTitle({required this.name, required this.ts, this.count});

  final String name;
  final int ts;

  /// Notifications in this one.
  final int? count;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Row(
      children: [
        Flexible(
          child: Text(
            name,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: const TextStyle(
                fontWeight: FontWeight.w700, fontSize: UiTokens.textBody),
          ),
        ),
        if (count != null) ...[
          const SizedBox(width: 6),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
            decoration: BoxDecoration(
              color: scheme.primary.withAlpha(30),
              borderRadius: BorderRadius.circular(UiTokens.radiusSm),
            ),
            child: Text(
              '×$count',
              style: TextStyle(
                fontSize: UiTokens.textCaption,
                fontWeight: FontWeight.w700,
                color: scheme.primary,
              ),
            ),
          ),
        ],
        if (ts > 0) ...[
          const SizedBox(width: 8),
          Text(
            formatTimeShort(context, DateTime.fromMillisecondsSinceEpoch(ts)),
            style: TextStyle(
                fontSize: UiTokens.textMeta, color: scheme.onSurfaceVariant),
          ),
        ],
      ],
    );
  }
}

/// The first photo of the post, unless it is behind a warning.
class _PostThumb extends StatelessWidget {
  const _PostThumb({required this.appState, required this.post});

  final AppState appState;
  final Map<String, dynamic>? post;

  static String? urlOf(Map<String, dynamic>? post) {
    if (post == null || post['sensitive'] == true) return null;
    final raw = post['attachment'];
    for (final item in raw is List ? raw : [raw]) {
      if (item is! Map) continue;
      final media = item['mediaType']?.toString() ?? '';
      final url = item['url'];
      if (url is! String || url.isEmpty) continue;
      if (media.startsWith('image/') || item['type'] == 'Image') return url;
    }
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final url = urlOf(post);
    if (url == null) return const SizedBox.shrink();
    return ClipRRect(
      borderRadius: BorderRadius.circular(UiTokens.radiusSm),
      child: networkPicture(
        resolveLocalMediaUrl(appState.config, url),
        width: 48,
        height: 48,
        fit: BoxFit.cover,
        cacheWidth: (48 * MediaQuery.devicePixelRatioOf(context)).round(),
        excludeFromSemantics: true,
        errorBuilder: (_, __, ___) => const SizedBox.shrink(),
      ),
    );
  }
}

String _filterLabel(BuildContext context, String key) {
  final l10n = context.l10n;
  switch (key) {
    case 'notificationsFilterAll':
      return l10n.notificationsFilterAll;
    case 'notificationsFilterMentions':
      return l10n.notificationsFilterMentions;
    case 'notificationsFilterReactions':
      return l10n.notificationsFilterReactions;
    case 'notificationsFilterFollows':
      return l10n.notificationsFilterFollows;
    case 'notificationsFilterBoosts':
      return l10n.notificationsFilterBoosts;
    case 'notificationsFilterLikes':
      return l10n.notificationsFilterLikes;
    default:
      return key;
  }
}

/// The post a like, reaction or boost refers to, or null when it no longer
/// exists: the core then sends a tombstone or only the object id.
Map<String, dynamic>? _notificationPost(Map<String, dynamic> activity) {
  final obj = activity['object'];
  if (obj is! Map) return null;
  final post = obj.cast<String, dynamic>();
  return post['type'] == 'Tombstone' ? null : post;
}

bool _isPostInteraction(String type) =>
    type == 'Like' || type == 'EmojiReact' || type == 'Announce';

/// Opens the liked, reacted or boosted post, or says that it is gone.
void _openInteractionPost(
    BuildContext context, AppState appState, Map<String, dynamic> activity) {
  final post = _notificationPost(activity);
  if (post == null) {
    ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text(context.l10n.notificationsPostUnavailable)));
    return;
  }
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      // The detail screen reads a bare post, not a Like or EmojiReact.
      builder: (_) => NoteDetailScreen(appState: appState, activity: post),
    ),
  );
}

/// Unicode emoji or `:shortcode:` of a reaction, empty when missing.
String _reactionEmoji(Map<String, dynamic> activity) {
  if (activity['type'] != 'EmojiReact') return '';
  final content = activity['content'];
  return content is String ? content.trim() : '';
}

String _notificationExcerpt(
    BuildContext context, Map<String, dynamic> activity) {
  if (_isPostInteraction(_normalizeNotificationType(activity))) {
    final post = _notificationPost(activity);
    if (post == null) return context.l10n.notificationsPostUnavailable;
    for (final key in const ['content', 'summary', 'name']) {
      final text = _plainText(post[key]);
      if (text.isNotEmpty) return text;
    }
    return context.l10n.notificationsPostNoText;
  }
  final obj = activity['object'];
  if (obj is! Map) return _plainText(obj);
  return _plainText(
      obj['content'] ?? obj['summary'] ?? obj['name'] ?? obj['id']);
}

String _plainText(Object? content) {
  if (content is! String) return '';
  var text = withoutQuoteLine(content)
      .replaceAll(RegExp(r'<br\s*/?>', caseSensitive: false), '\n')
      .replaceAll(RegExp(r'<[^>]+>'), ' ')
      .replaceAll(RegExp(r'\s+'), ' ');
  text = decodeHtmlEntities(text).trim();
  if (text.length > 180) {
    text = '${text.substring(0, 180)}…';
  }
  return text;
}

class _NotificationItem extends StatefulWidget {
  const _NotificationItem(
      {super.key,
      required this.appState,
      required this.item,
      required this.fresh});

  final AppState appState;
  final Map<String, dynamic> item;

  /// Not seen before.
  final bool fresh;

  @override
  State<_NotificationItem> createState() => _NotificationItemState();
}

class _NotificationItemState extends State<_NotificationItem> {
  ActorProfile? _actorProfile;
  String? _requestedActor;
  int _actorLoadId = 0;

  /// Whether this account follows who followed it: `none`, `pending` or
  /// `accepted`. Decides what the button of a follow offers.
  String _following = 'none';

  @override
  void initState() {
    super.initState();
    _loadActor();
  }

  @override
  void didUpdateWidget(covariant _NotificationItem oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_actorUrl != _requestedActor) {
      _actorProfile = null;
      _following = 'none';
      _loadActor();
    } else if (_following != 'accepted' &&
        _normalizeNotificationType(_activity) == 'Follow') {
      // The list was read again, as when "follow accepted" arrives: the follow
      // may have been made meanwhile, here or from the profile.
      unawaited(_loadFollowing(_actorUrl, _actorLoadId));
    }
  }

  bool _loadingFollowing = false;

  Future<void> _loadFollowing(String actor, int loadId) async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning || _loadingFollowing) return;
    _loadingFollowing = true;
    try {
      final status = await CoreApi(config: cfg).fetchFollowingStatus(actor);
      if (!mounted || loadId != _actorLoadId) return;
      // A follow just asked for here is not taken back by a late answer.
      if (status == 'none' && _following == 'pending') return;
      setState(() => _following = status);
    } catch (_) {
      // The button stays: following twice does no harm.
    } finally {
      _loadingFollowing = false;
    }
  }

  Future<void> _loadActor() async {
    final actor = _actorUrl;
    _requestedActor = actor;
    final loadId = ++_actorLoadId;
    if (actor.isEmpty) return;
    if (_normalizeNotificationType(_activity) == 'Follow') {
      unawaited(_loadFollowing(actor, loadId));
    }
    final profile = await ActorRepository.instance.getActor(actor);
    if (!mounted || loadId != _actorLoadId || actor != _actorUrl) return;
    setState(() => _actorProfile = profile);
  }

  Map<String, dynamic> get _activity => (widget.item['activity'] is Map)
      ? (widget.item['activity'] as Map).cast<String, dynamic>()
      : const <String, dynamic>{};

  String get _actorUrl => (_activity['actor'] as String?)?.trim() ?? '';

  String _actorName() {
    final profile = _actorProfile;
    if (profile != null && profile.displayName.trim().isNotEmpty) {
      return profile.displayName.trim();
    }
    return _usernameFromActor(_actorUrl);
  }

  String _handle(String username) {
    if (username.isEmpty) return _actorUrl;
    final host = Uri.tryParse(_actorUrl)?.host ?? '';
    return host.isEmpty ? '@$username' : '@$username@$host';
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

  @override
  Widget build(BuildContext context) {
    final activity = _activity;
    final type = _normalizeNotificationType(activity);
    final label = quotesPostOf(activity, widget.appState.config?.username ?? '')
        ? context.l10n.notificationsQuote
        : _labelFor(context, type);
    final profile = _actorProfile;
    final username = profile?.preferredUsername.isNotEmpty == true
        ? profile!.preferredUsername
        : _usernameFromActor(_actorUrl);
    // A follow notification carries the followed actor as its object, so the
    // generic excerpt would repeat the local user's URL. Show the handle of
    // the account that followed instead.
    final excerpt = (type == 'Follow' || type == 'Accept' || type == 'Reject')
        ? _handle(username)
        : _notificationExcerpt(context, activity);

    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final emoji = _reactionEmoji(activity);
    void open() {
      if (type == 'Create') {
        Navigator.of(context).push(
          MaterialPageRoute(
            builder: (_) =>
                NoteDetailScreen(appState: widget.appState, activity: activity),
          ),
        );
      } else if (_isPostInteraction(type)) {
        _openInteractionPost(context, widget.appState, activity);
      } else {
        _openProfile();
      }
    }

    return _NotificationRow(
      fresh: widget.fresh,
      type: type,
      imageUrl: profile?.iconUrl ?? '',
      actorUrl: _actorUrl,
      onTap: open,
      onAvatarTap: _openProfile,
      trailing: switch (type) {
        // Nothing to offer to who is already followed.
        'Follow' when _actorUrl.isNotEmpty && _following != 'accepted' =>
          FilledButton.tonal(
            style: FilledButton.styleFrom(
              visualDensity: VisualDensity.compact,
              padding: const EdgeInsets.symmetric(horizontal: 14),
            ),
            onPressed: _following == 'pending' ? null : _followBack,
            child: Text(_following == 'pending'
                ? context.l10n.profileRequested
                : context.l10n.notificationsFollowBack),
          ),
        'Create' => _thumb(
            activity['object'] is Map ? activity['object'] as Map : const {}),
        _ when _isPostInteraction(type) =>
          _thumb(_notificationPost(activity) ?? const {}),
        _ => null,
      },
      children: [
        _NotificationTitle(name: _actorName(), ts: _ts(widget.item)),
        const SizedBox(height: 2),
        Row(
          children: [
            if (emoji.isNotEmpty) ...[
              _ReactionEmoji(emoji: emoji, tags: activity['tag']),
              const SizedBox(width: 5),
            ],
            Expanded(
              child: Text(label,
                  style: TextStyle(color: muted, fontSize: UiTokens.textLabel)),
            ),
          ],
        ),
        if (excerpt.isNotEmpty) ...[
          const SizedBox(height: 4),
          Text(
            excerpt,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: UiTokens.textBody,
              height: 1.35,
              // The words of others stand out, one's own post is a reminder.
              color: type == 'Create' ? null : muted,
            ),
          ),
        ],
        if (type == 'Create')
          TextButton(
            style: TextButton.styleFrom(
              visualDensity: VisualDensity.compact,
              padding: EdgeInsets.zero,
              alignment: Alignment.centerLeft,
            ),
            onPressed: open,
            child: Text(context.l10n.notificationsReply),
          ),
      ],
    );
  }

  Widget _thumb(Map post) =>
      _PostThumb(appState: widget.appState, post: post.cast<String, dynamic>());

  Future<void> _followBack() async {
    final messenger = ScaffoldMessenger.of(context);
    final l10n = context.l10n;
    try {
      await CoreApi(config: widget.appState.config!).follow(_actorUrl);
      if (mounted) setState(() => _following = 'pending');
      messenger.showSnackBar(
          SnackBar(content: Text(l10n.notificationsFollowedBack)));
    } catch (e) {
      messenger.showSnackBar(
          SnackBar(content: Text(l10n.notificationsFollowBackFailed('$e'))));
    }
  }

  void _openProfile() {
    if (_actorUrl.isEmpty) return;
    Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) =>
            ProfileScreen(appState: widget.appState, actorUrl: _actorUrl),
      ),
    );
  }

  String _labelFor(BuildContext context, String type) {
    return switch (type) {
      'Follow' => context.l10n.notificationsFollow,
      'Accept' => context.l10n.notificationsFollowAccepted,
      'Reject' => context.l10n.notificationsFollowRejected,
      'Like' => context.l10n.notificationsLike,
      'EmojiReact' => context.l10n.notificationsReact,
      'Announce' => context.l10n.notificationsBoost,
      'Create' => context.l10n.notificationsMentionOrReply,
      _ => context.l10n.notificationsGeneric,
    };
  }
}

class _NotificationCluster extends StatefulWidget {
  const _NotificationCluster(
      {super.key,
      required this.appState,
      required this.items,
      required this.fresh});

  final AppState appState;
  final List<Map<String, dynamic>> items;
  final bool fresh;

  @override
  State<_NotificationCluster> createState() => _NotificationClusterState();
}

class _NotificationClusterState extends State<_NotificationCluster> {
  ActorProfile? _profile;
  bool _expanded = false;
  String? _requestedActor;
  int _actorLoadId = 0;

  @override
  void initState() {
    super.initState();
    _loadActor();
  }

  @override
  void didUpdateWidget(covariant _NotificationCluster oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_actorUrl != _requestedActor) {
      _profile = null;
      _expanded = false;
      _loadActor();
    }
  }

  Future<void> _loadActor() async {
    final actor = _actorUrl;
    _requestedActor = actor;
    final loadId = ++_actorLoadId;
    if (actor.isEmpty) return;
    final profile = await ActorRepository.instance.getActor(actor);
    if (!mounted || loadId != _actorLoadId || actor != _actorUrl) return;
    setState(() => _profile = profile);
  }

  String get _actorUrl {
    final first = widget.items.first;
    final activity = (first['activity'] is Map)
        ? (first['activity'] as Map).cast<String, dynamic>()
        : const <String, dynamic>{};
    return (activity['actor'] as String?)?.trim() ?? '';
  }

  String get _name {
    final profile = _profile;
    if (profile != null && profile.displayName.trim().isNotEmpty) {
      return profile.displayName.trim();
    }
    final uri = Uri.tryParse(_actorUrl);
    if (uri == null) return _actorUrl;
    for (final seg in uri.pathSegments.reversed) {
      if (seg.trim().isNotEmpty) return seg.trim();
    }
    return _actorUrl;
  }

  String get _label {
    final first = widget.items.first;
    final activity = (first['activity'] is Map)
        ? (first['activity'] as Map).cast<String, dynamic>()
        : const <String, dynamic>{};
    return switch (_normalizeNotificationType(activity)) {
      'Like' => context.l10n.notificationsLike,
      'Announce' => context.l10n.notificationsBoost,
      'EmojiReact' => context.l10n.notificationsReact,
      _ => context.l10n.notificationsGeneric,
    };
  }

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    final first = widget.items.first['activity'];
    return _NotificationRow(
      fresh: widget.fresh,
      type: first is Map
          ? _normalizeNotificationType(first.cast<String, dynamic>())
          : '',
      imageUrl: _profile?.iconUrl ?? '',
      actorUrl: _actorUrl,
      onTap: () => setState(() => _expanded = !_expanded),
      trailing: Icon(
          _expanded ? Icons.expand_less_rounded : Icons.expand_more_rounded,
          color: muted),
      children: [
        _NotificationTitle(
          name: _name,
          ts: _ts(widget.items.first),
          count: widget.items.length,
        ),
        const SizedBox(height: 2),
        Text(_label,
            style: TextStyle(color: muted, fontSize: UiTokens.textLabel)),
        if (_expanded) ...[
          const SizedBox(height: 6),
          for (final item in widget.items) _inside(context, item, muted),
        ],
      ],
    );
  }

  Widget _inside(BuildContext context, Map<String, dynamic> item, Color muted) {
    final activity = item['activity'] is Map
        ? (item['activity'] as Map).cast<String, dynamic>()
        : const <String, dynamic>{};
    final excerpt = _notificationExcerpt(context, activity);
    final emoji = _reactionEmoji(activity);
    final ts = _ts(item);
    return InkWell(
      onTap: () => _openInteractionPost(context, widget.appState, activity),
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: 40),
        child: Row(
          children: [
            if (emoji.isNotEmpty) ...[
              _ReactionEmoji(emoji: emoji, tags: activity['tag']),
              const SizedBox(width: 6),
            ],
            Expanded(
              child: Text(
                excerpt.isEmpty ? context.l10n.notificationsGeneric : excerpt,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: UiTokens.textLabel),
              ),
            ),
            if (ts > 0) ...[
              const SizedBox(width: 8),
              Text(
                formatTimeShort(
                    context, DateTime.fromMillisecondsSinceEpoch(ts)),
                style: TextStyle(fontSize: UiTokens.textCaption, color: muted),
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _ReactionEmoji extends StatelessWidget {
  const _ReactionEmoji({required this.emoji, required this.tags});

  final String emoji;

  /// ActivityPub tags of the reaction, which carry custom emoji images.
  final Object? tags;

  @override
  Widget build(BuildContext context) {
    final text = ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 120),
      child: Text(emoji,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(fontSize: UiTokens.textLabel)),
    );
    final name = emoji.replaceAll(':', '');
    for (final custom in NoteEmoji.parseList(tags)) {
      if (custom.name.replaceAll(':', '') != name) continue;
      return networkPicture(custom.iconUrl,
          width: 18,
          height: 18,
          cacheHeight: (18 * MediaQuery.devicePixelRatioOf(context)).round(),
          semanticLabel: emoji,
          errorBuilder: (_, __, ___) => text);
    }
    return text;
  }
}

String _normalizeNotificationType(Map<String, dynamic> activity) {
  final type = (activity['type'] as String?)?.trim() ?? '';
  final inner = _extractNestedType(activity['object']);
  if (inner.isEmpty) return type;
  if (type == 'Create') {
    if (isPostType(inner)) return 'Create';
    return inner;
  }
  if (type == 'Announce') {
    const wrapped = {'Follow', 'Accept', 'Reject', 'Like', 'EmojiReact'};
    return wrapped.contains(inner) ? inner : 'Announce';
  }
  return type;
}

String _extractNestedType(dynamic obj) {
  if (obj is! Map) return '';
  final map = obj.cast<String, dynamic>();
  final type = (map['type'] as String?)?.trim() ?? '';
  if (type.isNotEmpty) return type;
  final inner = map['object'];
  if (inner is Map) return _extractNestedType(inner);
  return '';
}
