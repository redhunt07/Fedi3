/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/conversation.dart';
import '../../model/note_models.dart';
import '../../state/app_state.dart';
import '../../state/post_updates.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/note_card.dart';
import '../widgets/skeleton.dart';
import '../widgets/thread_tree.dart';

/// A post in its conversation. The page opens on the post: the posts it
/// answers are above it, back to the first one, and its replies below, each tied
/// by a line to the post it answers.
class NoteDetailScreen extends StatefulWidget {
  const NoteDetailScreen({
    super.key,
    required this.appState,
    required this.activity,
  });

  final AppState appState;
  final Map<String, dynamic> activity;

  @override
  State<NoteDetailScreen> createState() => _NoteDetailScreenState();
}

class _NoteDetailScreenState extends State<NoteDetailScreen> {
  static const _maxAncestors = 60;

  /// How much of the post above shows when the page opens: that there is one.
  static const _peek = 72.0;

  final _conversation = Conversation();
  final _currentKey = GlobalKey();
  final _scroll = ScrollController();
  late final TimelineItem? _current =
      TimelineItem.tryFromActivity(widget.activity);
  late final StreamSubscription<String> _answered;
  Timer? _again;

  /// The first post read answers one that is deleted or not for this account.
  bool _earlierHidden = false;
  bool _loading = false;
  bool _climbing = false;
  bool _looking = false;
  bool _reading = false;
  bool _readAgain = false;
  bool _newestFirst = false;
  bool _peeked = false;

  @override
  void initState() {
    super.initState();
    _answered = PostUpdates.answeredHere.listen((id) {
      if (_conversation.posts.containsKey(id)) unawaited(_readReplies());
    });
    unawaited(_load());
  }

  @override
  void dispose() {
    _again?.cancel();
    unawaited(_answered.cancel());
    _scroll.dispose();
    super.dispose();
  }

  CoreApi? get _api {
    final config = widget.appState.config;
    return config == null ? null : CoreApi(config: config);
  }

  String get _rootId {
    final id = _current!.note.id;
    return _conversation.ancestorsOf(id).firstOrNull ?? id;
  }

  Future<void> _load() async {
    final current = _current;
    final api = _api;
    if (current == null || api == null) return;
    setState(() {
      _loading = _climbing = true;
      _earlierHidden = false;
      _conversation.put(current);
    });
    // What is on this device shows at once, on both sides of the post.
    await Future.wait([
      _loadAncestors(api, _conversation.posts[_rootId]!.note),
      _readReplies(),
    ]);
    if (!mounted) return;
    setState(() {
      _loading = false;
      _looking = true;
    });
    // What never reached this device is read from the servers of the
    // conversation, now that the reader asked for it. It arrives a little at a
    // time, and shows as it does.
    _again = Timer.periodic(
        const Duration(seconds: 3), (_) => unawaited(_readReplies()));
    try {
      final more = await api.fetchNoteReplies(_rootId, limit: 1, network: true);
      _conversation.addMissing(more['missing']);
    } on CoreApiException catch (e) {
      debugPrint('Conversation not read from its servers: $e');
    }
    _again?.cancel();
    if (!mounted) return;
    await _readReplies(whole: true);
    // The servers said how many like the post, too.
    final again = (await api.lookUpPost(current.note.id)).object;
    if (again != null) {
      if (_itemOf(again) case final item?) PostUpdates.seen([item]);
    }
    if (mounted) setState(() => _looking = false);
  }

  /// Climbs from [from] to the first post that can be read.
  Future<void> _loadAncestors(CoreApi api, Note from) async {
    var top = from;
    for (var i = 0; i < _maxAncestors && top.inReplyTo.isNotEmpty; i++) {
      final found = await api.lookUpPost(top.inReplyTo);
      if (!mounted) return;
      final object = found.object;
      final item = object == null ? null : _itemOf(object);
      if (item == null || _conversation.posts.containsKey(item.note.id)) {
        _earlierHidden = found.hidden;
        break;
      }
      // Under the address that the post below answers, if it has another too.
      setState(() => _conversation.putParent(top.id, item));
      top = item.note;
      WidgetsBinding.instance.addPostFrameCallback((_) => _showPeek());
    }
    if (!mounted) return;
    setState(() => _climbing = false);
    WidgetsBinding.instance.addPostFrameCallback((_) => _showPeek());
  }

  /// Lets the end of the post above appear, unless the reader is already
  /// moving.
  void _showPeek() {
    if (_peeked || !mounted || !_scroll.hasClients) return;
    final position = _scroll.position;
    if (position.minScrollExtent >= 0) return;
    _peeked = true;
    if (position.pixels != 0) return;
    unawaited(_scroll.animateTo(math.max(position.minScrollExtent, -_peek),
        duration: UiTokens.motionBase, curve: Curves.easeOut));
  }

