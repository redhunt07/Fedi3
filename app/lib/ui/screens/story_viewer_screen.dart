/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:html/parser.dart' as html;
import 'package:material_ui/material_ui.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../../utils/mfm_codec.dart';
import '../utils/media_url.dart';
import '../utils/time_ago.dart';
import '../widgets/fedi_media_player.dart';
import '../widgets/live/live_overlay.dart';
import 'live_screen.dart';
import 'visual_feed_screen.dart';

/// Stories of one author, oldest first, as the big apps play them.
class StoryGroup {
  StoryGroup({required this.actor, required this.items});

  final String actor;
  final List<Map<String, dynamic>> items;

  Note noteAt(int index) => TimelineItem.tryFromActivity(items[index])!.note;

  /// Index of the first story the user has not watched yet in this session.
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

/// Stories watched in this session. Kept in memory: stories live for 24 h
/// and the tray only needs to dim what was already opened.
class StorySeenStore {
  StorySeenStore._();
  static final Set<String> _seen = <String>{};
  static final ValueNotifier<int> changes = ValueNotifier<int>(0);
  static bool contains(String id) => _seen.contains(id);
  static void add(String id) {
    if (id.isEmpty || !_seen.add(id)) return;
    changes.value++;
  }
}

String storyActorHandle(String actor) {
  final uri = Uri.tryParse(actor);
  if (uri == null || uri.pathSegments.isEmpty) return actor;
  return uri.pathSegments.last;
}

bool get _canPublishStories => Platform.isAndroid || Platform.isIOS;

/// Horizontal tray of story rings shown on top of the home timeline.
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
  List<LiveAnnouncement> _lives = const [];
  List<String> _otherCalls = const [];
  bool _loading = false;
  bool _reload = false;
  Timer? _livesTimer;
  StreamSubscription<CoreEvent>? _events;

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
    }
  }

  @override
  void dispose() {
    _livesTimer?.cancel();
    unawaited(_events?.cancel());
    super.dispose();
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
      final resp =
          await CoreApi(config: cfg).fetchTimeline('stories', limit: 60);
      final raw = resp['items'];
      final activities = raw is List
          ? raw.whereType<Map>().map((m) => m.cast<String, dynamic>())
          : const <Map<String, dynamic>>[];
      if (!mounted) return;
      setState(() => _groups = StoryGroup.fromActivities(activities));
      final lives =
          await CoreApi(config: cfg).fetchTimeline('lives', limit: 30);
      final rawLives = lives['items'];
      final self =
          '${cfg.publicBaseUrl.replaceAll(RegExp(r'/+$'), '')}/users/${cfg.username}';
      if (!mounted) return;
      setState(() => _lives = LiveAnnouncement.fromActivities(
          rawLives is List
              ? rawLives.whereType<Map>().map((m) => m.cast<String, dynamic>())
              : const <Map<String, dynamic>>[],
          self));
      final calls = await CoreApi(config: cfg).fetchCallsOnOtherDevices();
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

  Future<void> _open(int index) async {
    final changed = await Navigator.of(context).push<bool>(
      PageRouteBuilder<bool>(
        opaque: true,
        transitionDuration: const Duration(milliseconds: 220),
        pageBuilder: (_, __, ___) => StoryViewerScreen(
          appState: widget.appState,
          groups: _groups,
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
    if (!mounted) return;
    if (changed == true) {
      await _load();
    } else {
      setState(() => _groups = List.of(_groups)
        ..sort((a, b) => a.allSeen == b.allSeen ? 0 : (a.allSeen ? 1 : -1)));
    }
  }

  Future<void> _create() async {
    final posted = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) =>
            VisualComposer(appState: widget.appState, kind: 'story'),
      ),
    );
    if (posted == true && mounted) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final canCreate = _canPublishStories && widget.appState.isRunning;
    final canGoLive = widget.appState.isRunning;
    if (_groups.isEmpty && _lives.isEmpty && !canCreate && !canGoLive) {
      return const SizedBox.shrink();
    }
    final tray = SizedBox(
      height: 104,
      child: ListView(
        scrollDirection: Axis.horizontal,
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
        children: [
          if (canCreate)
            _StoryBubble(
              label: context.l10n.visualNewStory,
              onTap: _create,
              ring: null,
              child: Icon(Icons.add_rounded,
                  size: 30, color: Theme.of(context).colorScheme.primary),
            ),
          if (canGoLive)
            _StoryBubble(
              label: context.l10n.liveGoLive,
              onTap: () => showGoLiveSheet(context, widget.appState),
              ring: null,
              child:
                  const Icon(Icons.sensors_rounded, size: 30, color: liveRed),
            ),
          for (final live in _lives)
            _AuthorBubble(
              key: ValueKey('live:${live.actor}'),
              actor: live.actor,
              label: live.own ? context.l10n.liveYourLive : null,
              live: true,
              onTap: () => _watch(live),
            ),
          for (var i = 0; i < _groups.length; i++)
            _AuthorBubble(
              key: ValueKey(_groups[i].actor),
              actor: _groups[i].actor,
              seen: _groups[i].allSeen,
              onTap: () => _open(i),
            ),
        ],
      ),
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

class _AuthorBubble extends StatelessWidget {
  const _AuthorBubble({
    super.key,
    required this.actor,
    required this.onTap,
    this.seen = false,
    this.live = false,
    this.label,
  });

  final String actor;

  /// Shown instead of the author's name.
  final String? label;
  final VoidCallback onTap;
  final bool seen;

  /// Red ring and LIVE badge: the author is broadcasting now.
  final bool live;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<int>(
      valueListenable: StorySeenStore.changes,
      builder: (context, _, __) => FutureBuilder<ActorProfile?>(
        future: ActorRepository.instance.getActor(actor),
        builder: (context, snapshot) {
          final profile = snapshot.data;
          final name = (profile?.preferredUsername.isNotEmpty ?? false)
              ? profile!.preferredUsername
              : storyActorHandle(actor);
          final icon = profile?.iconUrl ?? '';
          return _StoryBubble(
            label: label ?? name,
            onTap: onTap,
            badge: live ? context.l10n.liveBadge : null,
            ring: live
                ? const SweepGradient(
                    colors: [liveRed, Color(0xFFFF7A45), liveRed])
                : seen
                    ? null
                    : const SweepGradient(colors: [
                        Color(0xFFFEDA75),
                        Color(0xFFFA7E1E),
                        Color(0xFFD62976),
                        Color(0xFF962FBF),
                        Color(0xFF4F5BD5),
                        Color(0xFFFEDA75),
                      ]),
            child: icon.isEmpty
                ? Text(
                    name.isEmpty ? '?' : name.characters.first.toUpperCase(),
                    style: Theme.of(context).textTheme.titleLarge,
                  )
                : Image.network(
                    icon,
                    width: 64,
                    height: 64,
                    cacheWidth:
                        (64 * MediaQuery.devicePixelRatioOf(context)).round(),
                    fit: BoxFit.cover,
                    errorBuilder: (_, __, ___) =>
                        const Icon(Icons.person_rounded),
                  ),
          );
        },
      ),
    );
  }
}

class _StoryBubble extends StatelessWidget {
  const _StoryBubble({
    required this.label,
    required this.onTap,
    required this.ring,
    required this.child,
    this.badge,
  });

  final String label;
  final VoidCallback onTap;
  final Gradient? ring;
  final Widget child;

  /// Small label over the bottom of the ring ("LIVE").
  final String? badge;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Semantics(
      button: true,
      label: label,
      child: InkWell(
        borderRadius: BorderRadius.circular(16),
        onTap: onTap,
        child: SizedBox(
          width: 78,
          child: Column(
            children: [
              Stack(
                clipBehavior: Clip.none,
                alignment: Alignment.bottomCenter,
                children: [
                  Container(
                    width: 70,
                    height: 70,
                    padding: const EdgeInsets.all(2.5),
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      gradient: ring,
                      border: ring == null
                          ? Border.all(color: scheme.outlineVariant, width: 1.5)
                          : null,
                    ),
                    child: Container(
                      padding: const EdgeInsets.all(2),
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        color: scheme.surface,
                      ),
                      child: ClipOval(
                        child: ColoredBox(
                          color: scheme.surfaceContainerHighest,
                          child: Center(child: child),
                        ),
                      ),
                    ),
                  ),
                  if (badge != null)
                    Positioned(
                      bottom: -4,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 6, vertical: 1),
                        decoration: BoxDecoration(
                          color: liveRed,
                          borderRadius: BorderRadius.circular(4),
                          border: Border.all(color: scheme.surface, width: 2),
                        ),
                        child: Text(
                          badge!,
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 10,
                            fontWeight: FontWeight.w800,
                            letterSpacing: 0.6,
                          ),
                        ),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 4),
              Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: Theme.of(context).textTheme.labelSmall,
              ),
            ],
          ),
        ),
      ),
    );
  }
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
    StorySeenStore.add(note.id);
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
