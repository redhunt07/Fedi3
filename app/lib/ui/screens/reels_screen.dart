/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:html/parser.dart' as html;
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import 'package:media_kit_video/media_kit_video.dart';
import 'package:share_plus/share_plus.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../model/ui_prefs.dart';
import '../../services/actor_repository.dart';
import '../../services/video_player.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../../state/story_seen_store.dart';
import '../utils/app_sheet.dart';
import '../widgets/account_moderation.dart';
import '../widgets/comments_panel.dart';
import '../widgets/double_tap_heart.dart';
import '../widgets/feed_order.dart';
import '../widgets/over_media.dart';
import '../widgets/reel_progress.dart';
import '../widgets/story_viewers.dart' show compactCount;
import '../theme/ui_tokens.dart';
import '../utils/media_url.dart';
import '../utils/reselect.dart';
import 'note_detail_screen.dart';
import 'profile_screen.dart';
import 'visual_feed_screen.dart';
import '../widgets/network_picture.dart';

bool get _canPublishReels => Platform.isAndroid || Platform.isIOS;

/// Full-screen vertical feed of reels: one video per page, swipe up for the
/// next, tap to mute, hold to pause, double tap to like.
///
/// The video of the visible page plays; its neighbours are opened in advance
/// so a swipe starts the next one without waiting for the network.
class ReelsScreen extends StatefulWidget {
  const ReelsScreen({
    super.key,
    required this.appState,
    this.active = true,
  });

  final AppState appState;

  /// False while another section of the shell is in front: nothing plays.
  final bool active;

  @override
  State<ReelsScreen> createState() => _ReelsScreenState();
}

