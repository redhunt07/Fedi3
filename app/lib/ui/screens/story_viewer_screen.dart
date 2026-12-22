/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:html/parser.dart' as html;
import 'package:material_ui/material_ui.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../model/core_config.dart';
import '../../state/app_state.dart';
import '../../state/moderation_store.dart';
import '../../state/story_seen_store.dart';
import '../../utils/mfm_codec.dart';
import '../utils/media_url.dart';
import '../utils/time_ago.dart';
import '../widgets/fedi_media_player.dart';
import '../widgets/live/live_overlay.dart';
import '../widgets/create_sheet.dart';
import 'live_screen.dart';
import 'reels_screen.dart';
import 'visual_feed_screen.dart';

/// Stories of one author, oldest first, as the big apps play them.
class StoryGroup {
  StoryGroup({required this.actor, required this.items});

  final String actor;
  final List<Map<String, dynamic>> items;

  Note noteAt(int index) => TimelineItem.tryFromActivity(items[index])!.note;

  /// Index of the first story the user has not watched yet, on any device.
  int get firstUnseen {
    for (var i = 0; i < items.length; i++) {
      if (!StorySeenStore.contains(noteAt(i).id)) return i;
    }
    return 0;
  }

  bool get allSeen => items.every(
      (a) => StorySeenStore.contains(TimelineItem.tryFromActivity(a)!.note.id));

  /// Groups visible stories by author: unseen authors first, then by the
  /// newest story.
  static List<StoryGroup> fromActivities(
    Iterable<Map<String, dynamic>> activities,
  ) {
    final byActor = <String, List<Map<String, dynamic>>>{};
    for (final activity in activities) {
      final note = TimelineItem.tryFromActivity(activity)?.note;
      if (note == null ||
          !note.isStory ||
          note.isExpired ||
          note.attachments.isEmpty) {
        continue;
      }
      byActor.putIfAbsent(note.attributedTo, () => []).add(activity);
    }
    DateTime published(Map<String, dynamic> a) =>
        DateTime.tryParse(TimelineItem.tryFromActivity(a)!.note.published) ??
        DateTime.fromMillisecondsSinceEpoch(0);
    final groups = [
      for (final entry in byActor.entries)
        StoryGroup(
          actor: entry.key,
          items: entry.value
            ..sort((a, b) => published(a).compareTo(published(b))),
        ),
    ];
    groups.sort((a, b) {
      if (a.allSeen != b.allSeen) return a.allSeen ? 1 : -1;
      return published(b.items.last).compareTo(published(a.items.last));
    });
    return groups;
  }
}

String storyActorHandle(String actor) {
  final uri = Uri.tryParse(actor);
  if (uri == null || uri.pathSegments.isEmpty) return actor;
  return uri.pathSegments.last;
}

bool get _canPublishStories => Platform.isAndroid || Platform.isIOS;

String _baseUrl(CoreConfig cfg) =>
    cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '');

/// Whether [actor] is the account in use, under its relay or anchor address.
bool _isSelf(CoreConfig cfg, String actor) {
  final id = actor.replaceAll(RegExp(r'/+$'), '');
  final anchor = cfg.anchorActorUrl;
  return id == '${_baseUrl(cfg)}/users/${cfg.username}' ||
      (anchor != null && id == '$anchor/users/${cfg.username}');
}

/// A recent reel shown in the tray, the newest of its author.
class TrayReel {
  const TrayReel({required this.activity, required this.note});

  final Map<String, dynamic> activity;
  final Note note;

  /// Reels never expire: the tray only announces the ones of the last days,
  /// the others stay in the Reels section.
  static const maxAge = Duration(days: 7);

  static List<TrayReel> fromActivities(
    Iterable<Map<String, dynamic>> activities, {
    DateTime? now,
  }) {
    final oldest = (now ?? DateTime.now()).subtract(maxAge);
    final newest = <String, TrayReel>{};
    for (final activity in activities) {
      final note = TimelineItem.tryFromActivity(activity)?.note;
      if (note == null ||
          !note.isReel ||
          note.attachments.isEmpty ||
          !note.attachments.first.mediaType.startsWith('video/') ||
          !_publishedAt(note).isAfter(oldest)) {
        continue;
      }
      final known = newest[note.attributedTo];
      if (known == null ||
          _publishedAt(note).isAfter(_publishedAt(known.note))) {
        newest[note.attributedTo] = TrayReel(activity: activity, note: note);
      }
    }
    return newest.values.toList();
  }
}

DateTime _publishedAt(Note note) =>
    DateTime.tryParse(note.published) ?? DateTime.fromMillisecondsSinceEpoch(0);

/// One bubble of the tray: the stories of an author or a reel.
class _TrayEntry {
  _TrayEntry.stories(StoryGroup this.group)
      : reel = null,
        at = _publishedAt(group.noteAt(group.items.length - 1));
  _TrayEntry.reel(TrayReel this.reel)
      : group = null,
        at = _publishedAt(reel.note);

  final StoryGroup? group;
  final TrayReel? reel;
  final DateTime at;

  bool get seen => group?.allSeen ?? StorySeenStore.contains(reel!.note.id);
}

/// Horizontal tray on top of the home feed: this account first, then the
/// lives, then stories and reels together, the ones to watch before the rest.
class StoriesBar extends StatefulWidget {
  const StoriesBar({super.key, required this.appState});

  final AppState appState;

