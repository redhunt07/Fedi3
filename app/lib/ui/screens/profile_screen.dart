/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../services/app_activity.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../../state/note_edits.dart';
import '../../state/pinned_posts.dart';
import '../widgets/followed_feeds_actions.dart';
import '../widgets/account_moderation.dart';
import '../widgets/network_error_card.dart';
import '../widgets/over_media.dart';
import '../widgets/story_viewers.dart' show compactCount;
import '../widgets/collapsing_header.dart';
import '../widgets/profile_header.dart';
import '../widgets/skeleton.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/timeline_activity_card.dart';
import '../theme/accent.dart';
import '../theme/ui_tokens.dart';
import '../utils/media_url.dart';
import '../utils/post_layout.dart';
import '../utils/reselect.dart';
import '../utils/visible_polling.dart';
import 'chat_thread_screen.dart';
import 'invite_screen.dart';
import 'media_viewer_screen.dart';
import 'profile_edit_screen.dart';
import 'relations_screen.dart';
import '../widgets/network_picture.dart';

class ProfileScreen extends StatefulWidget {
  const ProfileScreen(
      {super.key,
      required this.appState,
      required this.actorUrl,
      this.onOpenSettings});

  final AppState appState;
  final String actorUrl;

  /// Present only for the signed-in account: opens the settings page.
  final VoidCallback? onOpenSettings;

  @override
  State<ProfileScreen> createState() => _ProfileScreenState();
}