class _ReelsScreenState extends State<ReelsScreen>
    with WidgetsBindingObserver, SingleTickerProviderStateMixin, ReselectAware {
  final PageController _pages = PageController();
  final List<Map<String, dynamic>> _items = [];
  final Map<String, String?> _myLike = {};
  final Map<String, int> _likeDelta = {};
  final Map<String, int> _views = {};
  final Set<String> _viewsAsked = {};
  final Set<String> _deleted = {};
  String? _cursor;
  String? _error;
  bool _loading = false;
  bool _loaded = false;
  bool _exhausted = false;
  int _index = 0;

  /// The reel where the last swipe ended. Players open and close around it, not
  /// around [_index], which changes while the page is still moving.
  int _settled = 0;
  int _generation = 0;
  late bool _muted = widget.appState.prefs.mediaMuted;
  bool _foreground = true;

  /// False in the background, where no player stays open.
  bool _awake = true;

  /// The reel whose comments are open; it keeps playing beside them.
  Map<String, dynamic>? _comments;
  late final AnimationController _panel = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 280),
    reverseDuration: UiTokens.motionBase,
  );

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && widget.active) unawaited(_load(reset: true));
    });
  }

  @override
  void didUpdateWidget(covariant ReelsScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    // A hidden section must not hold the back button.
    if (!widget.active && _comments != null) {
      _comments = null;
      _panel.value = 0;
    }
    // Opened for the first time from the navigation bar.
    if (widget.active && !oldWidget.active && !_loaded && !_loading) {
      unawaited(_load(reset: true));
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final fg = state == AppLifecycleState.resumed;
    final awake = fg || state == AppLifecycleState.inactive;
    if ((fg != _foreground || awake != _awake) && mounted) {
      setState(() {
        _foreground = fg;
        _awake = awake;
      });
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _pages.dispose();
    _panel.dispose();
    super.dispose();
  }

  @override
  void onReselect() {
    if (_comments != null) {
      unawaited(_closeComments());
    } else if (_index > 0 && _pages.hasClients) {
      _pages.jumpToPage(0);
    } else {
      unawaited(_load(reset: true));
    }
  }

  List<Map<String, dynamic>> get _visible => [
        for (final a in _items)
          if (TimelineItem.tryFromActivity(a)?.note case final note
              when !_deleted.contains(note?.id) &&
                  !ModerationStore.instance.hides(note?.attributedTo ?? ''))
            a,
      ];

  Future<void> _load({bool reset = false}) async {
    if (_loading && !reset) return;
    if (!reset && (_cursor == null || _exhausted)) return;
    final generation = ++_generation;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final cfg = widget.appState.config;
      if (cfg == null || !widget.appState.isRunning) {
        throw StateError(context.l10n.coreOffline);
      }
      final api = CoreApi(config: cfg);
      final fresh = <Map<String, dynamic>>[];
      final seen = reset
          ? <String>{}
          : {
              for (final a in _items)
                TimelineItem.tryFromActivity(a)?.note.id ?? '',
            };
      String? cursor = reset ? null : _cursor;
      final ranked = widget.appState.prefs.reelsOrder == FeedOrder.highlights;
      var pages = 0;
      // A page can hold only entries without a playable video: keep going
      // until something shows up or the timeline ends.
      do {
        final resp = await api.fetchTimeline('reels',
            cursor: cursor, limit: 20, ranked: ranked);
        if (!mounted || generation != _generation) return;
        final raw = resp['items'];
        if (raw is List) {
          for (final entry in raw.whereType<Map>()) {
            final activity = entry.cast<String, dynamic>();
            final note = TimelineItem.tryFromActivity(activity)?.note;
            if (note == null ||
                !note.isRecentReel ||
                note.attachments.isEmpty ||
                !note.attachments.first.mediaType.startsWith('video/') ||
                !seen.add(note.id)) {
              continue;
            }
            fresh.add(activity);
          }
        }
        final next = resp['next'] as String?;
        cursor = next == cursor ? null : next;
        pages++;
      } while (fresh.isEmpty && cursor != null && pages < 5);
      if (!mounted || generation != _generation) return;
      setState(() {
        if (reset) {
          _items.clear();
          _deleted.clear();
          _views.clear();
          _viewsAsked.clear();
          _index = _settled = 0;
          if (_pages.hasClients) _pages.jumpToPage(0);
        }
        _items.addAll(fresh);
        _cursor = cursor;
        _exhausted = cursor == null;
      });
    } catch (e) {
      if (mounted && generation == _generation) {
        setState(() => _error = e is StateError ? e.message : e.toString());
      }
    } finally {
      if (mounted && generation == _generation) {
        setState(() {
          _loading = false;
          _loaded = true;
        });
      }
    }
  }

  Future<void> _pickOrder() async {
    final app = widget.appState;
    final order = await showFeedOrder(context, app.prefs.reelsOrder);
    if (!mounted || order == null || order == app.prefs.reelsOrder) return;
    await app.updatePrefs((prefs) => prefs.copyWith(reelsOrder: order));
    if (mounted) await _load(reset: true);
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null ? null : CoreApi(config: cfg);
  }

  String get _selfActor {
    final cfg = widget.appState.config;
    if (cfg == null) return '';
    return '${cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';
  }

  bool _owns(Note note) {
    final cfg = widget.appState.config;
    if (cfg == null) return false;
    final anchor = cfg.anchorActorUrl;
    return note.attributedTo == _selfActor ||
        (anchor != null &&
            note.attributedTo == '$anchor/users/${cfg.username}');
  }

  Future<void> _loadMyLike(Note note) async {
    if (_myLike.containsKey(note.id)) return;
    _myLike[note.id] = null;
    try {
      final resp = await _api?.fetchMyReactions(note.id);
      final id = (resp?['like'] as String?)?.trim() ?? '';
      if (mounted && id.isNotEmpty) setState(() => _myLike[note.id] = id);
    } catch (_) {
      // Best effort: the heart simply starts empty.
    }
  }

  /// The number that came with the feed can be old: asked once for each reel
  /// that is watched.
  Future<void> _loadViews(Note note) async {
    if (!_viewsAsked.add(note.id)) return;
    try {
      final views = await _api?.fetchPostViews(note.id);
      if (mounted && views != null) {
        setState(() => _views[note.id] = views.count);
      }
    } catch (_) {
      // The number of the feed stays.
    }
  }

  Future<void> _toggleLike(Note note, {bool onlyLike = false}) async {
    final api = _api;
    if (api == null) return;
    final current = _myLike[note.id];
    final liked = current != null;
    if (liked && onlyLike) return;
    if (!onlyLike) HapticFeedback.lightImpact();
    if (liked) {
      setState(() {
        _myLike[note.id] = null;
        _likeDelta[note.id] = (_likeDelta[note.id] ?? 0) - 1;
      });
      try {
        await api.undoReaction(
            innerType: 'Like',
            objectId: note.id,
            objectActor: note.attributedTo,
            innerId: current.isEmpty ? null : current);
      } catch (e) {
        if (!mounted) return;
        setState(() {
          _myLike[note.id] = current;
          _likeDelta[note.id] = (_likeDelta[note.id] ?? 0) + 1;
        });
        _snack(context.l10n.settingsErr(e.toString()));
      }
      return;
    }
    setState(() {
      // Empty id: liked here, id not known yet.
      _myLike[note.id] = '';
      _likeDelta[note.id] = (_likeDelta[note.id] ?? 0) + 1;
    });
    try {
      await api.like(objectId: note.id, objectActor: note.attributedTo);
      final resp = await api.fetchMyReactions(note.id);
      final id = (resp['like'] as String?)?.trim() ?? '';
      if (mounted && id.isNotEmpty && _myLike[note.id] != null) {
        setState(() => _myLike[note.id] = id);
      }
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _myLike[note.id] = null;
        _likeDelta[note.id] = (_likeDelta[note.id] ?? 0) - 1;
      });
      _snack(context.l10n.settingsErr(e.toString()));
    }
  }

  void _snack(String text) {
    ScaffoldMessenger.maybeOf(context)
        ?.showSnackBar(SnackBar(content: Text(text)));
  }

  void _openComments(Map<String, dynamic> activity) {
    setState(() => _comments = activity);
    if (MediaQuery.disableAnimationsOf(context)) {
      _panel.value = 1;
    } else {
      _panel.forward();
    }
  }

  Future<void> _closeComments() async {
    FocusManager.instance.primaryFocus?.unfocus();
    await _panel.reverse();
    if (mounted) setState(() => _comments = null);
  }

  void _openThread(Map<String, dynamic> activity) {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) =>
          NoteDetailScreen(appState: widget.appState, activity: activity),
    ));
  }

  Future<void> _share(Note note) async {
    final box = context.findRenderObject() as RenderBox?;
    try {
      await SharePlus.instance.share(ShareParams(
        text: note.id,
        sharePositionOrigin:
            box == null ? null : box.localToGlobal(Offset.zero) & box.size,
      ));
    } catch (_) {
      await Clipboard.setData(ClipboardData(text: note.id));
      if (mounted) _snack(context.l10n.noteLinkCopied);
    }
  }

  Future<void> _more(Map<String, dynamic> activity, Note note) async {
    final l = context.l10n;
    final target = ModerationTarget(
      actor: note.attributedTo,
      name: _handle(note.attributedTo),
      posts: [note.id],
    );
    final action = await showAppSheet<Object>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          ListTile(
            leading: const Icon(Icons.link_rounded),
            title: Text(l.reelsCopyLink),
            onTap: () => Navigator.of(context).pop('copy'),
          ),
          if (hasRankReasons(activity))
            ListTile(
              leading: const Icon(Icons.help_outline_rounded),
              title: Text(l.rankWhy),
              onTap: () => Navigator.of(context).pop('why'),
            ),
          ListTile(
            leading: const Icon(Icons.forum_outlined),
            title: Text(l.visualDiscussion),
            onTap: () => Navigator.of(context).pop('open'),
          ),
          ListTile(
            leading: const Icon(Icons.person_outline_rounded),
            title: Text(l.reelsViewProfile),
            onTap: () => Navigator.of(context).pop('profile'),
          ),
          if (_canPublishReels && _owns(note))
            ListTile(
              leading: Icon(Icons.delete_outline_rounded,
                  color: Theme.of(context).colorScheme.error),
              title: Text(l.noteDelete,
                  style: TextStyle(color: Theme.of(context).colorScheme.error)),
              onTap: () => Navigator.of(context).pop('delete'),
            ),
          if (!_owns(note) && note.attributedTo.isNotEmpty)
            ...accountSheetTiles(context, target),
        ],
      ),
    );
    if (!mounted || action == null) return;
    switch (action) {
      case 'copy':
        await Clipboard.setData(ClipboardData(text: note.id));
        if (mounted) _snack(l.noteLinkCopied);
      case 'why':
        await showRankReasons(context, activity);
      case 'open':
        _openThread(activity);
      case 'profile':
        _openProfile(note.attributedTo);
      case 'delete':
        await _delete(note);
      case final AccountAction choice:
        await runAccountAction(context, widget.appState, choice, target);
        if (mounted) {
          setState(() => _index =
              _settled = math.min(_index, math.max(0, _visible.length - 1)));
        }
    }
  }

  static String _handle(String actor) {
    final uri = Uri.tryParse(actor);
    final user = uri?.pathSegments.lastOrNull ?? '';
    return user.isEmpty ? actor : '@$user@${uri!.host}';
  }

  void _openProfile(String actor) {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ProfileScreen(appState: widget.appState, actorUrl: actor),
    ));
  }

  Future<void> _delete(Note note) async {
    final l = context.l10n;
    final confirm = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.noteDeleteTitle),
        content: Text(l.noteDeleteHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l.noteDeleteConfirm)),
        ],
      ),
    );
    if (!mounted || confirm != true) return;
    try {
      await _api?.deleteNote(
        objectId: note.id,
        to: const ['https://www.w3.org/ns/activitystreams#Public'],
        cc: ['${note.attributedTo}/followers'],
      );
      if (!mounted) return;
      setState(() {
        _deleted.add(note.id);
        _index = _settled = math.min(_index, math.max(0, _visible.length - 1));
      });
    } catch (e) {
      if (mounted) _snack(e.toString());
    }
  }

  Future<void> _create() async {
    if (!_canPublishReels) return;
    final posted = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) => VisualComposer(appState: widget.appState, kind: 'reel'),
      ),
    );
    if (posted == true && mounted) await _load(reset: true);
  }

  /// The tray of the home dims the reels already watched.
  void _markSeen(Note note) =>
      WidgetsBinding.instance.addPostFrameCallback((_) {
        final cfg = widget.appState.config;
        unawaited(StorySeenStore.add(note.id,
            api: cfg == null ? null : CoreApi(config: cfg)));
      });

  bool _onScrollEnd(ScrollEndNotification end) {
    // It can come while the pages are being laid out.
    if (end.depth == 0) {
      scheduleMicrotask(() {
        if (mounted && _settled != _index) setState(() => _settled = _index);
      });
    }
    return false;
  }

  void _step(int delta) {
    if (!_pages.hasClients) return;
    final target =
        (_index + delta).clamp(0, math.max(0, _visible.length - 1)).toInt();
    _pages.animateToPage(target,
        duration: const Duration(milliseconds: 280),
        curve: Curves.easeOutCubic);
  }

  /// Phones fill the screen; on a wide window the reels stand in a 9:16
  /// column in the middle, and the arrow keys move between them.
  Widget _frame(Widget feed) {
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.arrowDown): () => _step(1),
        const SingleActivator(LogicalKeyboardKey.arrowUp): () => _step(-1),
        const SingleActivator(LogicalKeyboardKey.keyM): () =>
            setState(() => _muted = !_muted),
      },
      child: Focus(
        autofocus: widget.active,
        child: LayoutBuilder(builder: (context, constraints) {
          final wide = constraints.maxWidth > constraints.maxHeight * 0.8;
          if (!wide) return feed;
          return Center(
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 12),
              child: AspectRatio(
                aspectRatio: 9 / 16,
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(UiTokens.radiusCardSm),
                  child: MediaQuery.removePadding(
                    context: context,
                    removeTop: true,
                    removeBottom: true,
                    child: feed,
                  ),
                ),
              ),
            ),
          );
        }),
      ),
    );
  }

  /// The feed with its comments: on a phone it shrinks at the top and they rise
  /// below, on a wide window they come in on the right. The video is only moved
  /// and scaled, never laid out again.
  Widget _withComments(Widget feed) => LayoutBuilder(
        builder: (context, constraints) {
          final size = constraints.biggest;
          final wide = size.width >= 760;
          const scale = 0.36;
          const side = 400.0;
          final top = wide ? 0.0 : MediaQuery.viewPaddingOf(context).top;
          final activity = _comments;
          final note = activity == null
              ? null
              : TimelineItem.tryFromActivity(activity)?.note;
          final panel = activity == null || note == null
              ? null
              : Positioned(
                  right: 0,
                  bottom: 0,
                  width: wide ? side : size.width,
                  height: wide
                      ? size.height
                      : size.height * (1 - scale) - top - UiTokens.gapSm,
                  child: SlideTransition(
                    position: _panel.drive(
                      Tween(
                        begin: wide ? const Offset(1, 0) : const Offset(0, 1),
                        end: Offset.zero,
                      ).chain(CurveTween(curve: Curves.easeOutCubic)),
                    ),
                    child: ClipRRect(
                      borderRadius: wide
                          ? BorderRadius.zero
                          : const BorderRadius.vertical(
                              top: Radius.circular(UiTokens.radiusCard)),
                      child: CommentsPanel(
                        key: ValueKey(note.id),
                        appState: widget.appState,
                        note: note,
                        onClose: _closeComments,
                        onOpenThread: () => _openThread(activity),
                      ),
                    ),
                  ),
                );
          return Stack(
            fit: StackFit.expand,
            children: [
              AnimatedBuilder(
                animation: _panel,
                child: IgnorePointer(ignoring: panel != null, child: feed),
                builder: (context, child) {
                  final t = Curves.easeOutCubic.transform(_panel.value);
                  final by = 1 - (1 - scale) * t;
                  return Transform(
                    alignment: Alignment.topCenter,
                    transform: wide
                        ? Matrix4.translationValues(-side / 2 * t, 0, 0)
                        : (Matrix4.translationValues(0, top * t, 0)
                          ..scaleByDouble(by, by, 1, 1)),
                    child: child,
                  );
                },
              ),
              if (panel != null) ...[
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  excludeFromSemantics: true,
                  onTap: _closeComments,
                ),
                panel,
              ],
            ],
          );
        },
      );

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final items = _visible;
    // Another page or a sheet in front stops the sound; the comments do not.
    final playing = widget.active &&
        _foreground &&
        (ModalRoute.isCurrentOf(context) ?? true);
    final open = widget.active && _awake;
    final topInset = MediaQuery.viewPaddingOf(context).top;
    return PopScope(
        canPop: _comments == null,
        onPopInvokedWithResult: (didPop, _) {
          if (!didPop && _comments != null) unawaited(_closeComments());
        },
        child: AnnotatedRegion<SystemUiOverlayStyle>(
          value: SystemUiOverlayStyle.light,
          child: Scaffold(
            backgroundColor: Colors.black,
            body: Stack(
              fit: StackFit.expand,
              children: [
                if (items.isEmpty && !_loading && !_loaded)
                  const SizedBox.shrink()
                else if (items.isEmpty)
                  _EmptyReels(
                    loading: _loading,
                    error: _error,
                    canCreate: _canPublishReels && widget.appState.isRunning,
                    onCreate: _create,
                    onRetry: () => _load(reset: true),
                  )
                else
                  _withComments(_frame(RefreshIndicator(
                    color: Colors.white,
                    backgroundColor: Colors.black87,
                    edgeOffset: topInset + 48,
                    onRefresh: () => _load(reset: true),
                    child: NotificationListener<ScrollEndNotification>(
                        onNotification: _onScrollEnd,
                        child: PageView.builder(
                          controller: _pages,
                          scrollDirection: Axis.vertical,
                          // Keeps the next reel built, so its video is already open.
                          allowImplicitScrolling: true,
                          physics: const _ReelPhysics(),
                          itemCount: items.length,
                          onPageChanged: (index) {
                            setState(() => _index = index);
                            if (index >= items.length - 3) unawaited(_load());
                          },
                          itemBuilder: (context, index) {
                            final activity = items[index];
                            final note =
                                TimelineItem.tryFromActivity(activity)!.note;
                            unawaited(_loadMyLike(note));
                            if (playing && index == _index) {
                              _markSeen(note);
                              unawaited(_loadViews(note));
                            }
                            return _ReelPage(
                              key: ValueKey(note.id),
                              appState: widget.appState,
                              activity: activity,
                              note: note,
                              playing: playing && index == _index,
                              preload: open &&
                                  (index == _index ||
                                      (index - _settled).abs() <= 1),
                              moving: _settled != _index,
                              bare: _comments != null,
                              muted: _muted,
                              liked: _myLike[note.id] != null,
                              likeCount: math.max(
                                  0,
                                  _likeCountOf(activity) +
                                      (_likeDelta[note.id] ?? 0)),
                              views: _views[note.id] ?? note.viewCount,
                              self: _owns(note),
                              onToggleMute: () =>
                                  setState(() => _muted = !_muted),
                              onLike: () => _toggleLike(note),
                              onDoubleTapLike: () =>
                                  _toggleLike(note, onlyLike: true),
                              onComments: () => _openComments(activity),
                              onShare: () => _share(note),
                              onMore: () => _more(activity, note),
                              onProfile: () => _openProfile(note.attributedTo),
                            );
                          },
                        )),
                  ))),
                // Title bar floating over the video.
                if (_comments == null)
                  Positioned(
                    top: 0,
                    left: 0,
                    right: 0,
                    child: Padding(
                      padding: EdgeInsets.fromLTRB(4, topInset + 4, 4, 18),
                      child: OverMedia(
                          child: Row(
                        children: [
                          if (Navigator.of(context).canPop())
                            const BackButton(color: Colors.white)
                          else
                            const SizedBox(width: 12),
                          Text(
                            l.reelsTitle,
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: UiTokens.textDisplay,
                              fontWeight: FontWeight.w800,
                              letterSpacing: -0.3,
                            ),
                          ),
                          const Spacer(),
                          if (_loading && items.isNotEmpty)
                            const Padding(
                              padding: EdgeInsets.only(right: 12),
                              child: SizedBox(
                                width: 18,
                                height: 18,
                                child: CircularProgressIndicator(
                                    strokeWidth: 2, color: Colors.white70),
                              ),
                            ),
                          IconButton(
                            tooltip: l.feedOrder,
                            color: Colors.white,
                            onPressed: _pickOrder,
                            icon: Icon(widget.appState.prefs.reelsOrder.icon,
                                size: 26),
                          ),
                          if (_canPublishReels && widget.appState.isRunning)
                            IconButton(
                              tooltip: l.visualNewReel,
                              color: Colors.white,
                              onPressed: _create,
                              icon: const Icon(Icons.photo_camera_outlined,
                                  size: 26),
                            ),
                        ],
                      )),
                    ),
                  ),
              ],
            ),
          ),
        ));
  }
}