  @override
  State<StoriesBar> createState() => _StoriesBarState();
}

/// A live a followed account, or this account, is broadcasting now.
class LiveAnnouncement {
  const LiveAnnouncement({
    required this.actor,
    required this.liveId,
    this.own = false,
    this.here = false,
  });

  final String actor;
  final String liveId;

  /// Broadcast by this account, possibly from another of its devices.
  final bool own;

  /// Broadcast by this very device, which can not watch itself.
  final bool here;

  /// Newest announcement per broadcaster, this account's own live first.
  static List<LiveAnnouncement> fromActivities(
      Iterable<Map<String, dynamic>> activities, String selfActor) {
    final seen = <String>{};
    final out = <LiveAnnouncement>[];
    for (final activity in activities) {
      final object = activity['object'];
      if (object is! Map) continue;
      final liveId = object['fedi3LiveId']?.toString() ?? '';
      final actor = (object['attributedTo'] ?? activity['actor'])
              ?.toString()
              .replaceAll(RegExp(r'/+$'), '') ??
          '';
      if (liveId.isEmpty || actor.isEmpty || !seen.add(actor)) continue;
      // The core marks this account's lives with where they come from.
      final here = object['fedi3LiveHere'];
      final live = LiveAnnouncement(
          actor: actor,
          liveId: liveId,
          own: actor == selfActor || here != null,
          here: here == true);
      live.own ? out.insert(0, live) : out.add(live);
    }
    return out;
  }
}

class _StoriesBarState extends State<StoriesBar> {
  List<StoryGroup> _groups = const [];
  List<TrayReel> _reels = const [];
  List<LiveAnnouncement> _lives = const [];
  List<String> _otherCalls = const [];
  bool _loading = false;
  bool _reload = false;
  Timer? _livesTimer;
  StreamSubscription<CoreEvent>? _events;
  StreamSubscription<CoreEvent>? _seenEvents;

  /// Lives start and end at any time: refresh the tray while it is shown so
  /// a new broadcast appears without reopening the home.
  static const _livesRefresh = Duration(seconds: 20);

  @override
  void initState() {
    super.initState();
    unawaited(_load());
    _livesTimer = Timer.periodic(_livesRefresh, (_) => unawaited(_load()));
    final cfg = widget.appState.config;
    if (cfg != null) {
      // A live or a call that starts or ends on another device shows at once.
      _events = CoreEventStream(config: cfg)
          .stream(kind: 'device_activity', reconnect: true)
          .listen((_) => unawaited(_load()), onError: (Object _) {});
      // A story watched on another device loses its ring here too.
      _seenEvents = CoreEventStream(config: cfg)
          .stream(kind: 'stories_seen', reconnect: true)
          .listen((_) => unawaited(_loadSeen(CoreApi(config: cfg))),
              onError: (Object _) {});
    }
  }

  @override
  void dispose() {
    _livesTimer?.cancel();
    unawaited(_events?.cancel());
    unawaited(_seenEvents?.cancel());
    super.dispose();
  }

  Future<void> _loadSeen(CoreApi api) async {
    try {
      await StorySeenStore.load(api);
    } catch (_) {
      // The tray still works, with what this session already knows.
    }
  }

  Future<void> _load() async {
    final cfg = widget.appState.config;
    if (cfg == null || !widget.appState.isRunning) return;
    if (_loading) {
      _reload = true;
      return;
    }
    _loading = true;
    _reload = false;
    try {
      final api = CoreApi(config: cfg);
      Future<List<Map<String, dynamic>>> fetch(String kind, int limit) async {
        final raw = (await api.fetchTimeline(kind, limit: limit))['items'];
        return [
          if (raw is List)
            for (final item in raw.whereType<Map>())
              item.cast<String, dynamic>(),
        ];
      }

      // Both before drawing: what was already watched is never shown as new.
      final seen = _loadSeen(api);
      final stories = await fetch('stories', 60);
      await seen;
      if (!mounted) return;
      setState(() => _groups = StoryGroup.fromActivities(stories));
      final lives = await fetch('lives', 30);
      if (!mounted) return;
      setState(() => _lives = LiveAnnouncement.fromActivities(
          lives, '${_baseUrl(cfg)}/users/${cfg.username}'));
      final reels = await fetch('reels', 40);
      if (!mounted) return;
      setState(() => _reels = TrayReel.fromActivities(reels));
      final calls = await api.fetchCallsOnOtherDevices();
      if (!mounted) return;
      setState(() => _otherCalls = calls);
    } catch (_) {
      // The tray is optional: a failed load simply hides it.
    } finally {
      _loading = false;
    }
    if (_reload && mounted) await _load();
  }

  Future<void> _watch(LiveAnnouncement live) async {
    if (live.here) {
      ScaffoldMessenger.of(context)
        ..hideCurrentSnackBar()
        ..showSnackBar(SnackBar(content: Text(context.l10n.liveOwnThisDevice)));
      return;
    }
    await Navigator.of(context).push(MaterialPageRoute<void>(
      fullscreenDialog: true,
      builder: (_) => LiveScreen(
        appState: widget.appState,
        hostActor: live.actor,
        liveId: live.liveId,
      ),
    ));
    if (mounted) await _load();
  }