class _ProfileScreenState extends State<ProfileScreen>
    with VisiblePolling, SingleTickerProviderStateMixin, ReselectAware {
  late final TabController _tabs = TabController(length: 3, vsync: this);
  final _nested = GlobalKey<NestedScrollViewState>();
  final _outer = ScrollController();

  /// Pages loaded in a row without a post for the tab in front.
  int _autoPages = 0;
  static const _maxAutoPages = 3;
  bool _openingChat = false;

  @override
  void onReselect() {
    final view = _nested.currentState;
    if (view == null) return;
    if (view.innerController.hasClients) view.innerController.jumpTo(0);
    unawaited(scrollToStart(view.outerController));
  }

  @override
  void onVisibleAgain() {
    _refreshRelations();
  }

  ActorProfile? _profile;
  String? _error;
  bool _loading = false;

  /// The first load and the ones asked for with the button show a spinner.
  bool _showLoading = false;
  bool _pagesLoaded = false;
  List<Map<String, dynamic>> _outbox = const [];

  /// Above the other posts, which do not show them again.
  List<Map<String, dynamic>> _pinned = const [];
  String? _outboxNext;
  bool _loadingMore = false;
  String _followingStatus = 'none';
  bool _followsYou = false;
  bool _followBusy = false;
  int? _followersCount;
  int? _followingCount;
  StreamSubscription<CoreEvent>? _accountEvents;
  Timer? _accountDebounce;
  Timer? _followPoll;
  Timer? _relationsPoll;
  StreamSubscription<bool>? _activity;
  bool _refreshingRelations = false;

  @override
  void initState() {
    super.initState();
    _load();
    _coreRunning = widget.appState.isRunning;
    _followCoreEvents();
    widget.appState.addListener(_onCoreState);
    ModerationStore.instance.addListener(_onModeration);
    PinnedPosts.instance.addListener(_onPinned);
    unawaited(_loadModeration());
    _relationsPoll =
        visiblePeriodic(const Duration(seconds: 30), () => _refreshRelations());
    _activity = AppActivity.changes.listen((active) {
      if (active && mounted) _refreshRelations();
    });
  }

  void _followCoreEvents() {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    _accountEvents?.cancel();
    _accountEvents = CoreEventStream(config: cfg).stream().listen((event) {
      if (!const {'account', 'timeline', 'inbox', 'outbox'}
              .contains(event.kind) ||
          !mounted ||
          !AppActivity.foreground) {
        return;
      }
      _scheduleRefresh(_profile != null &&
          _isSelf(_profile!) &&
          (event.kind == 'account' || event.kind == 'outbox'));
    }, onError: (_) {});
  }

  late bool _coreRunning;

  /// A load that began before the core answered is done again when it ends.
  bool _loadAgain = false;

  /// The page can be built while the core is still starting, as it is right
  /// after a switch of account. What was read then can be an error, or a
  /// profile out of the cache with no posts and no counts: all of it is read
  /// again once the core answers, and its events are followed from there on.
  void _onCoreState() {
    final running = widget.appState.isRunning;
    if (running == _coreRunning) return;
    _coreRunning = running;
    if (!running || !mounted) return;
    _followCoreEvents();
    if (_loading) {
      _loadAgain = true;
    } else {
      unawaited(_load(refresh: _profile != null && _error == null));
    }
  }

  @override
  void dispose() {
    widget.appState.removeListener(_onCoreState);
    _accountEvents?.cancel();
    _accountDebounce?.cancel();
    _followPoll?.cancel();
    _relationsPoll?.cancel();
    _activity?.cancel();
    ModerationStore.instance.removeListener(_onModeration);
    PinnedPosts.instance.removeListener(_onPinned);
    _tabs.dispose();
    _outer.dispose();
    super.dispose();
  }

  void _onModeration() {
    if (mounted) setState(() {});
  }

  void _onPinned() {
    final profile = _profile;
    if (profile != null && _isSelf(profile)) unawaited(_loadPinned(profile));
  }

  /// Best effort: a page is complete also without its pinned posts.
  Future<void> _loadPinned(ActorProfile profile, {bool refresh = false}) async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    final api = CoreApi(config: cfg);
    final own = _isSelf(profile);
    try {
      if (own && refresh) await PinnedPosts.instance.load(api, refresh: true);
      final ids = own ? PinnedPosts.instance.ids : null;
      final found = await ActorRepository.instance
          .fetchPinned(profile, ids: ids, known: api.fetchCachedObject);
      final posts = await api.hydrateProfilePosts(found);
      if (!mounted || (own && !identical(ids, PinnedPosts.instance.ids))) {
        return;
      }
      setState(() => _pinned = posts);
    } catch (_) {}
  }

  /// Best effort: without the lists the menu still offers to block or mute.
  Future<void> _loadModeration() async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    try {
      await ModerationStore.instance.load(CoreApi(config: cfg));
    } catch (_) {}
  }

  /// Every post that reaches the core sends an event, whoever wrote it. The
  /// page follows its own changes at once, and the others once a minute.
  void _scheduleRefresh(bool now) {
    if (_accountDebounce?.isActive ?? false) {
      if (!now) return;
      _accountDebounce!.cancel();
    }
    final wait = _refreshEvery - DateTime.now().difference(_loadedAt);
    _accountDebounce =
        Timer(now || wait < _refreshDebounce ? _refreshDebounce : wait, () {
      if (mounted && !_loading && AppActivity.foreground) {
        unawaited(_load(refresh: true));
      }
    });
  }

  static const _refreshDebounce = Duration(milliseconds: 300);
  static const _refreshEvery = Duration(minutes: 1);
  DateTime _loadedAt = DateTime.now();

  /// A [refresh] works behind the page: no spinner, and what is shown stays
  /// until the new content is complete.
  Future<void> _load({bool refresh = false}) async {
    _loadedAt = DateTime.now();
    if (refresh) {
      _loading = true;
    } else {
      setState(() {
        _loading = _showLoading = true;
        _pagesLoaded = false;
        _error = null;
      });
    }
    try {
      final p = refresh
          ? await ActorRepository.instance.refreshActor(widget.actorUrl)
          : await ActorRepository.instance.getActor(widget.actorUrl);
      if (!mounted) return;
      if (refresh && p == null) return;
      setState(() => _profile = p);
      unawaited(_refreshRelations());
      if (p != null) {
        unawaited(_loadPinned(p, refresh: true));
        final cached = await _cachedActorActivities(p.id);
        if (!mounted) return;
        // Show persisted content even when the remote server is unavailable.
        if (!refresh || p.outbox.isEmpty) setState(() => _outbox = cached);
        if (p.outbox.isEmpty) return;
        final page = await ActorRepository.instance.fetchOutboxPage(p.outbox,
            limit: 20, config: widget.appState.config);
        if (!mounted) return;
        final remote = await _complete(page.items
            .where((a) => _sameActor(_activityActor(a), p.id))
            .toList());
        if (!mounted) return;
        final merged = <Map<String, dynamic>>[];
        final seen = <String>{};
        for (final a in [...remote, ...cached]) {
          final id =
              _noteMap(a)?['id']?.toString() ?? a['id']?.toString() ?? '';
          if (id.isNotEmpty && !seen.add(id)) continue;
          merged.add(a);
        }
        // Older pages already opened stay in place.
        final paged = refresh && _pagesLoaded;
        if (paged) {
          final dates = remote.map(_published).toList()..sort();
          merged.addAll(_outbox.where((a) =>
              (dates.isEmpty || _published(a).compareTo(dates.first) < 0) &&
              seen.add(_noteMap(a)?['id']?.toString() ?? '${a['id']}')));
        }
        merged.sort((a, b) => _published(b).compareTo(_published(a)));
        setState(() {
          _outbox = merged;
          if (!paged) _outboxNext = page.next;
        });
      }
    } catch (e) {
      if (!mounted || refresh) return;
      setState(() => _error = e.toString());
    } finally {
      _loading = false;
      if (mounted && !refresh) setState(() => _showLoading = false);
      if (_loadAgain && mounted) {
        _loadAgain = false;
        unawaited(_load(refresh: _profile != null && _error == null));
      }
    }
  }

  Future<void> _refreshRelations() async {
    final p = _profile;
    if (p == null || _refreshingRelations || !widget.appState.isRunning) return;
    _refreshingRelations = true;
    Future<void> count(String url, bool followers) async {
      if (url.isEmpty) return;
      try {
        final value = await ActorRepository.instance
            .fetchCollectionCount(url, config: widget.appState.config);
        if (!mounted) return;
        setState(() {
          if (followers) {
            _followersCount = value;
          } else {
            _followingCount = value;
          }
        });
      } catch (_) {/* A remote count must not block the profile. */}
    }

    try {
      await Future.wait([
        _refreshFollowingStatus(),
        count(p.followers, true),
        count(p.following, false)
      ]);
    } finally {
      _refreshingRelations = false;
    }
  }

  Future<void> _refreshFollowingStatus() async {
    final p = _profile;
    final cfg = widget.appState.config;
    if (p == null || cfg == null) return;
    try {
      final api = CoreApi(config: cfg);
      final relation = await api.fetchRelation(p.id);
      if (!mounted) return;
      setState(() {
        _followingStatus = relation.following;
        _followsYou = relation.followsYou;
      });
      if (_followingStatus == 'pending') {
        _ensureFollowPoll();
      } else {
        _stopFollowPoll();
      }
    } catch (_) {
      // best-effort
    }
  }

  @override
  Widget build(BuildContext context) => AccentTheme(
        accent: _blocked ? null : _profile?.style.accent,
        builder: _page,
      );

  Widget _page(BuildContext context) {
    final profile = _profile;
    if (profile == null) {
      return Scaffold(
        appBar: AppBar(actions: _barActions(context)),
        body: _showLoading
            ? SingleChildScrollView(child: Skeleton.posts())
            : ListView(
                padding: const EdgeInsets.all(16),
                children: [
                  if (_error != null)
                    NetworkErrorCard(
                        message: _error, onRetry: _load, compact: true)
                  else
                    EmptyState(
                      icon: Icons.person_off_outlined,
                      title: context.l10n.listNoItems,
                    ),
                ],
              ),
      );
    }
    final barHeight = ProfileBar.heightOf(context);
    final collapsed = barHeight + (_blocked ? 0 : kTextTabBarHeight);
    final backdrop = _blocked ? '' : profile.backgroundUrl.trim();
    return Scaffold(
      backgroundColor: postBackground(context),
      body: LayoutBuilder(
        builder: (context, box) {
          // One readable column on a wide window.
          final side =
              math.max(0.0, (box.maxWidth - UiTokens.contentMaxWidth) / 2);
          final column = EdgeInsets.symmetric(horizontal: side);
          return Stack(
            children: [
              if (backdrop.isNotEmpty)
                Positioned.fill(
                  key: const ValueKey('backdrop'),
                  child: ProfileBackdrop(url: backdrop, side: side),
                ),
              RefreshIndicator(
                key: const ValueKey('page'),
                edgeOffset: barHeight,
                // The lists of the tabs, not the tabs themselves.
                notificationPredicate: (n) => n.depth == 2,
                onRefresh: _refreshAll,
                child: NestedScrollView(
                  key: _nested,
                  controller: _outer,
                  headerSliverBuilder: (context, _) => [
                    SliverOverlapAbsorber(
                      handle: NestedScrollView.sliverOverlapAbsorberHandleFor(
                          context),
                      sliver: SliverCollapsingHeader(
                        // The tabs stay, below the bar.
                        collapsed: collapsed,
                        // The posts can be under it: turning the phone makes
                        // the header taller than what has scrolled away.
                        child: Material(
                          color: backdrop.isEmpty
                              ? postBackground(context)
                              : Colors.transparent,
                          child: Padding(
                            padding: column,
                            child: _header(context, profile,
                                rounded: side > 0, clear: backdrop.isNotEmpty),
                          ),
                        ),
                      ),
                    ),
                  ],
                  body: _blocked
                      ? const SizedBox.shrink()
                      : ClipRect(
                          clipper: BelowHeader(collapsed),
                          child: TabBarView(
                            controller: _tabs,
                            children: [
                              for (var tab = 0; tab < 3; tab++)
                                _tab(context, tab, column),
                            ],
                          ),
                        ),
                ),
              ),
              ProfileBar(
                scroll: _outer,
                solidAt:
                    ProfileCover.coverHeight(context, box.maxWidth - side * 2) +
                        ProfileCover.strip -
                        barHeight,
                side: side,
                title: profile.displayName,
                actions: _barActions(context),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _header(BuildContext context, ActorProfile profile,
          {required bool rounded, required bool clear}) =>
      Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ProfileCover(
            coverUrl: profile.imageUrl,
            rounded: rounded,
            avatar: ProfileAvatar(
              profile: profile,
              onTap: () =>
                  Navigator.of(context).push(mediaViewerRoute(MediaViewerScreen(
                appState: widget.appState,
                url: profile.iconUrl,
                mediaType: 'image/*',
              ))),
            ),
            actions: _actions(context, profile),
          ),
          ProfileInfo(
            profile: profile,
            followsYou: _followsYou,
            followers: _followersCount,
            following: _followingCount,
            onFollowers: profile.followers.isEmpty
                ? null
                : () => _openRelations(
                    profile.followers, context.l10n.profileFollowers),
            onFollowing: profile.following.isEmpty
                ? null
                : () => _openRelations(
                    profile.following, context.l10n.profileFollowing),
          ),
          if (_error != null)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: NetworkErrorCard(
                  message: _error, onRetry: _load, compact: true),
            ),
          if (_blocked || _muted)
            _moderationNotice(
                context,
                _blocked
                    ? context.l10n.accountBlockedNotice
                    : context.l10n.accountMutedNotice),
          if (!_blocked)
            ColoredBox(
              color: clear ? Colors.transparent : postBackground(context),
              child: TabBar(
                controller: _tabs,
                labelPadding: EdgeInsets.zero,
                onTap: (_) {
                  if (!_tabs.indexIsChanging) onReselect();
                },
                tabs: [
                  Tab(text: context.l10n.searchTabPosts),
                  Tab(text: context.l10n.profileTabReplies),
                  Tab(text: context.l10n.timelineFilterMedia),
                ],
              ),
            ),
        ],
      );

  Future<void> _refreshAll() async {
    if (_loading) return;
    await _load(refresh: true);
  }

  /// Posts, replies or media, each with its own scroll position.
  Widget _tab(BuildContext context, int tab, EdgeInsets padding) =>
      NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (n.metrics.axis != Axis.vertical) return false;
          if (n is ScrollUpdateNotification && n.dragDetails != null) {
            _autoPages = 0;
          }
          if (n.metrics.extentAfter < n.metrics.viewportDimension * 1.5) {
            _loadAhead(tab);
          }
          return false;
        },
        child: Builder(builder: (context) {
          final edge = postsEdgeToEdge(context);
          final pinned =
              tab == 0 ? _shownPinned : const <Map<String, dynamic>>[];
          final ids = {for (final a in pinned) _noteMap(a)?['id']};
          final items = [
            ...pinned,
            ..._filteredOutbox(tab).where((a) =>
                a['type'] != 'Create' || !ids.contains(_noteMap(a)?['id'])),
          ];
          final media = tab == 2 ? _mediaItems(items) : const <_GalleryItem>[];
          final empty = tab == 2 ? media.isEmpty : items.isEmpty;
          if (empty && _outboxNext != null) {
            // Nothing to scroll: look in the older pages.
            WidgetsBinding.instance
                .addPostFrameCallback((_) => _loadAhead(tab));
          }
          return CustomScrollView(
            key: PageStorageKey(tab),
            physics: const AlwaysScrollableScrollPhysics(),
            slivers: [
              SliverOverlapInjector(
                  handle:
                      NestedScrollView.sliverOverlapAbsorberHandleFor(context)),
              if (empty)
                SliverPadding(
                  padding: padding,
                  sliver: SliverToBoxAdapter(
                    child: _showLoading || _loadingMore
                        ? Skeleton.posts(count: 2)
                        : Padding(
                            padding: const EdgeInsets.symmetric(vertical: 32),
                            child: EmptyState(
                              icon: tab == 2
                                  ? Icons.photo_library_outlined
                                  : Icons.article_outlined,
                              title: context.l10n.listNoItems,
                            ),
                          ),
                  ),
                )
              else if (tab == 2)
                SliverPadding(
                  padding: padding.copyWith(top: 2),
                  sliver: SliverGrid.builder(
                    gridDelegate:
                        const SliverGridDelegateWithFixedCrossAxisCount(
                      crossAxisCount: 3,
                      crossAxisSpacing: 2,
                      mainAxisSpacing: 2,
                    ),
                    itemCount: media.length,
                    itemBuilder: (context, index) => _MediaTile(
                      url: resolveLocalMediaUrl(
                          widget.appState.config, media[index].file.url),
                      mediaType: media[index].file.mediaType,
                      previewUrl: media[index].file.previewUrl,
                      views: media[index].views,
                      onTap: () => Navigator.of(context)
                          .push(mediaViewerRoute(MediaViewerScreen(
                        appState: widget.appState,
                        url: media[index].file.url,
                        mediaType: media[index].file.mediaType,
                        attachments: [for (final item in media) item.file],
                        initialIndex: index,
                      ))),
                    ),
                  ),
                )
              else
                SliverPadding(
                  padding: edge
                      ? padding
                      : padding +
                          const EdgeInsets.symmetric(
                              horizontal: 16, vertical: 12),
                  sliver: SliverList.builder(
                    itemCount: items.length,
                    itemBuilder: (context, index) {
                      final card = TimelineActivityCard(
                          key: ValueKey(items[index]['id'] ?? index),
                          appState: widget.appState,
                          activity: items[index],
                          showHidden: true);
                      return index < pinned.length ? _PinnedPost(card) : card;
                    },
                  ),
                ),
              if (_outboxNext != null)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 16),
                    child: Center(
                      child: _loadingMore
                          ? const SizedBox.square(
                              dimension: 24,
                              child: CircularProgressIndicator(strokeWidth: 2))
                          : TextButton(
                              onPressed: _loadMore,
                              child: Text(context.l10n.profileLoadMore),
                            ),
                    ),
                  ),
                ),
              const SliverPadding(padding: EdgeInsets.only(bottom: 32)),
            ],
          );
        }),
      );

  /// Older posts, before the user gets to the end of the ones on the page.
  void _loadAhead(int tab) {
    if (!mounted || tab != _tabs.index || _loadingMore || _showLoading) return;
    if (_outboxNext == null || _autoPages >= _maxAutoPages) return;
    _autoPages++;
    unawaited(_loadMore());
  }

  List<Widget> _barActions(BuildContext context) {
    final profile = _profile;
    final wide = !postsEdgeToEdge(context);
    return [
      if (wide || profile == null)
        IconButton(
            tooltip: context.l10n.timelineRefreshTitle,
            onPressed: _showLoading ? null : _load,
            icon: const Icon(Icons.refresh_rounded)),
      if (profile != null && !_isSelf(profile))
        PopupMenuButton<Object>(
          tooltip: context.l10n.noteMoreActions,
          icon: const Icon(Icons.more_horiz_rounded),
          onSelected: (value) {
            if (value is AccountAction) {
              _moderate(value);
            } else if (value == 'lists') {
              showListPicker(context, widget.appState,
                  actor: profile.id, name: fullHandle(profile));
            } else {
              _copyLink();
            }
          },
          itemBuilder: (context) => [
            PopupMenuItem<Object>(
              value: 'copy',
              child: MenuRow(
                  icon: Icons.link_rounded, label: context.l10n.noteCopyLink),
            ),
            PopupMenuItem<Object>(
              value: 'lists',
              child: MenuRow(
                  icon: Icons.playlist_add_rounded,
                  label: context.l10n.feedsAddToList),
            ),
            ...accountMenuEntries(context, _moderationTarget(profile)),
          ],
        ),
      if (profile != null && _isSelf(profile))
        IconButton(
            tooltip: context.l10n.inviteTitle,
            onPressed: () => Navigator.of(context).push(
                  MaterialPageRoute<void>(
                    builder: (_) => InviteScreen(appState: widget.appState),
                  ),
                ),
            icon: const Icon(Icons.qr_code_2_rounded)),
      if (widget.onOpenSettings != null)
        IconButton(
            tooltip: context.l10n.navSettings,
            onPressed: widget.onOpenSettings,
            icon: const Icon(Icons.settings_outlined)),
    ];
  }

  /// What to do with this account, beside its picture.
  Widget _actions(BuildContext context, ActorProfile profile) {
    final l = context.l10n;
    const compact = ButtonStyle(
      minimumSize: WidgetStatePropertyAll(Size(0, 42)),
      padding: WidgetStatePropertyAll(EdgeInsets.symmetric(horizontal: 18)),
    );
    if (_isSelf(profile)) {
      return OutlinedButton(
        style: compact,
        onPressed: _openEditProfile,
        child: Text(l.profileEditAction,
            maxLines: 1, overflow: TextOverflow.ellipsis),
      );
    }
    if (_blocked) {
      return OutlinedButton(
        style: compact,
        onPressed: () => _moderate(AccountAction.block),
        child: Text(l.accountUnblockAction,
            maxLines: 1, overflow: TextOverflow.ellipsis),
      );
    }
    final (label, followed) = switch (_followingStatus) {
      'accepted' => (l.profileFollowed, true),
      'pending' => (l.profileRequested, true),
      _ => (l.settingsFollow, false),
    };
    final child = Text(label, maxLines: 1, overflow: TextOverflow.ellipsis);
    final onPressed = _followBusy ? null : () => _onFollow(followed);
    return Row(
      mainAxisSize: MainAxisSize.min,
      spacing: 8,
      children: [
        // Chats are encrypted between Fedi3 accounts that know each other.
        if (profile.isFedi3 && _followingStatus == 'accepted')
          IconButton.outlined(
            tooltip: l.profileMessage,
            onPressed: _openingChat ? null : _openChat,
            icon: const Icon(Icons.chat_bubble_outline_rounded, size: 20),
          ),
        Flexible(
          child: followed
              ? OutlinedButton(
                  style: compact, onPressed: onPressed, child: child)
              : FilledButton(
                  style: compact, onPressed: onPressed, child: child),
        ),
      ],
    );
  }

  /// Asks before leaving an account that was already followed.
  Future<void> _onFollow(bool followed) async {
    final profile = _profile!;
    if (followed) {
      final l = context.l10n;
      final sure = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(l.profileUnfollowTitle(profile.displayName)),
          actions: [
            TextButton(
                onPressed: () => Navigator.of(context).pop(false),
                child: Text(l.cancel)),
            FilledButton(
                onPressed: () => Navigator.of(context).pop(true),
                child: Text(l.settingsUnfollow)),
          ],
        ),
      );
      if (sure != true || !mounted) return;
    }
    await _toggleFollow(CoreApi(config: widget.appState.config!));
  }

  Future<void> _openChat() async {
    final profile = _profile!;
    final failed = context.l10n.chatNewFailed;
    setState(() => _openingChat = true);
    try {
      final resp = await CoreApi(config: widget.appState.config!)
          .createChatThread(recipients: [profile.id]);
      final threadId = resp['thread_id']?.toString() ?? '';
      if (!mounted) return;
      if (threadId.isEmpty) throw StateError(failed);
      unawaited(Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => ChatThreadScreen(
          appState: widget.appState,
          threadId: threadId,
          title: profile.preferredUsername.isEmpty
              ? profile.displayName
              : '@${profile.preferredUsername}',
        ),
      )));
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(
          content: Text(e is StateError
              ? e.message
              : context.l10n.settingsErr(e.toString()))));
    } finally {
      if (mounted) setState(() => _openingChat = false);
    }
  }

  bool get _blocked =>
      _profile != null && ModerationStore.instance.isBlocked(_profile!.id);
  bool get _muted =>
      _profile != null && ModerationStore.instance.isMuted(_profile!.id);

  ModerationTarget _moderationTarget(ActorProfile profile) =>
      ModerationTarget(actor: profile.id, name: fullHandle(profile));

  Future<void> _moderate(AccountAction action) async {
    final profile = _profile;
    if (profile == null) return;
    final changed = await runAccountAction(
        context, widget.appState, action, _moderationTarget(profile));
    if (changed && mounted) await _refreshFollowingStatus();
  }

  Future<void> _copyLink() async {
    await Clipboard.setData(ClipboardData(text: _profile!.id));
    if (!mounted) return;
    ScaffoldMessenger.of(context)
        .showSnackBar(SnackBar(content: Text(context.l10n.noteLinkCopied)));
  }

  Widget _moderationNotice(BuildContext context, String text) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 4, 16, 12),
        child: GlassPanel(
          child: Row(
            children: [
              Icon(
                _blocked ? Icons.block_rounded : Icons.volume_off_outlined,
                color: Theme.of(context).colorScheme.onSurfaceVariant,
              ),
              const SizedBox(width: 12),
              Expanded(child: Text(text)),
              const SizedBox(width: 8),
              TextButton(
                onPressed: () => _moderate(
                    _blocked ? AccountAction.block : AccountAction.mute),
                child: Text(_blocked
                    ? context.l10n.accountUnblockAction
                    : context.l10n.accountUnmuteAction),
              ),
            ],
          ),
        ),
      );

  String _activityActor(Map<String, dynamic> activity) {
    final actor = activity['actor'];
    if (actor is String && actor.trim().isNotEmpty) return actor.trim();
    final obj = activity['object'];
    if (obj is Map) {
      final attributed = obj['attributedTo'];
      if (attributed is String && attributed.trim().isNotEmpty) {
        return attributed.trim();
      }
      if (attributed is List) {
        for (final value in attributed) {
          if (value is String && value.trim().isNotEmpty) return value.trim();
        }
      }
    }
    return '';
  }

  bool _sameActor(String a, String b) =>
      a.trim().replaceFirst(RegExp(r'/+$'), '') ==
      b.trim().replaceFirst(RegExp(r'/+$'), '');

  String _published(Map<String, dynamic> activity) {
    final obj = activity['object'];
    if (obj is Map && obj['published'] is String) {
      return obj['published'] as String;
    }
    final published = activity['published'];
    return published is String ? published : '';
  }

  /// The posts of an outbox come from the server of the profile as it publishes them.
  /// The core adds what the timelines show: the replies listed on this device, the
  /// reactions, the post answered or quoted.
  Future<List<Map<String, dynamic>>> _complete(
      List<Map<String, dynamic>> activities) async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return activities;
    return CoreApi(config: cfg).hydrateProfilePosts(activities);
  }

  Future<List<Map<String, dynamic>>> _cachedActorActivities(
      String actorUrl) async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return const [];
    final out = <Map<String, dynamic>>[];
    final seen = <String>{};
    String? cursor;
    final api = CoreApi(config: cfg);
    do {
      try {
        final resp = await api.fetchProfileActivities(actorUrl, cursor: cursor);
        for (final raw in (resp['items'] as List<dynamic>? ?? const [])) {
          if (raw is! Map) continue;
          final activity = raw.cast<String, dynamic>();
          if (!_sameActor(_activityActor(activity), actorUrl)) continue;
          final id = activity['id']?.toString() ?? '';
          if (id.isNotEmpty && !seen.add(id)) continue;
          out.add(activity);
        }
        final next = resp['next'] as String?;
        if (next == cursor) break;
        cursor = next;
      } catch (_) {
        break;
      }
    } while (cursor != null);
    return out;
  }

  Map<String, dynamic>? _noteMap(Map<String, dynamic> activity) {
    final obj = activity['object'];
    if (obj is String) return null;
    if (obj is! Map) return null;
    final m = obj.cast<String, dynamic>();
    final inner = m['object'];
    if (inner is Map) return inner.cast<String, dynamic>();
    return m;
  }

  /// Stories and reels have no card among the posts.
  List<Map<String, dynamic>> get _shownPinned => [
        for (final post in _pinned)
          if (_noteMap(post) case final note?)
            if (!NoteEdits.isDeleted('${note['id']}') &&
                '${note['fedi3MediaKind'] ?? ''}'.isEmpty)
              post,
      ];

  List<Map<String, dynamic>> _filteredOutbox(int tab) {
    final notes = _outbox.where(_isNoteActivity).toList(growable: false);
    return notes.where((a) {
      final note = _noteMap(a);
      if (note == null) return false;
      final irt = (note['inReplyTo'] as String?)?.trim() ?? '';
      final hasMedia = NoteAttachment.ofPost(note).isNotEmpty;
      final kind = (note['fedi3MediaKind'] as String?) ?? '';
      // The profile keeps its own reels, in the gallery only.
      final reel = kind == 'reel' && a['type'] == 'Create';
      return switch (tab) {
        0 => irt.isEmpty && kind.isEmpty,
        1 => irt.isNotEmpty && kind.isEmpty,
        _ => hasMedia && (kind.isEmpty || reel),
      };
    }).toList(growable: false);
  }

  Future<void> _loadMore() async {
    final p = _profile;
    final next = _outboxNext;
    if (p == null || next == null) return;
    setState(() => _loadingMore = true);
    try {
      final page = await ActorRepository.instance.fetchOutboxPage(p.outbox,
          limit: 20, pageUrl: next, config: widget.appState.config);
      final more = await _complete(page.items
          .where((a) => _sameActor(_activityActor(a), p.id))
          .toList());
      if (!mounted) return;
      final seen = _outbox.map((a) => a['id']?.toString()).toSet();
      setState(() {
        _outbox = [
          ..._outbox,
          ...more.where((a) => seen.add(a['id']?.toString())),
        ];
        _outboxNext = page.next;
        _pagesLoaded = true;
      });
    } catch (_) {
      // keep current page on failure
    } finally {
      if (mounted) setState(() => _loadingMore = false);
    }
  }

  List<_GalleryItem> _mediaItems(List<Map<String, dynamic>> items) => [
        for (final activity in items)
          if (_noteMap(activity) case final note?)
            for (final file in NoteAttachment.ofPost(note))
              if (file.url.trim().isNotEmpty)
                (
                  file: file,
                  views: switch (note['fedi3ViewCount']) {
                    final int views => views,
                    _ => null,
                  },
                ),
      ];

  void _openEditProfile() {
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => ProfileEditScreen(appState: widget.appState),
      ),
    );
  }

  bool _isNoteActivity(Map<String, dynamic> activity) {
    final type = (activity['type'] as String?)?.trim() ?? '';
    if (type != 'Create' && type != 'Announce') return false;
    final obj = activity['object'];
    if (obj is! Map) return obj is String;
    final m = obj.cast<String, dynamic>();
    if (type == 'Create') {
      final inner = m['object'];
      if (inner is Map) {
        return isPostType(inner['type']);
      }
      return isPostType(m['type']);
    }
    if (isPostType(m['type'])) return true;
    final inner = m['object'];
    if (inner is Map) return isPostType(inner['type']);
    return inner is String && inner.trim().isNotEmpty;
  }

  bool _isSelf(ActorProfile profile) {
    final cfg = widget.appState.config;
    if (cfg == null) return false;
    final own =
        '${cfg.publicBaseUrl.trim().replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username.trim()}';
    return own == profile.id.trim().replaceAll(RegExp(r'/+$'), '');
  }

  void _openRelations(String collectionUrl, String title) {
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => RelationsScreen(
          appState: widget.appState,
          actorUrl: _profile!.id,
          collectionUrl: collectionUrl,
          title: title,
        ),
      ),
    );
  }

  Future<void> _toggleFollow(CoreApi api) async {
    final p = _profile;
    if (p == null) return;
    if (_followBusy) return;
    setState(() => _followBusy = true);
    try {
      final following =
          _followingStatus == 'accepted' || _followingStatus == 'pending';
      setState(() => _followingStatus = following ? 'none' : 'pending');
      if (following) {
        await api.unfollow(p.id);
        _stopFollowPoll();
      } else {
        await api.follow(p.id);
        _ensureFollowPoll();
      }
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.l10n.settingsOk)));
      await _refreshFollowingStatus();
      // Some servers accept asynchronously; re-check after a short delay.
      await Future<void>.delayed(const Duration(seconds: 2));
      if (mounted) await _refreshFollowingStatus();
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
    } finally {
      if (mounted) setState(() => _followBusy = false);
    }
  }

  void _ensureFollowPoll() {
    if (_followPoll != null) return;
    _followPoll = visiblePeriodic(
        const Duration(seconds: 8), () => _refreshFollowingStatus());
  }

  void _stopFollowPoll() {
    _followPoll?.cancel();
    _followPoll = null;
  }
}