/// Settles on the next reel sooner than a page of the system, without bouncing.
class _ReelPhysics extends PageScrollPhysics {
  const _ReelPhysics({super.parent});

  @override
  _ReelPhysics applyTo(ScrollPhysics? ancestor) =>
      _ReelPhysics(parent: buildParent(ancestor));

  @override
  SpringDescription get spring =>
      SpringDescription.withDampingRatio(mass: 0.5, stiffness: 220, ratio: 1.1);
}

int _likeCountOf(Map<String, dynamic> activity) {
  final list = activity['fedi3ReactionCounts'];
  if (list is! List) return 0;
  var likes = 0;
  for (final it in list.whereType<Map>()) {
    if (it['type'] != 'Like') continue;
    final c = it['count'];
    likes += c is num ? c.toInt() : int.tryParse('$c') ?? 0;
  }
  return likes;
}

String _compact(BuildContext context, int value) {
  if (value <= 0) return '';
  return NumberFormat.compact(
          locale: Localizations.localeOf(context).toLanguageTag())
      .format(value);
}

class _EmptyReels extends StatelessWidget {
  const _EmptyReels({
    required this.loading,
    required this.error,
    required this.canCreate,
    required this.onCreate,
    required this.onRetry,
  });

  final bool loading;
  final String? error;
  final bool canCreate;
  final VoidCallback onCreate;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    if (loading) {
      return const Center(
          child: CircularProgressIndicator(color: Colors.white70));
    }
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 84,
              height: 84,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(color: Colors.white54, width: 2),
              ),
              child: const Icon(Icons.slow_motion_video_rounded,
                  color: Colors.white, size: 42),
            ),
            const SizedBox(height: 18),
            Text(
              error ?? l.reelsEmpty,
              textAlign: TextAlign.center,
              style: const TextStyle(
                  color: Colors.white,
                  fontSize: UiTokens.textSection,
                  fontWeight: FontWeight.w700),
            ),
            if (error == null) ...[
              const SizedBox(height: 8),
              Text(
                l.reelsEmptyHint,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white70),
              ),
            ],
            const SizedBox(height: 20),
            if (canCreate && error == null)
              FilledButton.icon(
                style: FilledButton.styleFrom(
                  backgroundColor: Colors.white,
                  foregroundColor: Colors.black,
                ),
                onPressed: onCreate,
                icon: const Icon(Icons.add_rounded),
                label: Text(l.reelsCreate),
              )
            else
              OutlinedButton.icon(
                style: OutlinedButton.styleFrom(
                  foregroundColor: Colors.white,
                  side: const BorderSide(color: Colors.white54),
                ),
                onPressed: onRetry,
                icon: const Icon(Icons.refresh_rounded),
                label: Text(l.timelineRefreshTitle),
              ),
          ],
        ),
      ),
    );
  }
}