  Future<void> _open(List<StoryGroup> groups, int index) async {
    final changed = await Navigator.of(context).push<bool>(
      PageRouteBuilder<bool>(
        opaque: true,
        transitionDuration: const Duration(milliseconds: 220),
        pageBuilder: (_, __, ___) => StoryViewerScreen(
          appState: widget.appState,
          groups: groups,
          initialGroup: index,
        ),
        transitionsBuilder: (_, animation, __, child) => FadeTransition(
          opacity: animation,
          child: ScaleTransition(
            scale: Tween<double>(begin: 0.94, end: 1).animate(animation),
            child: child,
          ),
        ),
      ),
    );
    if (changed == true && mounted) await _load();
  }

  Future<void> _openReel(TrayReel reel) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ReelsScreen(
        appState: widget.appState,
        standalone: true,
        initial: reel.activity,
      ),
    ));
    if (mounted) await _load();
  }

  /// Phones open the story camera; a desktop, which can not publish stories,
  /// the menu of what it can create.
  Future<void> _create() async {
    if (!_canPublishStories) {
      final kind = await showCreateSheet(context, widget.appState);
      if (kind != null && mounted) await _load();
      return;
    }
    final posted = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) =>
            VisualComposer(appState: widget.appState, kind: 'story'),
      ),
    );
    if (posted == true && mounted) await _load();
  }

  Widget _buildTray(BuildContext context, CoreConfig cfg) {
    final l = context.l10n;
    final own = _groups.where((g) => _isSelf(cfg, g.actor)).firstOrNull;
    final entries = [
      for (final group in _groups)
        if (!_isSelf(cfg, group.actor) &&
            !ModerationStore.instance.hides(group.actor))
          _TrayEntry.stories(group),
      for (final reel in _reels)
        if (!_isSelf(cfg, reel.note.attributedTo) &&
            !ModerationStore.instance.hides(reel.note.attributedTo))
          _TrayEntry.reel(reel),
    ]..sort((a, b) {
        if (a.seen != b.seen) return a.seen ? 1 : -1;
        return b.at.compareTo(a.at);
      });
    // The player turns between authors in the order of the tray.
    final groups = [
      for (final entry in entries)
        if (entry.group != null) entry.group!,
    ];
    return SizedBox(
      height: _StoryBubble.heightOf(context),
      // A mouse drags the tray like a finger does.
      child: ScrollConfiguration(
        behavior: ScrollConfiguration.of(context).copyWith(
          scrollbars: false,
          dragDevices: PointerDeviceKind.values.toSet(),
        ),
        child: ListView(
          scrollDirection: Axis.horizontal,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          children: [
            if (widget.appState.isRunning)
              _AuthorBubble(
                key: const ValueKey('own'),
                actor: '${_baseUrl(cfg)}/users/${cfg.username}',
                iconUrl: cfg.iconUrl,
                label: own != null || _canPublishStories
                    ? l.storiesYourStory
                    : l.createTitle,
                ring: own == null
                    ? null
                    : own.allSeen
                        ? _Ring.seen
                        : _Ring.unseen,
                onTap: own == null ? _create : () => _open([own], 0),
                onAdd: _create,
              ),
            for (final live in _lives)
              _AuthorBubble(
                key: ValueKey('live:${live.actor}'),
                actor: live.actor,
                label: live.own ? l.liveYourLive : null,
                ring: _Ring.live,
                onTap: () => _watch(live),
              ),
            for (final entry in entries)
              if (entry.group case final group?)
                _AuthorBubble(
                  key: ValueKey(group.actor),
                  actor: group.actor,
                  ring: entry.seen ? _Ring.seen : _Ring.unseen,
                  onTap: () => _open(groups, groups.indexOf(group)),
                )
              else if (entry.reel case final reel?)
                _AuthorBubble(
                  key: ValueKey('reel:${reel.note.id}'),
                  actor: reel.note.attributedTo,
                  ring: entry.seen ? _Ring.seen : _Ring.unseen,
                  reel: true,
                  cover: reel.note.sensitive
                      ? null
                      : thumbUrl(resolveLocalMediaUrl(
                          cfg, reel.note.attachments.first.url)),
                  onTap: () => _openReel(reel),
                ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final cfg = widget.appState.config;
    if (cfg == null ||
        (!widget.appState.isRunning &&
            _groups.isEmpty &&
            _reels.isEmpty &&
            _lives.isEmpty)) {
      return const SizedBox.shrink();
    }
    final tray = ListenableBuilder(
      listenable:
          Listenable.merge([StorySeenStore.changes, ModerationStore.instance]),
      builder: (context, _) => _buildTray(context, cfg),
    );
    if (_otherCalls.isEmpty) return tray;
    final scheme = Theme.of(context).colorScheme;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final title in _otherCalls)
          Container(
            margin: const EdgeInsets.fromLTRB(12, 6, 12, 0),
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            decoration: BoxDecoration(
              color: scheme.primaryContainer,
              borderRadius: BorderRadius.circular(12),
            ),
            child: Row(
              children: [
                Icon(Icons.call_rounded,
                    size: 18, color: scheme.onPrimaryContainer),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    context.l10n.callOnOtherDevice(title),
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: scheme.onPrimaryContainer),
                  ),
                ),
              ],
            ),
          ),
        tray,
      ],
    );
  }
}

/// State shown by the ring around a bubble; no ring when there is nothing to
/// watch.
enum _Ring { unseen, seen, live }

class _AuthorBubble extends StatelessWidget {
  const _AuthorBubble({
    super.key,
    required this.actor,
    required this.ring,
    required this.onTap,
    this.iconUrl,
    this.label,
    this.reel = false,
    this.cover,
    this.onAdd,
  });