  static TimelineItem? _itemOf(Map<String, dynamic> object) {
    final note = Note.tryParse(object);
    if (note == null) return null;
    return TimelineItem.tryFromActivity({
      'id': note.id,
      'type': 'Create',
      'actor': note.attributedTo,
      'object': object,
    });
  }

  /// Shows the replies to the post that this device holds; with [whole], all
  /// those of the conversation, to count them.
  Future<void> _readReplies({bool whole = false}) async {
    final api = _api;
    if (api == null) return;
    if (_reading && !whole) {
      _readAgain = true;
      return;
    }
    _reading = true;
    bool show() {
      if (mounted) setState(() {});
      return mounted;
    }

    try {
      final id = _current!.note.id;
      await _conversation.load(api, id, onLevel: show);
      if (whole && mounted && _rootId != id) {
        await _conversation.load(api, _rootId, onLevel: show);
      }
    } finally {
      _reading = false;
    }
    if (_readAgain && mounted) {
      _readAgain = false;
      await _readReplies();
    }
  }

  void _openWhole() {
    final root = _conversation.posts[_rootId];
    final activity = root?.activity;
    if (activity == null) return;
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) =>
          NoteDetailScreen(appState: widget.appState, activity: activity),
    ));
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final current = _current;
    final edge = postsEdgeToEdge(context);
    final scaffold = postBackground(context);
    if (current == null) {
      return Scaffold(
        backgroundColor: scaffold,
        appBar: AppBar(title: Text(l.noteThreadTitle)),
        body: ListView(
          padding: const EdgeInsets.all(12),
          children: [
            NoteCard(
              appState: widget.appState,
              item: TimelineItem.empty(widget.activity),
              showRawFallback: true,
              rawActivity: widget.activity,
            ),
          ],
        ),
      );
    }

    final id = current.note.id;
    final posts = _conversation.posts;
    final above = _conversation.ancestorsOf(id);
    final root = posts[above.firstOrNull ?? id]!.note;
    final entries = _conversation.entriesUnder(id,
        maxLevel: ThreadRow.maxLevel(context), newestFirst: _newestFirst);
    final count = _conversation.countUnder(id);
    final whole = above.isEmpty ? 0 : _conversation.countUnder(root.id) + 1;
    final earlierMissing = !_climbing && root.inReplyTo.isNotEmpty;
    final postSide = edge ? 14.0 : 18.0;
    final line = threadLineColor(context);

    // A post of the way from the first one to this, all on the same line.
    Widget onLine(Widget child, {required bool first, required bool last}) =>
        CustomPaint(
          painter: ThreadLinePainter(
            color: line,
            x: postSide + 20,
            avatarTop: 12,
            avatarSize: 40,
            link: first ? ThreadLink.none : ThreadLink.straight,
            below: !last,
          ),
          child: child,
        );

    final lead = [
      if (earlierMissing)
        _earlierHidden
            ? _Notice(text: l.threadEarlierHidden)
            : _Notice(
                text: l.threadEarlierMissing, onRetry: () => unawaited(_load()))
      else if (_climbing && root.inReplyTo.isNotEmpty)
        _Notice(text: l.threadLookingForEarlier, busy: true),
      for (final (i, post) in above.indexed)
        onLine(
          NoteCard(
            key: ValueKey(post),
            appState: widget.appState,
            item: posts[post]!,
            style: PostStyle.above,
            isAuthor:
                i > 0 && posts[post]!.note.attributedTo == root.attributedTo,
          ),
          first: i == 0 && root.inReplyTo.isEmpty,
          last: false,
        ),
    ];

    final surface = conversationBackground(context);
    // On a wide screen the conversation is a column: long lines are hard to
    // follow.
    final width = MediaQuery.sizeOf(context).width;
    final side =
        edge ? 0.0 : math.max(12.0, (width - UiTokens.contentMaxWidth) / 2);
    Widget column(Widget child) => ColoredBox(color: surface, child: child);

    return Scaffold(
      backgroundColor: scaffold,
      appBar: AppBar(
        title: Text(l.noteThreadTitle),
        backgroundColor: scaffold,
      ),
      // The page opens on the post: what comes before it grows upwards.
      body: CustomScrollView(
        controller: _scroll,
        center: _currentKey,
        slivers: [
          SliverPadding(
            padding: EdgeInsets.symmetric(horizontal: side),
            sliver: SliverList.builder(
              itemCount: lead.length,
              itemBuilder: (context, index) =>
                  column(lead[lead.length - 1 - index]),
            ),
          ),
          SliverPadding(
            key: _currentKey,
            padding: EdgeInsets.symmetric(horizontal: side),
            sliver: SliverList.list(
              children: [
                column(onLine(
                  NoteCard(
                    appState: widget.appState,
                    item: current,
                    style: PostStyle.focused,
                  ),
                  first: current.note.inReplyTo.isEmpty,
                  last: true,
                )),
                column(const Divider(height: 1)),
                if (!_loading || count > 0)
                  column(_RepliesBar(
                    count: count,
                    newestFirst: _newestFirst,
                    onOrder: (newest) => setState(() => _newestFirst = newest),
                  )),
              ],
            ),
          ),
          SliverPadding(
            padding: EdgeInsets.symmetric(horizontal: side),
            sliver: SliverList.builder(
              itemCount: entries.length,
              itemBuilder: (context, index) {
                final entry = entries[index];
                return column(ThreadRow(
                  key: ValueKey(entry.id),
                  appState: widget.appState,
                  entry: entry,
                  side: postSide,
                  author: root.attributedTo,
                  answered: _conversation.authorAnswered(entry.id),
                  onFold: () => setState(() {
                    final folded = _conversation.folded;
                    if (!folded.remove(entry.id)) folded.add(entry.id);
                  }),
                ));
              },
            ),
          ),
          SliverPadding(
            padding: EdgeInsets.fromLTRB(side, 0, side, 24),
            sliver: SliverList.list(
              children: [
                if (_loading && count == 0)
                  column(Skeleton.posts(count: 2))
                else if (_looking)
                  column(_Notice(text: l.threadLookingForReplies, busy: true)),
                // The other branches of the conversation.
                if (whole > above.length + 1 + count)
                  column(Padding(
                    padding: const EdgeInsets.all(12),
                    child: OutlinedButton.icon(
                      onPressed: _openWhole,
                      icon: const Icon(Icons.forum_outlined, size: 18),
                      label: Text(l.threadShowAll(whole)),
                    ),
                  )),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// A line of the page that is not a post.
class _Notice extends StatelessWidget {
  const _Notice({required this.text, this.busy = false, this.onRetry});

  final String text;
  final bool busy;
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) {
    final color = Theme.of(context).colorScheme.onSurfaceVariant;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      child: Row(
        children: [
          if (busy)
            const SizedBox(
                width: 14,
                height: 14,
                child: CircularProgressIndicator(strokeWidth: 2))
          else
            Icon(Icons.more_vert_rounded, size: 16, color: color),
          const SizedBox(width: 10),
          Expanded(
            child: Text(text,
                style: TextStyle(color: color, fontSize: UiTokens.textMeta)),
          ),
          if (onRetry != null)
            TextButton(
                onPressed: onRetry,
                child: Text(context.l10n.networkErrorRetry)),
        ],
      ),
    );
  }
}

/// Under the post: how many replies it has, and in which order those to the post
/// itself are read: a dialogue always reads from its start.
class _RepliesBar extends StatelessWidget {
  const _RepliesBar({
    required this.count,
    required this.newestFirst,
    required this.onOrder,
  });

  final int count;
  final bool newestFirst;
  final ValueChanged<bool> onOrder;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 6, 6, 6),
      child: Row(
        children: [
          Expanded(
            child: Semantics(
              header: true,
              child: Text(
                l.threadReplies(count),
                style: const TextStyle(
                    fontWeight: FontWeight.w700, fontSize: UiTokens.textBody),
              ),
            ),
          ),
          if (count > 1)
            PopupMenuButton<bool>(
              tooltip: l.threadOrderTooltip,
              onSelected: onOrder,
              itemBuilder: (context) => [
                PopupMenuItem(
                    value: false,
                    child: MenuRow(
                        icon: Icons.arrow_downward_rounded,
                        label: l.threadOrderOldest,
                        selected: !newestFirst)),
                PopupMenuItem(
                    value: true,
                    child: MenuRow(
                        icon: Icons.arrow_upward_rounded,
                        label: l.threadOrderNewest,
                        selected: newestFirst)),
              ],
              child: Padding(
                padding:
                    const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.swap_vert_rounded,
                        size: 18, color: scheme.onSurfaceVariant),
                    const SizedBox(width: 4),
                    Text(
                      newestFirst ? l.threadOrderNewest : l.threadOrderOldest,
                      style: TextStyle(
                          color: scheme.onSurfaceVariant,
                          fontSize: UiTokens.textMeta,
                          fontWeight: FontWeight.w600),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}
