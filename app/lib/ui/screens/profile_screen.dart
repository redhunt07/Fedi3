import '../utils/visible_polling.dart';
import '../../model/profile_content.dart';
import '../../model/note_models.dart';
import '../utils/media_url.dart';
import '../../services/app_activity.dart';
/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:url_launcher/url_launcher.dart';
import 'package:flutter_widget_from_html_core/flutter_widget_from_html_core.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../widgets/account_moderation.dart';
import '../widgets/network_error_card.dart';
import '../widgets/status_avatar.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/timeline_activity_card.dart';
import '../theme/ui_tokens.dart';
import '../utils/open_url.dart';
import 'invite_screen.dart';
import 'profile_edit_screen.dart';
import 'relations_screen.dart';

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

class _ProfileScreenState extends State<ProfileScreen> with VisiblePolling {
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
  String? _outboxNext;
  bool _loadingMore = false;
  String _followingStatus = 'none';
  bool _followBusy = false;
  int? _followersCount;
  int? _followingCount;
  int _profileTab = 0;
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
    final cfg = widget.appState.config;
    if (cfg != null && widget.appState.isRunning) {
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
    ModerationStore.instance.addListener(_onModeration);
    unawaited(_loadModeration());
    _relationsPoll =
        visiblePeriodic(const Duration(seconds: 30), () => _refreshRelations());
    _activity = AppActivity.changes.listen((active) {
      if (active && mounted) _refreshRelations();
    });
  }

  @override
  void dispose() {
    _accountEvents?.cancel();
    _accountDebounce?.cancel();
    _followPoll?.cancel();
    _relationsPoll?.cancel();
    _activity?.cancel();
    ModerationStore.instance.removeListener(_onModeration);
    super.dispose();
  }