  final String actor;
  final _Ring? ring;
  final VoidCallback onTap;

  /// Avatar already known, without asking for the profile.
  final String? iconUrl;

  /// Shown instead of the author's name.
  final String? label;

  /// Opens a reel instead of the stories.
  final bool reel;

  /// First frame of the reel; the avatar stands in for a sensitive one.
  final String? cover;

  /// Shows the "+" button that adds to the story.
  final VoidCallback? onAdd;

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<ActorProfile?>(
      future: ActorRepository.instance.getActor(actor),
      builder: (context, snapshot) {
        final profile = snapshot.data;
        final name = (profile?.preferredUsername.isNotEmpty ?? false)
            ? profile!.preferredUsername
            : storyActorHandle(actor);
        final known = iconUrl?.trim() ?? '';
        final icon = known.isNotEmpty ? known : profile?.iconUrl ?? '';
        final initial = Center(
          child: Text(
            name.isEmpty ? '?' : name.characters.first.toUpperCase(),
            style: Theme.of(context).textTheme.headlineSmall,
          ),
        );
        Widget image(String url, Widget fallback) => url.isEmpty
            ? fallback
            : Image.network(
                url,
                fit: BoxFit.cover,
                cacheWidth: (_StoryBubble.diameter *
                        MediaQuery.devicePixelRatioOf(context))
                    .round(),
                errorBuilder: (_, __, ___) => fallback,
              );
        final avatar = image(icon, initial);
        return _StoryBubble(
          label: label ?? name,
          semanticLabel:
              reel ? context.l10n.storiesReelOf(label ?? name) : null,
          ring: ring,
          reel: reel,
          onTap: onTap,
          onAdd: onAdd,
          child: cover == null ? avatar : image(cover!, avatar),
        );
      },
    );
  }
}

class _StoryBubble extends StatelessWidget {
  const _StoryBubble({
    required this.label,
    required this.ring,
    required this.reel,
    required this.onTap,
    required this.child,
    this.semanticLabel,
    this.onAdd,
  });

  static const double diameter = 84;
  static const double _labelSize = 12;

  /// Height of the tray, which grows with the system text size.
  static double heightOf(BuildContext context) =>
      8 +
      diameter +
      6 +
      MediaQuery.textScalerOf(context).scale(_labelSize) * 1.4 +
      10;

  final String label;
  final String? semanticLabel;
  final _Ring? ring;

  /// Marks the bubble as a reel.
  final bool reel;
  final VoidCallback onTap;
  final VoidCallback? onAdd;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final background = Theme.of(context).scaffoldBackgroundColor;
    final gradient = switch (ring) {
      _Ring.unseen => const SweepGradient(colors: [
          Color(0xFFFEDA75),
          Color(0xFFFA7E1E),
          Color(0xFFD62976),
          Color(0xFF962FBF),
          Color(0xFF4F5BD5),
          Color(0xFFFEDA75),
        ]),
      _Ring.live =>
        const SweepGradient(colors: [liveRed, Color(0xFFFF7A45), liveRed]),
      _ => null,
    };
    return Semantics(
      button: true,
      label: semanticLabel ?? label,
      excludeSemantics: onAdd == null,
      child: InkWell(
        borderRadius: BorderRadius.circular(16),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.only(top: 8),
          child: SizedBox(
            width: diameter + 12,
            child: Column(
              children: [
                Stack(
                  clipBehavior: Clip.none,
                  alignment: Alignment.bottomCenter,
                  children: [
                    Container(
                      width: diameter,
                      height: diameter,
                      padding: EdgeInsets.all(gradient == null ? 1.5 : 3),
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        gradient: gradient,
                        color:
                            ring == _Ring.seen ? scheme.outlineVariant : null,
                      ),
                      child: Container(
                        padding: const EdgeInsets.all(3),
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: background,
                        ),
                        child: ClipOval(
                          child: ColoredBox(
                            color: scheme.surfaceContainerHighest,
                            child: SizedBox.expand(child: child),
                          ),
                        ),
                      ),
                    ),
                    if (ring == _Ring.live)
                      Positioned(
                        bottom: -4,
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                              horizontal: 6, vertical: 1),
                          decoration: BoxDecoration(
                            color: liveRed,
                            borderRadius: BorderRadius.circular(6),
                            border: Border.all(color: background, width: 2),
                          ),
                          child: Text(
                            context.l10n.liveBadge,
                            style: const TextStyle(
                              color: Colors.white,
                              fontSize: 10,
                              fontWeight: FontWeight.w800,
                              letterSpacing: 0.6,
                            ),
                          ),
                        ),
                      ),
                    if (reel)
                      Positioned(
                        right: 0,
                        bottom: 0,
                        child: _badge(
                          background: background,
                          color: scheme.inverseSurface,
                          child: Icon(Icons.slow_motion_video_rounded,
                              size: 16, color: scheme.onInverseSurface),
                        ),
                      ),
                    if (onAdd != null)
                      Positioned(
                        right: 0,
                        bottom: 0,
                        child: Semantics(
                          button: true,
                          label: _canPublishStories
                              ? context.l10n.storiesAddStory
                              : context.l10n.createTitle,
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTap: onAdd,
                            child: _badge(
                              background: background,
                              color: scheme.primary,
                              child: Icon(Icons.add_rounded,
                                  size: 18, color: scheme.onPrimary),
                            ),
                          ),
                        ),
                      ),
                  ],
                ),
                const SizedBox(height: 6),
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(context).textTheme.labelSmall?.copyWith(
                        fontSize: _labelSize,
                        height: 1.3,
                        letterSpacing: 0,
                        fontWeight: FontWeight.w500,
                        color:
                            ring == _Ring.seen ? scheme.onSurfaceVariant : null,
                      ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  static Widget _badge({
    required Color background,
    required Color color,
    required Widget child,
  }) =>
      Container(
        width: 28,
        height: 28,
        alignment: Alignment.center,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: color,
          border: Border.all(color: background, width: 3),
        ),
        child: child,
      );
}

