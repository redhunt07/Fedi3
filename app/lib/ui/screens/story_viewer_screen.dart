/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:io';

import 'package:html/parser.dart' as html;
import 'package:material_ui/material_ui.dart';

import '../../services/busy_activity.dart';
import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/actor_repository.dart';
import '../../state/app_state.dart';
import '../utils/media_url.dart';
import '../utils/time_ago.dart';
import '../widgets/fedi_media_player.dart';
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
  /// newest story, like Instagram's tray.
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

/// A live a followed account is broadcasting now.
class LiveAnnouncement {
  const LiveAnnouncement({required this.actor, required this.liveId});

  final String actor;
  final String liveId;

  /// Newest announcement per broadcaster, own lives left out.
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
      if (liveId.isEmpty || actor.isEmpty || actor == selfActor) continue;
      if (seen.add(actor)) {
        out.add(LiveAnnouncement(actor: actor, liveId: liveId));
      }
    }
    return out;
  }
}

class _StoriesBarState extends State<StoriesBar> {
  List<StoryGroup> _groups = const [];
  List<LiveAnnouncement> _lives = const [];
  bool _loading = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final cfg = widget.appState.config;
    if (_loading || cfg == null || !widget.appState.isRunning) return;
    _loading = true;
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
    } catch (_) {
      // The tray is optional: a failed load simply hides it.
    } finally {
      _loading = false;
    }
  }

  Future<void> _watch(LiveAnnouncement live) async {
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
    return SizedBox(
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
  }
}

class _AuthorBubble extends StatelessWidget {
  const _AuthorBubble({
    super.key,
    required this.actor,
    required this.onTap,
    this.seen = false,
    this.live = false,
  });

  final String actor;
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
            label: name,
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
  static const _videoDuration = Duration(seconds: 15);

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

  StoryGroup get _current => widget.groups[_group];

  @override
  void initState() {
    super.initState();
    _start();
  }

  @override
  void dispose() {
    _progress.dispose();
    _pages.dispose();
    super.dispose();
  }

  void _start() {
    final note = _current.noteAt(_item);
    StorySeenStore.add(note.id);
    final video = note.attachments.first.mediaType.startsWith('video/');
    _progress
      ..duration = video ? _videoDuration : _imageDuration
      ..forward(from: 0);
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

  Future<void> _delete(Note note) async {
    final l = context.l10n;
    _progress.stop();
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
      _progress.forward();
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
      _progress.forward();
    }
  }

  @override
  Widget build(BuildContext context) {
    final height = MediaQuery.sizeOf(context).height;
    return Scaffold(
      backgroundColor: Colors.black,
      body: GestureDetector(
        onVerticalDragUpdate: (d) =>
            setState(() => _dragY = (_dragY + d.delta.dy).clamp(0, height)),
        onVerticalDragEnd: (d) {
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
              itemBuilder: (context, index) => index == _group
                  ? _buildStory(context)
                  : const ColoredBox(color: Colors.black),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildStory(BuildContext context) {
    final note = _current.noteAt(_item);
    final attachment = note.attachments.first;
    final url = resolveLocalMediaUrl(widget.appState.config, attachment.url);
    final video = attachment.mediaType.startsWith('video/');
    final caption = html.parseFragment(note.contentHtml).text?.trim() ?? '';
    final published = DateTime.tryParse(note.published);
    final width = MediaQuery.sizeOf(context).width;
    final dpr = MediaQuery.devicePixelRatioOf(context);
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
        // anywhere pauses.
        Row(
          children: [
            Expanded(
              flex: 1,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTap: _previous,
                onLongPressStart: (_) => _progress.stop(),
                onLongPressEnd: (_) => _progress.forward(),
              ),
            ),
            Expanded(
              flex: 2,
              child: GestureDetector(
                behavior: HitTestBehavior.translucent,
                onTap: _next,
                onLongPressStart: (_) => _progress.stop(),
                onLongPressEnd: (_) => _progress.forward(),
              ),
            ),
          ],
        ),
        // Top scrim with progress bars and author.
        Align(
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
                        const Spacer(),
                        if (_canPublishStories && _owns(note))
                          IconButton(
                            color: Colors.white,
                            tooltip: context.l10n.noteDelete,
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
                  ],
                ),
              ),
            ),
          ),
        ),
        if (caption.isNotEmpty)
          Align(
            alignment: Alignment.bottomCenter,
            child: IgnorePointer(
              child: Container(
                width: double.infinity,
                padding: const EdgeInsets.fromLTRB(18, 28, 18, 36),
                decoration: const BoxDecoration(
                  gradient: LinearGradient(
                    begin: Alignment.topCenter,
                    end: Alignment.bottomCenter,
                    colors: [Color(0x00000000), Color(0xCC000000)],
                  ),
                ),
                child: SafeArea(
                  top: false,
                  child: Text(
                    caption,
                    maxLines: 5,
                    overflow: TextOverflow.ellipsis,
                    style: const TextStyle(color: Colors.white, fontSize: 15),
                  ),
                ),
              ),
            ),
          ),
      ],
    );
  }
}