  void _onModeration() {
    if (mounted) setState(() {});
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
        final cached = await _cachedActorActivities(p.id);
        if (!mounted) return;
        // Show persisted content even when the remote server is unavailable.
        if (!refresh || p.outbox.isEmpty) setState(() => _outbox = cached);
        if (p.outbox.isEmpty) return;
        final page = await ActorRepository.instance.fetchOutboxPage(p.outbox,
            limit: 20, config: widget.appState.config);
        if (!mounted) return;
        final remote = page.items
            .where((a) => _sameActor(_activityActor(a), p.id))
            .toList();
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
      final s = await api.fetchFollowingStatus(p.id);
      if (!mounted) return;
      setState(() {
        _followingStatus = s;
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
  Widget build(BuildContext context) {
    final cfg = widget.appState.config!;
    final api = CoreApi(config: cfg);

    return Scaffold(
      appBar: AppBar(
        title: Text(_profile?.displayName ?? widget.actorUrl),
        actions: [
          IconButton(
              onPressed: _showLoading ? null : _load,
              icon: const Icon(Icons.refresh)),
          if (_profile != null && !_isSelf(_profile!))
            PopupMenuButton<Object>(
              tooltip: context.l10n.noteMoreActions,
              icon: const Icon(Icons.more_horiz_rounded),
              onSelected: (value) {
                if (value is AccountAction) {
                  _moderate(value);
                } else {
                  _copyLink();
                }
              },
              itemBuilder: (context) => [
                PopupMenuItem<Object>(
                  value: 'copy',
                  child: Row(
                    children: [
                      const Icon(Icons.link_rounded, size: 20),
                      const SizedBox(width: 12),
                      Text(context.l10n.noteCopyLink),
                    ],
                  ),
                ),
                ...accountMenuEntries(context, _moderationTarget(_profile!)),
              ],
            ),
          if (_profile != null && _isSelf(_profile!))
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
        ],
      ),
      body: LayoutBuilder(
        builder: (context, box) => ListView(
          // One readable column on a wide window.
          padding: EdgeInsets.symmetric(
            vertical: 16,
            horizontal:
                math.max(16, (box.maxWidth - UiTokens.contentMaxWidth) / 2),
          ),
          children: [
            if (_error != null)
              NetworkErrorCard(
                message: _error,
                onRetry: _load,
                compact: true,
              ),
            if (_profile != null)
              _ProfileHeader(
                profile: _profile!,
                blocked: _blocked,
                onUnblock: () => _moderate(AccountAction.block),
                followingStatus: _followingStatus,
                followBusy: _followBusy,
                onToggleFollow: () => _toggleFollow(api),
                followersCount: _followersCount,
                followingCount: _followingCount,
                isSelf: _isSelf(_profile!),
                onOpenFollowers: _profile!.followers.isEmpty
                    ? null
                    : () => _openRelations(
                        _profile!.followers, context.l10n.profileFollowers),
                onOpenFollowing: _profile!.following.isEmpty
                    ? null
                    : () => _openRelations(
                        _profile!.following, context.l10n.profileFollowing),
                onEdit: _isSelf(_profile!) ? _openEditProfile : null,
              ),
            if (_blocked || _muted)
              _moderationNotice(
                  context,
                  _blocked
                      ? context.l10n.accountBlockedNotice
                      : context.l10n.accountMutedNotice),
            if (_profile != null && !_blocked) ...[
              const SizedBox(height: 14),
              Align(
                alignment: Alignment.centerLeft,
                child: SegmentedButton<int>(
                  showSelectedIcon: false,
                  style: ButtonStyle(
                    visualDensity: VisualDensity.compact,
                    backgroundColor: WidgetStateProperty.resolveWith((states) {
                      if (states.contains(WidgetState.selected)) {
                        return Theme.of(context)
                            .colorScheme
                            .primary
                            .withAlpha(70);
                      }
                      return Colors.transparent;
                    }),
                    foregroundColor: WidgetStatePropertyAll(
                        Theme.of(context).colorScheme.onSurface),
                    side: WidgetStatePropertyAll(BorderSide(
                        color: Theme.of(context).colorScheme.outlineVariant)),
                  ),
                  segments: [
                    ButtonSegment(
                        value: 0, label: Text(context.l10n.searchTabPosts)),
                    ButtonSegment(
                        value: 1,
                        label: Text(context.l10n.timelineFilterReply)),
                    ButtonSegment(
                        value: 2,
                        label: Text(context.l10n.timelineFilterMedia)),
                  ],
                  selected: {_profileTab},
                  onSelectionChanged: (s) =>
                      setState(() => _profileTab = s.first),
                ),
              ),
            ],
            if (_profile == null && !_showLoading)
              Center(child: Text(context.l10n.listNoItems)),
            if (_showLoading)
              const Center(
                  child: Padding(
                      padding: EdgeInsets.all(16),
                      child: CircularProgressIndicator())),
            if (_profile != null && !_blocked) ...[
              const SizedBox(height: 12),
              if (_filteredOutbox().isEmpty)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 20),
                  child: EmptyState(
                    icon: Icons.article_outlined,
                    title: context.l10n.listNoItems,
                  ),
                )
              else if (_profileTab == 2)
                _mediaGrid(context)
              else ...[
                for (final a in _filteredOutbox())
                  TimelineActivityCard(
                      appState: widget.appState, activity: a, showHidden: true),
              ],
              if (_outboxNext != null)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 12),
                  child: Center(
                    child: OutlinedButton.icon(
                      onPressed: _loadingMore ? null : _loadMore,
                      icon: _loadingMore
                          ? const SizedBox(
                              width: 16,
                              height: 16,
                              child: CircularProgressIndicator(strokeWidth: 2))
                          : const Icon(Icons.expand_more_rounded),
                      label: Text(context.l10n.profileLoadMore),
                    ),
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }

  bool get _blocked =>
      _profile != null && ModerationStore.instance.isBlocked(_profile!.id);
  bool get _muted =>
      _profile != null && ModerationStore.instance.isMuted(_profile!.id);

  ModerationTarget _moderationTarget(ActorProfile profile) =>
      ModerationTarget(actor: profile.id, name: _fullHandle(profile));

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
        padding: const EdgeInsets.only(top: 14),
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

  List<Map<String, dynamic>> _filteredOutbox() {
    final notes = _outbox.where(_isNoteActivity).toList(growable: false);
    return notes.where((a) {
      final note = _noteMap(a);
      if (note == null) return false;
      final irt = (note['inReplyTo'] as String?)?.trim() ?? '';
      final attachment = note['attachment'];
      final hasMedia = NoteAttachment.parseList(attachment).isNotEmpty;
      final kind = (note['fedi3MediaKind'] as String?) ?? '';
      // The profile keeps its own reels, in the gallery only.
      final reel = kind == 'reel' && a['type'] == 'Create';
      return switch (_profileTab) {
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
      if (!mounted) return;
      final seen = _outbox.map((a) => a['id']?.toString()).toSet();
      setState(() {
        _outbox = [
          ..._outbox,
          ...page.items
              .where((a) => _sameActor(_activityActor(a), p.id))
              .where((a) => seen.add(a['id']?.toString())),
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

  List<Map<String, dynamic>> _mediaItems() {
    final out = <Map<String, dynamic>>[];
    for (final a in _filteredOutbox()) {
      final note = _noteMap(a);
      for (final item in NoteAttachment.parseList(note?['attachment'])) {
        out.add({'url': item.url, 'mediaType': item.mediaType});
      }
    }
    return out;
  }

  Widget _mediaGrid(BuildContext context) {
    final items = _mediaItems();
    if (items.isEmpty) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 20),
        child: EmptyState(
          icon: Icons.photo_library_outlined,
          title: context.l10n.listNoItems,
        ),
      );
    }
    return GridView.builder(
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: 3,
        crossAxisSpacing: 8,
        mainAxisSpacing: 8,
        childAspectRatio: 1,
      ),
      itemCount: items.length,
      itemBuilder: (context, index) {
        final item = items[index];
        final url = resolveLocalMediaUrl(
            widget.appState.config, (item['url'] as String?)?.trim() ?? '');
        final type = (item['mediaType'] as String?)?.trim() ?? '';
        final isVideo = type.startsWith('video/');
        final isAudio = type.startsWith('audio/');
        final placeholder = Container(
          decoration: BoxDecoration(
            color: Theme.of(context).colorScheme.surfaceContainerHighest,
          ),
          child: Icon(
            isVideo
                ? Icons.play_circle_outline_rounded
                : isAudio
                    ? Icons.graphic_eq_rounded
                    : Icons.image_outlined,
            color: Theme.of(context).colorScheme.onSurfaceVariant,
          ),
        );
        return InkWell(
          borderRadius: BorderRadius.circular(12),
          onTap: url.isEmpty
              ? null
              : () => launchUrl(Uri.parse(url),
                  mode: LaunchMode.externalApplication),
          child: ClipRRect(
            borderRadius: BorderRadius.circular(12),
            child: Stack(
              fit: StackFit.expand,
              children: [
                if (url.isNotEmpty && !isVideo && !isAudio)
                  Image.network(
                    url,
                    cacheWidth: 600,
                    fit: BoxFit.cover,
                    errorBuilder: (_, __, ___) => placeholder,
                    loadingBuilder: (context, child, progress) =>
                        progress == null ? child : placeholder,
                  )
                else
                  placeholder,
                if (isVideo)
                  const Align(
                    alignment: Alignment.center,
                    child: Icon(Icons.play_arrow_rounded,
                        size: 36, color: Colors.white),
                  ),
              ],
            ),
          ),
        );
      },
    );
  }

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
        return (inner['type'] as String?) == 'Note';
      }
      return (m['type'] as String?) == 'Note';
    }
    if ((m['type'] as String?) == 'Note') return true;
    final inner = m['object'];
    if (inner is Map) return (inner['type'] as String?) == 'Note';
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

class _ProfileHeader extends StatelessWidget {
  const _ProfileHeader({
    required this.profile,
    required this.blocked,
    required this.onUnblock,
    required this.followingStatus,
    required this.followBusy,
    required this.onToggleFollow,
    required this.followersCount,
    required this.followingCount,
    required this.isSelf,
    required this.onOpenFollowers,
    required this.onOpenFollowing,
    required this.onEdit,
  });

  final ActorProfile profile;
  final bool blocked;
  final VoidCallback onUnblock;
  final String followingStatus;
  final bool followBusy;
  final VoidCallback onToggleFollow;
  final int? followersCount;
  final int? followingCount;
  final bool isSelf;
  final VoidCallback? onOpenFollowers;
  final VoidCallback? onOpenFollowing;
  final VoidCallback? onEdit;

  @override
  Widget build(BuildContext context) {
    final following =
        followingStatus == 'accepted' || followingStatus == 'pending';
    final label =
        following ? context.l10n.settingsUnfollow : context.l10n.settingsFollow;
    final fields = profile.fields;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(UiTokens.padCard),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Stack(
              clipBehavior: Clip.none,
              children: [
                LayoutBuilder(
                  builder: (context, constraints) {
                    // Keep the 3:1 banner proportion while bounding the header
                    // on wide desktop layouts.
                    final bannerHeight =
                        (constraints.maxWidth / 3).clamp(140.0, 280.0);
                    return ClipRRect(
                      borderRadius:
                          BorderRadius.circular(UiTokens.radiusCardSm),
                      child: SizedBox(
                        height: bannerHeight,
                        width: double.infinity,
                        child: profile.imageUrl.trim().isNotEmpty
                            ? Image.network(
                                profile.imageUrl,
                                cacheWidth: 1600,
                                fit: BoxFit.cover,
                                loadingBuilder: (context, child, progress) {
                                  if (progress == null) return child;
                                  return CustomPaint(
                                    painter: _ProfileBannerPainter(
                                      primary:
                                          Theme.of(context).colorScheme.primary,
                                    ),
                                  );
                                },
                                errorBuilder: (_, __, ___) => CustomPaint(
                                  painter: _ProfileBannerPainter(
                                    primary:
                                        Theme.of(context).colorScheme.primary,
                                  ),
                                ),
                              )
                            : CustomPaint(
                                painter: _ProfileBannerPainter(
                                  primary:
                                      Theme.of(context).colorScheme.primary,
                                ),
                              ),
                      ),
                    );
                  },
                ),
                Positioned(
                  left: 16,
                  bottom: -32,
                  child: Container(
                    padding: const EdgeInsets.all(3),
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
                          blurRadius: 22,
                          offset: Offset(0, 8),
                        ),
                      ],
                    ),
                    child: Container(
                      padding: const EdgeInsets.all(2),
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        color: Theme.of(context).colorScheme.surface,
                      ),
                      child: _Avatar(
                        url: profile.iconUrl,
                        size: 78,
                        showStatus: true,
                        statusKey: profile.statusKey,
                      ),
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 40),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(profile.displayName,
                    style: Theme.of(context)
                        .textTheme
                        .titleLarge
                        ?.copyWith(fontWeight: FontWeight.w800)),
                const SizedBox(height: 2),
                Text(
                  _fullHandle(profile),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                      color: Theme.of(context)
                          .colorScheme
                          .onSurface
                          .withAlpha(179)),
                ),
                if (_secondaryLink(profile) != null)
                  Padding(
                    padding: const EdgeInsets.only(top: 4),
                    child: Text(
                      _secondaryLink(profile)!,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                          color: Theme.of(context).colorScheme.primary,
                          fontSize: 12),
                    ),
                  ),
                const SizedBox(height: 12),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  crossAxisAlignment: WrapCrossAlignment.center,
                  children: [
                    if (isSelf)
                      OutlinedButton(
                        onPressed: onEdit,
                        child: Text(context.l10n.profileEditAction),
                      )
                    else if (blocked)
                      OutlinedButton(
                        onPressed: onUnblock,
                        child: Text(context.l10n.accountUnblockAction),
                      )
                    else
                      FilledButton(
                        onPressed: followBusy ? null : onToggleFollow,
                        child: followBusy
                            ? const SizedBox(
                                width: 16,
                                height: 16,
                                child:
                                    CircularProgressIndicator(strokeWidth: 2))
                            : Text(label),
                      ),
                    if (followersCount != null)
                      _StatChip(
                          label: context.l10n.profileFollowers,
                          value: followersCount!,
                          onTap: onOpenFollowers),
                    if (followingCount != null)
                      _StatChip(
                          label: context.l10n.profileFollowing,
                          value: followingCount!,
                          onTap: onOpenFollowing),
                  ],
                ),
              ],
            ),
            if (profile.summary.isNotEmpty) ...[
              const SizedBox(height: 10),
              HtmlWidget(ProfileContent.toHtml(profile.summary),
                  onTapUrl: UrlPolicy.handleTap),
            ],
            if (fields.isNotEmpty) ...[
              const SizedBox(height: 12),
              for (final f in fields)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      SizedBox(
                        width: 120,
                        child: Text(
                          f.name,
                          style: const TextStyle(fontWeight: FontWeight.w700),
                        ),
                      ),
                      Expanded(
                          child: HtmlWidget(ProfileContent.toHtml(f.value),
                              onTapUrl: UrlPolicy.handleTap)),
                    ],
                  ),
                ),
            ],
          ],
        ),
      ),
    );
  }
}