/// One reel: the looping video with its caption, author and actions.
class _ReelPage extends StatefulWidget {
  const _ReelPage({
    super.key,
    required this.appState,
    required this.activity,
    required this.note,
    required this.playing,
    required this.preload,
    required this.moving,
    required this.bare,
    required this.muted,
    required this.liked,
    required this.likeCount,
    required this.views,
    required this.self,
    required this.onToggleMute,
    required this.onLike,
    required this.onDoubleTapLike,
    required this.onComments,
    required this.onShare,
    required this.onMore,
    required this.onProfile,
  });

  final AppState appState;
  final Map<String, dynamic> activity;
  final Note note;
  final bool playing;

  /// In front or next to it: its player is open.
  final bool preload;

  /// A swipe between two reels is going on.
  final bool moving;

  /// Shrunk above the comments: the video alone.
  final bool bare;
  final bool muted;
  final bool liked;
  final int likeCount;

  /// People who watched it, null while unknown.
  final int? views;
  final bool self;
  final VoidCallback onToggleMute;
  final VoidCallback onLike;
  final VoidCallback onDoubleTapLike;
  final VoidCallback onComments;
  final VoidCallback onShare;
  final VoidCallback onMore;
  final VoidCallback onProfile;

  @override
  State<_ReelPage> createState() => _ReelPageState();
}