/// A post at the top of the page, with what says so.
class _PinnedPost extends StatelessWidget {
  const _PinnedPost(this.card);

  final Widget card;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.onSurfaceVariant;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(16, 10, 16, 4),
          child: Row(
            spacing: 6,
            children: [
              Icon(Icons.push_pin_rounded, size: 15, color: color),
              Flexible(
                child: Text(
                  context.l10n.profilePinned,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                      color: color,
                      fontSize: UiTokens.textMeta,
                      fontWeight: FontWeight.w600),
                ),
              ),
            ],
          ),
        ),
        card,
      ],
    );
  }
}

/// A file of the media gallery, with how many people watched it when it is a
/// reel.
typedef _GalleryItem = ({NoteAttachment file, int? views});

/// Square of the media gallery.
class _MediaTile extends StatelessWidget {
  const _MediaTile({
    required this.url,
    required this.mediaType,
    required this.onTap,
    this.previewUrl,
    this.views,
  });

  final String url;
  final String mediaType;
  final String? previewUrl;
  final int? views;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final video = mediaType.startsWith('video/');
    final audio = mediaType.startsWith('audio/');
    final picture = audio
        ? previewUrl
        : video
            ? previewUrl ?? videoPosterUrl(url)
            : thumbUrl(url);
    final placeholder = ColoredBox(
      color: scheme.surfaceContainerHighest,
      child: Icon(
        audio
            ? Icons.graphic_eq_rounded
            : video
                ? Icons.movie_outlined
                : Icons.image_outlined,
        color: scheme.onSurfaceVariant,
      ),
    );
    return Semantics(
      button: true,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (picture == null)
            placeholder
          else
            LayoutBuilder(
              builder: (context, constraints) {
                Widget image(String address, Widget Function() onError) =>
                    networkPicture(
                      address,
                      fit: BoxFit.cover,
                      cacheWidth: (constraints.maxWidth *
                              MediaQuery.devicePixelRatioOf(context))
                          .round(),
                      frameBuilder: (context, child, frame, sync) =>
                          frame == null && !sync ? placeholder : child,
                      errorBuilder: (_, __, ___) => onError(),
                    );
                return image(
                  picture,
                  // Not every picture has a preview.
                  () => video || audio || picture == url
                      ? placeholder
                      : image(url, () => placeholder),
                );
              },
            ),
          if (video)
            const Positioned(
              top: 6,
              right: 6,
              child: Icon(Icons.play_arrow_rounded,
                  size: 24,
                  color: Colors.white,
                  shadows: [Shadow(blurRadius: 6)]),
            ),
          if (views case final views?)
            Positioned(
              left: 6,
              right: 6,
              bottom: 5,
              child: Semantics(
                label: context.l10n
                    .reelsViews(views, compactCount(context, views)),
                excludeSemantics: true,
                child: OverMedia(
                  child: Row(
                    children: [
                      const Icon(Icons.play_arrow_outlined,
                          size: 18, color: Colors.white),
                      const SizedBox(width: 2),
                      Flexible(
                        child: Text(
                          compactCount(context, views),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: UiTokens.textMeta,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          Material(
            type: MaterialType.transparency,
            child: InkWell(onTap: onTap),
          ),
        ],
      ),
    );
  }
}