class _ProfileBannerPainter extends CustomPainter {
  const _ProfileBannerPainter({required this.primary});

  final Color primary;

  @override
  void paint(Canvas canvas, Size size) {
    final rect = Offset.zero & size;
    final base = Paint()
      ..shader = const LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: [
          Color(UiTokens.brandViolet),
          Color(0xFF5B8DF6),
          Color(UiTokens.brandCyan),
        ],
        stops: [0, 0.5, 1],
      ).createShader(rect);
    canvas.drawRect(rect, base);

    final glow = Paint()
      ..color = Colors.white.withAlpha(38)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 34);
    canvas.drawCircle(Offset(size.width * 0.22, size.height * 0.25),
        size.height * 0.55, glow);
    canvas.drawCircle(Offset(size.width * 0.82, size.height * 0.78),
        size.height * 0.62, glow);

    final accent = Paint()
      ..color = primary.withAlpha(80)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 24);
    canvas.drawCircle(Offset(size.width * 0.62, size.height * 0.18),
        size.height * 0.4, accent);

    final dot = Paint()..color = Colors.white.withAlpha(90);
    for (var i = 0; i < 18; i++) {
      final x = size.width * (0.05 + 0.9 * ((i * 0.37) % 1.0));
      final y = size.height * (0.12 + 0.76 * ((i * 0.61) % 1.0));
      canvas.drawCircle(Offset(x, y), 1.2, dot);
    }
  }

  @override
  bool shouldRepaint(covariant _ProfileBannerPainter oldDelegate) =>
      oldDelegate.primary != primary;
}