class _ReelPageState extends State<_ReelPage>
    with SingleTickerProviderStateMixin {
  Player? _player;
  VideoController? _controller;
  final List<StreamSubscription<dynamic>> _subs = [];
  bool _hasFrame = false;
  bool _buffering = false;
  bool _held = false;

  /// Watched and left: it goes back to its beginning.
  bool _rewind = false;
  bool _revealed = false;
  bool _captionOpen = false;
  late final AnimationController _muteBadge = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 900),
  );

  String get _url => resolveLocalMediaUrl(
      widget.appState.config, widget.note.attachments.first.url);

  bool get _blocked => widget.note.sensitive && !_revealed;

  @override
  void initState() {
    super.initState();
    _sync();
  }

  @override
  void didUpdateWidget(covariant _ReelPage oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.playing != widget.playing ||
        oldWidget.preload != widget.preload ||
        oldWidget.muted != widget.muted) {
      _sync();
    }
    if (widget.playing) {
      _rewind = false;
    } else if (oldWidget.playing) {
      _rewind = true;
    }
    if (_rewind && !widget.moving) {
      // A reel watched again starts from the beginning. Not before it is out of
      // sight, where the jump would show.
      _rewind = false;
      unawaited(_player?.seek(Duration.zero));
    }
  }

  /// Opens the player when this page is near, plays it when it is in front.
  void _sync() {
    if ((widget.preload || widget.playing) && !_blocked) {
      _ensurePlayer();
    } else {
      _closePlayer();
    }
    final player = _player;
    if (player == null) return;
    unawaited(player.setVolume(widget.muted ? 0 : 100));
    if (widget.playing && !_held && !_blocked) {
      unawaited(player.play());
    } else {
      unawaited(player.pause());
    }
  }

  void _ensurePlayer() {
    if (_player != null) return;
    final player = createVideoPlayer(
      configuration: const PlayerConfiguration(bufferSize: 8 * 1024 * 1024),
    );
    _player = player;
    _controller = VideoController(player);
    _subs
      ..add(player.stream.width.listen((w) {
        if (!_hasFrame && (w ?? 0) > 0 && mounted) {
          setState(() => _hasFrame = true);
        }
      }))
      ..add(player.stream.buffering.listen((v) {
        if (mounted && v != _buffering) setState(() => _buffering = v);
      }));
    unawaited(() async {
      try {
        await player.setPlaylistMode(PlaylistMode.single);
        await player.setVolume(widget.muted ? 0 : 100);
        await player.open(Media(_url), play: widget.playing && !_held);
      } catch (_) {
        // The poster stays up; the user can swipe on.
      }
    }());
  }

  /// Back to the poster; it is always called while the page is being rebuilt.
  void _closePlayer() {
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    _subs.clear();
    unawaited(_player?.dispose());
    _player = null;
    _controller = null;
    _hasFrame = false;
    _buffering = false;
  }

  @override
  void dispose() {
    _closePlayer();
    _muteBadge.dispose();
    super.dispose();
  }

  void _tap() {
    if (_blocked) return;
    widget.onToggleMute();
    _muteBadge.forward(from: 0);
  }

  void _hold(bool held) {
    if (_blocked) return;
    setState(() => _held = held);
    _sync();
  }

  @override
  Widget build(BuildContext context) {
    final note = widget.note;
    final caption = html.parseFragment(note.contentHtml).text?.trim() ?? '';
    final bottomInset = MediaQuery.viewPaddingOf(context).bottom;
    final poster = thumbUrl(_url);
    final controller = _controller;
    return LayoutBuilder(builder: (context, constraints) {
      return Stack(
        fit: StackFit.expand,
        children: [
          const ColoredBox(color: Colors.black),
          if (!_blocked && controller != null)
            Video(
              controller: controller,
              fit: BoxFit.cover,
              fill: Colors.black,
              controls: NoVideoControls,
            ),
          if (!_hasFrame || _blocked)
            networkPicture(
              poster,
              fit: BoxFit.cover,
              cacheWidth: 720,
              errorBuilder: (_, __, ___) => const SizedBox.shrink(),
            ),
          if (_blocked)
            _SensitiveCover(onReveal: () {
              setState(() => _revealed = true);
              _sync();
            }),
          if (_buffering && widget.playing && !_blocked)
            const Center(
              child: SizedBox(
                width: 36,
                height: 36,
                child: CircularProgressIndicator(
                    strokeWidth: 2.5, color: Colors.white70),
              ),
            ),
          // Gestures over the whole video.
          if (!_blocked)
            DoubleTapHeart(
              size: 110,
              onLike: widget.onDoubleTapLike,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: _tap,
                onLongPressStart: (_) => _hold(true),
                onLongPressEnd: (_) => _hold(false),
                onLongPressCancel: () => _hold(false),
                child: const SizedBox.expand(),
              ),
            ),
          // Mute / unmute feedback in the middle.
          Center(
            child: IgnorePointer(
              child: AnimatedBuilder(
                animation: _muteBadge,
                builder: (context, _) {
                  final t = _muteBadge.value;
                  if (t == 0 || t == 1) return const SizedBox.shrink();
                  final opacity = t < 0.7 ? 1.0 : (1 - (t - 0.7) / 0.3);
                  return Opacity(
                    opacity: opacity.clamp(0, 1),
                    child: Container(
                      padding: const EdgeInsets.all(16),
                      decoration: const BoxDecoration(
                        color: Color(0x99000000),
                        shape: BoxShape.circle,
                      ),
                      child: Icon(
                        widget.muted
                            ? Icons.volume_off_rounded
                            : Icons.volume_up_rounded,
                        color: Colors.white,
                        size: 30,
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
          // Caption and actions hide while the reel is held.
          AnimatedOpacity(
            opacity: _held || widget.bare ? 0 : 1,
            duration: const Duration(milliseconds: 180),
            child: IgnorePointer(
              ignoring: _held || widget.bare,
              child: OverMedia(
                  child: Stack(
                fit: StackFit.expand,
                children: [
                  Positioned(
                    left: 14,
                    right: 76,
                    bottom: 18 + bottomInset,
                    child: _ReelInfo(
                      actor: note.attributedTo,
                      caption: caption,
                      views: widget.views,
                      self: widget.self,
                      appState: widget.appState,
                      expanded: _captionOpen,
                      onToggleCaption: () =>
                          setState(() => _captionOpen = !_captionOpen),
                      onProfile: widget.onProfile,
                    ),
                  ),
                  Positioned(
                    right: 6,
                    bottom: 14 + bottomInset,
                    child: _ReelActions(
                      liked: widget.liked,
                      likeCount: widget.likeCount,
                      muted: widget.muted,
                      onLike: widget.onLike,
                      onComments: widget.onComments,
                      onShare: widget.onShare,
                      onMore: widget.onMore,
                      onToggleMute: () {
                        widget.onToggleMute();
                        _muteBadge.forward(from: 0);
                      },
                    ),
                  ),
                ],
              )),
            ),
          ),
          if (_player case final player? when !_blocked && !widget.bare)
            Positioned(
              left: 0,
              right: 0,
              bottom: bottomInset,
              child: ReelProgress(key: ObjectKey(player), player: player),
            ),
        ],
      );
    });
  }
}

class _SensitiveCover extends StatelessWidget {
  const _SensitiveCover({required this.onReveal});

  final VoidCallback onReveal;

  @override
  Widget build(BuildContext context) {
    return ColoredBox(
      color: const Color(0xCC000000),
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.visibility_off_outlined,
                color: Colors.white, size: 40),
            const SizedBox(height: 12),
            Text(
              context.l10n.composeSensitiveMediaTitle,
              style: const TextStyle(
                  color: Colors.white, fontWeight: FontWeight.w600),
            ),
            const SizedBox(height: 16),
            OutlinedButton(
              style: OutlinedButton.styleFrom(
                foregroundColor: Colors.white,
                side: const BorderSide(color: Colors.white70),
              ),
              onPressed: onReveal,
              child: Text(context.l10n.reelsShowSensitive),
            ),
          ],
        ),
      ),
    );
  }
}

class _ReelInfo extends StatefulWidget {
  const _ReelInfo({
    required this.actor,
    required this.caption,
    required this.views,
    required this.self,
    required this.appState,
    required this.expanded,
    required this.onToggleCaption,
    required this.onProfile,
  });

  final String actor;
  final String caption;
  final int? views;
  final bool self;
  final AppState appState;
  final bool expanded;
  final VoidCallback onToggleCaption;
  final VoidCallback onProfile;

  @override
  State<_ReelInfo> createState() => _ReelInfoState();
}

class _ReelInfoState extends State<_ReelInfo> {
  ActorProfile? _profile;

  /// none, pending, accepted; null while unknown.
  String? _follow;
  bool _following = false;

  @override
  void initState() {
    super.initState();
    unawaited(ActorRepository.instance.getActor(widget.actor).then((p) {
      if (mounted) setState(() => _profile = p);
    }).catchError((_) {}));
    final cfg = widget.appState.config;
    if (!widget.self && cfg != null && widget.appState.isRunning) {
      unawaited(
          CoreApi(config: cfg).fetchFollowingStatus(widget.actor).then((s) {
        if (mounted) setState(() => _follow = s);
      }).catchError((_) {}));
    }
  }

  Future<void> _followNow() async {
    final cfg = widget.appState.config;
    if (cfg == null || _following) return;
    setState(() => _following = true);
    try {
      await CoreApi(config: cfg).follow(widget.actor);
      if (mounted) setState(() => _follow = 'pending');
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.maybeOf(context)?.showSnackBar(
            SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
      }
    } finally {
      if (mounted) setState(() => _following = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final profile = _profile;
    final handle = (profile?.preferredUsername.isNotEmpty ?? false)
        ? profile!.preferredUsername
        : _handleOf(widget.actor);
    final icon = profile?.iconUrl ?? '';
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            GestureDetector(
              onTap: widget.onProfile,
              child: Container(
                padding: const EdgeInsets.all(1.5),
                decoration: const BoxDecoration(
                    shape: BoxShape.circle, color: Colors.white),
                child: CircleAvatar(
                  radius: 16,
                  backgroundColor: Colors.grey.shade800,
                  backgroundImage: icon.isEmpty
                      ? null
                      : sizedNetworkImage(context, icon, 32),
                  child: icon.isEmpty
                      ? Text(
                          handle.isEmpty
                              ? '?'
                              : handle.characters.first.toUpperCase(),
                          style: const TextStyle(color: Colors.white),
                        )
                      : null,
                ),
              ),
            ),
            const SizedBox(width: 10),
            Flexible(
              child: GestureDetector(
                onTap: widget.onProfile,
                child: Text(
                  handle,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: Colors.white,
                    fontWeight: FontWeight.w700,
                    fontSize: UiTokens.textBody,
                  ),
                ),
              ),
            ),
            if (!widget.self && _follow == 'none') ...[
              const SizedBox(width: 10),
              OutlinedButton(
                style: OutlinedButton.styleFrom(
                  foregroundColor: Colors.white,
                  side: const BorderSide(color: Colors.white70),
                  minimumSize: const Size(0, 30),
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  visualDensity: VisualDensity.compact,
                  shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(UiTokens.radiusSm)),
                ),
                onPressed: _following ? null : _followNow,
                child: Text(context.l10n.reelsFollow,
                    style: const TextStyle(fontWeight: FontWeight.w700)),
              ),
            ],
          ],
        ),
        if (widget.caption.isNotEmpty) ...[
          const SizedBox(height: 10),
          GestureDetector(
            onTap: widget.onToggleCaption,
            child: AnimatedSize(
              duration: const Duration(milliseconds: 200),
              alignment: Alignment.bottomLeft,
              child: ConstrainedBox(
                constraints: BoxConstraints(
                  maxHeight: widget.expanded
                      ? MediaQuery.sizeOf(context).height * 0.4
                      : double.infinity,
                ),
                child: SingleChildScrollView(
                  physics: widget.expanded
                      ? null
                      : const NeverScrollableScrollPhysics(),
                  child: Text(
                    widget.caption,
                    maxLines: widget.expanded ? null : 2,
                    overflow: widget.expanded
                        ? TextOverflow.visible
                        : TextOverflow.ellipsis,
                    style: const TextStyle(
                      color: Colors.white,
                      fontSize: UiTokens.textLabel,
                      height: 1.3,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
        // Nobody yet: only the author is told.
        if (widget.views case final views? when views > 0 || widget.self) ...[
          const SizedBox(height: 10),
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.play_arrow_outlined,
                  color: Colors.white, size: 19),
              const SizedBox(width: 4),
              Flexible(
                child: Text(
                  context.l10n.reelsViews(views, compactCount(context, views)),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    color: Colors.white,
                    fontSize: UiTokens.textMeta,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
            ],
          ),
        ],
      ],
    );
  }
}

String _handleOf(String actor) {
  final uri = Uri.tryParse(actor);
  if (uri == null || uri.pathSegments.isEmpty) return actor;
  return uri.pathSegments.last;
}

class _ReelActions extends StatelessWidget {
  const _ReelActions({
    required this.liked,
    required this.likeCount,
    required this.muted,
    required this.onLike,
    required this.onComments,
    required this.onShare,
    required this.onMore,
    required this.onToggleMute,
  });

  final bool liked;
  final int likeCount;
  final bool muted;
  final VoidCallback onLike;
  final VoidCallback onComments;
  final VoidCallback onShare;
  final VoidCallback onMore;
  final VoidCallback onToggleMute;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        _ActionButton(
          tooltip: l.reelsLike,
          label: _compact(context, likeCount),
          onTap: onLike,
          child: AnimatedSwitcher(
            duration: const Duration(milliseconds: 220),
            transitionBuilder: (child, animation) => ScaleTransition(
              scale: Tween<double>(begin: 0.6, end: 1).animate(
                  CurvedAnimation(parent: animation, curve: Curves.elasticOut)),
              child: child,
            ),
            child: Icon(
              liked ? Icons.favorite_rounded : Icons.favorite_border_rounded,
              key: ValueKey(liked),
              color: liked ? const Color(UiTokens.like) : Colors.white,
              size: 30,
            ),
          ),
        ),
        _ActionButton(
          tooltip: l.reelsComments,
          onTap: onComments,
          child: const Icon(Icons.mode_comment_outlined,
              color: Colors.white, size: 28),
        ),
        _ActionButton(
          tooltip: l.reelsShare,
          onTap: onShare,
          child: Transform.rotate(
            angle: -0.45,
            child:
                const Icon(Icons.send_outlined, color: Colors.white, size: 27),
          ),
        ),
        _ActionButton(
          tooltip: muted ? l.reelsUnmute : l.reelsMute,
          onTap: onToggleMute,
          child: Icon(
            muted ? Icons.volume_off_rounded : Icons.volume_up_rounded,
            color: Colors.white,
            size: 26,
          ),
        ),
        _ActionButton(
          tooltip: l.reelsMore,
          onTap: onMore,
          child: const Icon(Icons.more_horiz_rounded,
              color: Colors.white, size: 28),
        ),
      ],
    );
  }
}

class _ActionButton extends StatelessWidget {
  const _ActionButton({
    required this.tooltip,
    required this.onTap,
    required this.child,
    this.label = '',
  });

  final String tooltip;
  final VoidCallback onTap;
  final Widget child;
  final String label;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: tooltip,
      child: InkResponse(
        onTap: onTap,
        radius: 28,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              child,
              if (label.isNotEmpty) ...[
                const SizedBox(height: 3),
                Text(
                  label,
                  style: const TextStyle(
                    color: Colors.white,
                    fontSize: UiTokens.textCaption,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