/// Full-screen story player: segmented progress bars, tap left/right to
/// move, hold to pause, swipe down to close, swipe sideways between authors.
class StoryViewerScreen extends StatefulWidget {
  const StoryViewerScreen({
    super.key,
    required this.appState,
    required this.groups,
    required this.initialGroup,
  });

  final AppState appState;
  final List<StoryGroup> groups;
  final int initialGroup;

  @override
  State<StoryViewerScreen> createState() => _StoryViewerScreenState();
}

class _StoryViewerScreenState extends State<StoryViewerScreen>
    with SingleTickerProviderStateMixin, BusyScreen {
  static const _imageDuration = Duration(seconds: 6);

  /// Until the player knows the real length of a video.
  static const _videoFallback = Duration(seconds: 15);

  late final PageController _pages =
      PageController(initialPage: widget.initialGroup);
  late final AnimationController _progress = AnimationController(vsync: this)
    ..addStatusListener((status) {
      if (status == AnimationStatus.completed) _next();
    });
  late int _group = widget.initialGroup;
  late int _item = widget.groups[widget.initialGroup].firstUnseen;
  double _dragY = 0;
  bool _changed = false;

  /// Held down, or typing a reply: the story waits.
  bool _held = false;
  bool _typing = false;

  /// The video reports its own position: the bar follows it.
  bool _videoPaced = false;
  final _reply = TextEditingController();
  final _replyFocus = FocusNode();
  bool _sending = false;
  final Map<String, String?> _myLike = {};

  // Live replay: comments and reactions shown when the video reaches them.
  final _chat = LiveChatController();
  final _reactions = FloatingReactionsController();
  int _nextEvent = 0;
  int _lastPositionMs = 0;
  final Map<String, String> _names = {};

  StoryGroup get _current => widget.groups[_group];

  bool get _paused => _held || _typing;

  @override
  void initState() {
    super.initState();
    _replyFocus.addListener(() {
      final typing = _replyFocus.hasFocus;
      if (typing == _typing) return;
      setState(() => _typing = typing);
      _applyPause();
    });
    _start();
  }

  @override
  void dispose() {
    _progress.dispose();
    _pages.dispose();
    _reply.dispose();
    _replyFocus.dispose();
    _chat.dispose();
    _reactions.dispose();
    super.dispose();
  }

  void _start() {
    final note = _current.noteAt(_item);
    // The tray under the player listens too, and can not rebuild while the
    // player is being built.
    final cfg = widget.appState.config;
    final api = cfg == null ? null : CoreApi(config: cfg);
    WidgetsBinding.instance.addPostFrameCallback(
        (_) => unawaited(StorySeenStore.add(note.id, api: api)));
    final video = note.attachments.first.mediaType.startsWith('video/');
    _videoPaced = false;
    _nextEvent = 0;
    _lastPositionMs = 0;
    _chat.clear();
    _progress
      ..duration = video ? _videoFallback : _imageDuration
      ..value = 0;
    if (!_paused) _progress.forward();
    unawaited(_loadMyLike(note));
  }

  void _applyPause() {
    if (_paused) {
      _progress.stop();
    } else if (!_videoPaced) {
      _progress.forward();
    }
  }

  void _hold(bool held) {
    if (held == _held) return;
    setState(() => _held = held);
    _applyPause();
  }

  /// Video stories pace their bar on the real playback, so a long video (a
  /// live replay) is not cut after a fixed time.
  void _onVideoProgress(Note note, Duration position, Duration duration) {
    if (!mounted || _current.noteAt(_item).id != note.id) return;
    if (duration.inMilliseconds > 0) {
      if (!_videoPaced) {
        _videoPaced = true;
        _progress.stop();
      }
      _progress.value =
          (position.inMilliseconds / duration.inMilliseconds).clamp(0.0, 1.0);
    }
    final replay = note.liveReplay;
    if (replay == null) return;
    final ms = position.inMilliseconds;
    if (ms + 1500 < _lastPositionMs) {
      // Jumped back: start the comments again from there.
      _chat.clear();
      _nextEvent = replay.events.indexWhere((e) => e.offsetMs >= ms);
      if (_nextEvent < 0) _nextEvent = replay.events.length;
    }
    _lastPositionMs = ms;
    while (_nextEvent < replay.events.length &&
        replay.events[_nextEvent].offsetMs <= ms) {
      final e = replay.events[_nextEvent++];
      switch (e.kind) {
        case 'chat':
          _chat.add(LiveChatLine(author: _name(e.actor), text: e.text));
        case 'reaction':
          _reactions.add(e.text.isEmpty ? '❤️' : e.text);
        case 'join':
          _chat.add(LiveChatLine(
              author: _name(e.actor), text: context.l10n.liveJoined));
      }
    }
  }

  String _name(String actor) {
    final known = _names[actor];
    if (known != null) return known;
    final fallback = storyActorHandle(actor);
    _names[actor] = fallback;
    if (actor.isNotEmpty) {
      unawaited(ActorRepository.instance.getActor(actor).then((p) {
        final name = p?.preferredUsername ?? '';
        if (name.isNotEmpty) _names[actor] = name;
      }).catchError((_) {}));
    }
    return fallback;
  }

  void _onVideoCompleted(Note note) {
    if (!mounted || _current.noteAt(_item).id != note.id || _paused) return;
    _next();
  }

  void _close() => Navigator.of(context).pop(_changed);

  void _next() {
    if (_item + 1 < _current.items.length) {
      setState(() => _item++);
      _start();
    } else if (_group + 1 < widget.groups.length) {
      _pages.nextPage(
          duration: const Duration(milliseconds: 260), curve: Curves.easeOut);
    } else {
      _close();
    }
  }

  void _previous() {
    if (_item > 0) {
      setState(() => _item--);
      _start();
    } else if (_group > 0) {
      _pages.previousPage(
          duration: const Duration(milliseconds: 260), curve: Curves.easeOut);
    } else {
      _start();
    }
  }

  bool _owns(Note note) {
    final cfg = widget.appState.config;
    if (cfg == null) return false;
    final relay = cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '');
    final anchor = cfg.anchorActorUrl;
    return note.attributedTo == '$relay/users/${cfg.username}' ||
        (anchor != null &&
            note.attributedTo == '$anchor/users/${cfg.username}');
  }

  Future<void> _loadMyLike(Note note) async {
    final cfg = widget.appState.config;
    if (cfg == null || _myLike.containsKey(note.id) || _owns(note)) return;
    _myLike[note.id] = null;
    try {
      final resp = await CoreApi(config: cfg).fetchMyReactions(note.id);
      final id = (resp['like'] as String?)?.trim() ?? '';
      if (mounted && id.isNotEmpty) setState(() => _myLike[note.id] = id);
    } catch (_) {}
  }

  Future<void> _toggleLike(Note note) async {
    final cfg = widget.appState.config;
    if (cfg == null) return;
    final api = CoreApi(config: cfg);
    final current = _myLike[note.id];
    HapticFeedback.lightImpact();
    setState(() => _myLike[note.id] = current == null ? '' : null);
    try {
      if (current == null) {
        await api.like(objectId: note.id, objectActor: note.attributedTo);
      } else {
        await api.undoReaction(
            innerType: 'Like',
            objectId: note.id,
            objectActor: note.attributedTo,
            innerId: current.isEmpty ? null : current);
      }
    } catch (e) {
      if (!mounted) return;
      setState(() => _myLike[note.id] = current);
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
    }
  }

  /// A reply to a story is a private message to its author.
  Future<void> _sendReply(Note note) async {
    final text = _reply.text.trim();
    final cfg = widget.appState.config;
    if (text.isEmpty || cfg == null || _sending) return;
    final sent = context.l10n.storyReplySent;
    setState(() => _sending = true);
    try {
      await CoreApi(config: cfg).postNote(
        content: MfmCodec.toHtml(text),
        public: false,
        mediaIds: const [],
        visibility: 'direct',
        directTo: note.attributedTo,
        inReplyTo: note.id,
        replyToActor: note.attributedTo,
      );
      if (!mounted) return;
      _reply.clear();
      _replyFocus.unfocus();
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(sent)));
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text(context.l10n.settingsErr(e.toString()))));
    } finally {
      if (mounted) setState(() => _sending = false);
    }
  }

  Future<void> _delete(Note note) async {
    final l = context.l10n;
    _progress.stop();
    setState(() => _held = true);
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
    if (!mounted) return;
    if (confirm != true) {
      _hold(false);
      return;
    }
    try {
      await CoreApi(config: widget.appState.config!).deleteNote(
        objectId: note.id,
        to: const ['https://www.w3.org/ns/activitystreams#Public'],
        cc: ['${note.attributedTo}/followers'],
      );
      _changed = true;
      if (mounted) _close();
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(e.toString())));
      _hold(false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final height = MediaQuery.sizeOf(context).height;
    return Scaffold(
      backgroundColor: Colors.black,
      resizeToAvoidBottomInset: true,
      body: GestureDetector(
        onVerticalDragUpdate: _typing
            ? null
            : (d) =>
                setState(() => _dragY = (_dragY + d.delta.dy).clamp(0, height)),
        onVerticalDragEnd: _typing
            ? null
            : (d) {
                if (_dragY > 120 || (d.primaryVelocity ?? 0) > 700) {
                  _close();
                } else {
                  setState(() => _dragY = 0);
                }
              },
        child: Transform.translate(
          offset: Offset(0, _dragY),
          child: Opacity(
            opacity: (1 - _dragY / height).clamp(0.4, 1),
            child: PageView.builder(
              controller: _pages,
              itemCount: widget.groups.length,
              onPageChanged: (index) {
                setState(() {
                  _group = index;
                  _item = widget.groups[index].firstUnseen;
                });
                _start();
              },
              // The authors turn like the faces of a cube.
              itemBuilder: (context, index) => AnimatedBuilder(
                animation: _pages,
                builder: (context, child) {
                  var delta = 0.0;
                  if (_pages.hasClients && _pages.position.haveDimensions) {
                    delta = (_pages.page ?? _group.toDouble()) - index;
                  }
                  final angle = (delta * 1.2).clamp(-1.2, 1.2);
                  return Transform(
                    alignment: delta > 0
                        ? Alignment.centerRight
                        : Alignment.centerLeft,
                    transform: Matrix4.identity()
                      ..setEntry(3, 2, 0.0012)
                      ..rotateY(-angle * 0.5),
                    child: child,
                  );
                },
                child: index == _group
                    ? _buildStory(context)
                    : _buildCover(context, widget.groups[index]),
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// Neighbouring author while the cube turns: their first unseen story.
  Widget _buildCover(BuildContext context, StoryGroup group) {
    final note = group.noteAt(group.firstUnseen);
    final url = resolveLocalMediaUrl(
        widget.appState.config, note.attachments.first.url);
    return ColoredBox(
      color: Colors.black,
      child: Image.network(
        thumbUrl(url),
        fit: BoxFit.contain,
        errorBuilder: (_, __, ___) => const SizedBox.shrink(),
      ),
    );
  }

  Widget _buildStory(BuildContext context) {
    final l = context.l10n;
    final note = _current.noteAt(_item);
    final attachment = note.attachments.first;
    final url = resolveLocalMediaUrl(widget.appState.config, attachment.url);
    final video = attachment.mediaType.startsWith('video/');
    final caption = html.parseFragment(note.contentHtml).text?.trim() ?? '';
    final published = DateTime.tryParse(note.published);
    final width = MediaQuery.sizeOf(context).width;
    final dpr = MediaQuery.devicePixelRatioOf(context);
    final replay = note.liveReplay;
    final own = _owns(note);
    final canReply = !own && widget.appState.isRunning;
    return Stack(
      fit: StackFit.expand,
      children: [
        Center(
          child: video
              ? FediMediaPlayer(
                  key: ValueKey(note.id),
                  url: url,
                  autoplay: true,
                  muted: widget.appState.prefs.mediaMuted,
                  showControls: false,
                  fullscreen: true,
                  posterUrl: thumbUrl(url),
                  paused: _paused,
                  onProgress: (p, d) => _onVideoProgress(note, p, d),
                  onCompleted: () => _onVideoCompleted(note),
                )
              : Image.network(
                  url,
                  key: ValueKey(note.id),
                  fit: BoxFit.contain,
                  cacheWidth: (width.clamp(320, 1080) * dpr).round(),
                  loadingBuilder: (context, child, progress) {
                    if (progress == null) return child;
                    return const Center(
                      child: CircularProgressIndicator(color: Colors.white),
                    );
                  },
                  errorBuilder: (_, __, ___) => const Icon(
                      Icons.broken_image_outlined,
                      color: Colors.white54,
                      size: 48),
                ),
        ),
        // Tap zones: left third goes back, the rest goes forward; holding
        // anywhere pauses and hides the overlay.
        Row(
          children: [
            Expanded(
              flex: 1,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTap: _typing ? _replyFocus.unfocus : _previous,
                onLongPressStart: (_) => _hold(true),
                onLongPressEnd: (_) => _hold(false),
                onLongPressCancel: () => _hold(false),
              ),
            ),
            Expanded(
              flex: 2,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTap: _typing ? _replyFocus.unfocus : _next,
                onLongPressStart: (_) => _hold(true),
                onLongPressEnd: (_) => _hold(false),
                onLongPressCancel: () => _hold(false),
              ),
            ),
          ],
        ),
        if (replay != null) ...[
          Positioned(
            right: 8,
            bottom: 120,
            width: 90,
            height: 320,
            child:
                IgnorePointer(child: FloatingReactions(controller: _reactions)),
          ),
          Positioned(
            left: 12,
            right: 110,
            bottom: canReply ? 84 : 40,
            child: SafeArea(
              top: false,
              child: AnimatedOpacity(
                opacity: _held ? 0 : 1,
                duration: const Duration(milliseconds: 160),
                child: LiveChatOverlay(controller: _chat),
              ),
            ),
          ),
        ],
        // Top scrim with progress bars and author.
        AnimatedOpacity(
          opacity: _held ? 0 : 1,
          duration: const Duration(milliseconds: 160),
          child: Align(
            alignment: Alignment.topCenter,
            child: DecoratedBox(
              decoration: const BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [Color(0x99000000), Color(0x00000000)],
                ),
              ),
              child: SafeArea(
                bottom: false,
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(10, 8, 4, 16),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Row(
                        children: [
                          for (var i = 0; i < _current.items.length; i++)
                            Expanded(
                              child: Padding(
                                padding:
                                    const EdgeInsets.symmetric(horizontal: 2),
                                child: ClipRRect(
                                  borderRadius: BorderRadius.circular(2),
                                  child: i == _item
                                      ? AnimatedBuilder(
                                          animation: _progress,
                                          builder: (_, __) =>
                                              LinearProgressIndicator(
                                            value: _progress.value,
                                            minHeight: 2.5,
                                            color: Colors.white,
                                            backgroundColor: Colors.white30,
                                          ),
                                        )
                                      : LinearProgressIndicator(
                                          value: i < _item ? 1 : 0,
                                          minHeight: 2.5,
                                          color: Colors.white,
                                          backgroundColor: Colors.white30,
                                        ),
                                ),
                              ),
                            ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Row(
                        children: [
                          const SizedBox(width: 4),
                          _StoryAvatar(actor: note.attributedTo),
                          const SizedBox(width: 8),
                          Flexible(
                            child: Text(
                              storyActorHandle(note.attributedTo),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                color: Colors.white,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                          ),
                          if (published != null) ...[
                            const SizedBox(width: 8),
                            Text(
                              formatTimeAgo(context, published),
                              style: const TextStyle(color: Colors.white70),
                            ),
                          ],
                          if (replay != null) ...[
                            const SizedBox(width: 8),
                            Container(
                              padding: const EdgeInsets.symmetric(
                                  horizontal: 6, vertical: 2),
                              decoration: BoxDecoration(
                                color: liveRed,
                                borderRadius: BorderRadius.circular(4),
                              ),
                              child: Text(
                                l.liveReplayBadge,
                                style: const TextStyle(
                                  color: Colors.white,
                                  fontSize: 10,
                                  fontWeight: FontWeight.w800,
                                  letterSpacing: 0.6,
                                ),
                              ),
                            ),
                          ],
                          const Spacer(),
                          if (_canPublishStories && own)
                            IconButton(
                              color: Colors.white,
                              tooltip: l.noteDelete,
                              onPressed: () => _delete(note),
                              icon: const Icon(Icons.delete_outline),
                            ),
                          IconButton(
                            color: Colors.white,
                            tooltip: MaterialLocalizations.of(context)
                                .closeButtonTooltip,
                            onPressed: _close,
                            icon: const Icon(Icons.close_rounded),
                          ),
                        ],
                      ),
                      if (replay != null)
                        Padding(
                          padding: const EdgeInsets.only(left: 4, top: 2),
                          child: Align(
                            alignment: Alignment.centerLeft,
                            child: Text(
                              [
                                if (replay.title.isNotEmpty) replay.title,
                                if (replay.parts > 1)
                                  l.liveReplayPart(replay.part, replay.parts),
                              ].join(' · '),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                  color: Colors.white70, fontSize: 12.5),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ),
        Align(
          alignment: Alignment.bottomCenter,
          child: AnimatedOpacity(
            opacity: _held ? 0 : 1,
            duration: const Duration(milliseconds: 160),
            child: Container(
              width: double.infinity,
              padding: const EdgeInsets.fromLTRB(14, 28, 10, 10),
              decoration: const BoxDecoration(
                gradient: LinearGradient(
                  begin: Alignment.topCenter,
                  end: Alignment.bottomCenter,
                  colors: [Color(0x00000000), Color(0xCC000000)],
                ),
              ),
              child: SafeArea(
                top: false,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (caption.isNotEmpty)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 12, right: 4),
                        child: Text(
                          caption,
                          maxLines: 5,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                              color: Colors.white, fontSize: 15),
                        ),
                      ),
                    if (canReply) _replyBar(context, note),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _replyBar(BuildContext context, Note note) {
    final l = context.l10n;
    final liked = _myLike[note.id] != null;
    return Row(
      children: [
        Expanded(
          child: TextField(
            controller: _reply,
            focusNode: _replyFocus,
            maxLength: 500,
            enabled: !_sending,
            textInputAction: TextInputAction.send,
            onSubmitted: (_) => _sendReply(note),
            style: const TextStyle(color: Colors.white),
            cursorColor: Colors.white,
            decoration: InputDecoration(
              counterText: '',
              isDense: true,
              hintText: l.storyReplyTo(storyActorHandle(note.attributedTo)),
              hintStyle: const TextStyle(color: Colors.white70),
              contentPadding:
                  const EdgeInsets.symmetric(horizontal: 18, vertical: 12),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(26),
                borderSide: const BorderSide(color: Colors.white54),
              ),
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(26),
                borderSide: const BorderSide(color: Colors.white54),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(26),
                borderSide: const BorderSide(color: Colors.white),
              ),
            ),
          ),
        ),
        if (_typing)
          IconButton(
            tooltip: l.liveSend,
            color: Colors.white,
            onPressed: _sending ? null : () => _sendReply(note),
            icon: const Icon(Icons.send_rounded),
          )
        else
          IconButton(
            tooltip: l.storyLike,
            onPressed: () => _toggleLike(note),
            icon: AnimatedSwitcher(
              duration: const Duration(milliseconds: 200),
              transitionBuilder: (child, a) => ScaleTransition(
                scale: CurvedAnimation(parent: a, curve: Curves.elasticOut),
                child: child,
              ),
              child: Icon(
                liked ? Icons.favorite_rounded : Icons.favorite_border_rounded,
                key: ValueKey(liked),
                color: liked ? const Color(0xFFFF3040) : Colors.white,
                size: 28,
              ),
            ),
          ),
      ],
    );
  }
}

class _StoryAvatar extends StatelessWidget {
  const _StoryAvatar({required this.actor});

  final String actor;

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<ActorProfile?>(
      future: ActorRepository.instance.getActor(actor),
      builder: (context, snapshot) {
        final icon = snapshot.data?.iconUrl ?? '';
        return CircleAvatar(
          radius: 15,
          backgroundColor: Colors.white24,
          backgroundImage: icon.isEmpty ? null : NetworkImage(icon),
          child: icon.isEmpty
              ? const Icon(Icons.person_rounded, size: 18, color: Colors.white)
              : null,
        );
      },
    );
  }
}