class _StatChip extends StatelessWidget {
  const _StatChip(
      {required this.label, required this.value, required this.onTap});

  final String label;
  final int value;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final content = Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: Theme.of(context)
            .colorScheme
            .surfaceContainerHighest
            .withAlpha(120),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(
            color: Theme.of(context).colorScheme.outlineVariant.withAlpha(120)),
      ),
      child: Text(
        '$label $value',
        style: const TextStyle(fontSize: 11, fontWeight: FontWeight.w700),
      ),
    );
    if (onTap == null) return content;
    return InkWell(
      borderRadius: BorderRadius.circular(999),
      onTap: onTap,
      child: content,
    );
  }
}

class _Avatar extends StatelessWidget {
  const _Avatar({
    required this.url,
    required this.size,
    this.showStatus = false,
    this.statusKey,
  });

  final String url;
  final double size;
  final bool showStatus;
  final String? statusKey;

  @override
  Widget build(BuildContext context) {
    return StatusAvatar(
      imageUrl: url,
      size: size,
      showStatus: showStatus,
      statusKey: statusKey,
    );
  }
}

/// Full Fediverse handle (`@user@host`) for a profile.
String _fullHandle(ActorProfile profile) {
  final username = profile.preferredUsername;
  final id = profile.id;
  final host = Uri.tryParse(id)?.host ?? '';
  if (username.isEmpty) return id;
  return host.isEmpty ? '@$username' : '@$username@$host';
}

/// The profile URL, shown only when it is not already implied by the handle.
String? _secondaryLink(ActorProfile profile) {
  final url = profile.url.trim();
  final id = profile.id;
  if (url.isEmpty || url == id) return null;
  return url;
}
