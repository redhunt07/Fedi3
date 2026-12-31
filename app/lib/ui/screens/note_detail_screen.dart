/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/note_card.dart';
import '../widgets/skeleton.dart';

/// A post in its conversation. The page opens on the post: the posts it
/// answers are above it, back to the first one, and the replies below, each
/// under the post it answers and in order of time.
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
  static const _maxAncestors = 20;
  static const _maxPosts = 200;
  static const _parallel = 6;

  /// The posts of the conversation, by the id of their post.
  final _posts = <String, TimelineItem>{};
  final _children = <String, List<String>>{};
  final _collapsed = <String>{};
  final _nodeKeys = <String, GlobalKey>{};
  final _currentKey = GlobalKey();
  late final TimelineItem? _current =
      TimelineItem.tryFromActivity(widget.activity);
  String? _rootId;

  /// The first post read answers one that is deleted or not for this account.
  bool _earlierHidden = false;
  bool _loading = false;
  bool _looking = false;
  bool _newestFirst = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    final current = _current;
    final config = widget.appState.config;
    if (current == null || config == null) return;
    final api = CoreApi(config: config);
    setState(() {
      _loading = true;
      _error = null;
      _earlierHidden = false;
      _posts
        ..clear()
        ..[current.note.id] = current;
      _children.clear();
    });
    try {
      final root = await _loadAncestors(api, current.note);
      if (!mounted) return;
      setState(() => _rootId = root);
      await _loadReplies(api, root);
      if (!mounted) return;
      setState(() {
        _loading = false;
        _looking = true;
      });
      // What never reached this device is read from the servers of the
      // conversation, now that the reader asked for it.
      final more = await api.fetchNoteReplies(root, limit: 1, network: true);
      if (mounted && (more['fetched'] as int? ?? 0) > 0) {
        await _loadReplies(api, root);
      }
    } catch (e) {
      if (mounted && _posts.length < 2) _error = e.toString();
    } finally {
      if (mounted) {
        setState(() {
          _loading = false;
          _looking = false;
        });
      }
    }
  }

  /// Climbs from [from] to the first post that can be read. Returns its id.
  Future<String> _loadAncestors(CoreApi api, Note from) async {
    var top = from;
    for (var i = 0; i < _maxAncestors && top.inReplyTo.isNotEmpty; i++) {
      final found = await api.lookUpPost(top.inReplyTo);
      final object = found.object;
      final item = object == null ? null : _itemOf(object);
      if (item == null) {
        _earlierHidden = found.hidden;
        break;
      }
      _posts[item.note.id] = item;
      top = item.note;
    }
    return top.id;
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

  /// Reads the replies under [root] one level at a time, a few posts at once,
  /// and shows each level as it arrives.
  Future<void> _loadReplies(CoreApi api, String root) async {
    final seen = <String>{root};
    var level = [root];
    while (level.isNotEmpty && _posts.length < _maxPosts) {
      final next = <String>[];
      for (var i = 0; i < level.length; i += _parallel) {
        final pages = await Future.wait(
          level.skip(i).take(_parallel).map((id) => api
              .fetchNoteReplies(id, limit: 50)
              .catchError((Object _) => const <String, dynamic>{})),
        );
        for (final page in pages) {
          for (final raw in page['items'] as List<dynamic>? ?? const []) {
            if (raw is! Map || _posts.length >= _maxPosts) continue;
            final item = TimelineItem.tryFromActivity(raw.cast());
            if (item == null || !seen.add(item.note.id)) continue;
            _posts[item.note.id] = item;
            next.add(item.note.id);
          }
        }
        if (!mounted) return;
        setState(_rebuildChildren);
      }
      level = next;
    }
    if (mounted) setState(_rebuildChildren);
  }

  void _rebuildChildren() {
    _children.clear();
    for (final MapEntry(key: id, value: item) in _posts.entries) {
      final parent = item.note.inReplyTo;
      if (_posts.containsKey(parent)) (_children[parent] ??= []).add(id);
    }
    int byTime(String a, String b) =>
        _posts[a]!.note.published.compareTo(_posts[b]!.note.published);
    for (final MapEntry(key: parent, value: replies) in _children.entries) {
      // A dialogue reads from its start; only the replies to the first post
      // follow the order that the reader chose.
      replies.sort(
          parent == _rootId && _newestFirst ? (a, b) => byTime(b, a) : byTime);
    }
  }

  /// The conversation from its first post, each reply after the post it
  /// answers.
  List<_ThreadEntry> _flatten(String rootId) {
    final out = <_ThreadEntry>[];
    void walk(String id, int depth) {
      final item = _posts[id];
      if (item == null) return;
      out.add(_ThreadEntry(item: item, depth: depth));
      if (_collapsed.contains(id)) return;
      for (final reply in _children[id] ?? const <String>[]) {
        walk(reply, depth + 1);
      }
    }

    walk(rootId, 0);
    return out;
  }

  void _toggle(String id) => setState(() {
        if (!_collapsed.remove(id)) _collapsed.add(id);
      });

  void _jumpToParent(String id) {
    final target = _nodeKeys[_posts[id]?.note.inReplyTo]?.currentContext;
    if (target == null) return;
    Scrollable.ensureVisible(target,
        duration: UiTokens.motionBase, curve: Curves.easeOut);
  }

  void _setOrder(bool newestFirst) => setState(() {
        _newestFirst = newestFirst;
        _rebuildChildren();
      });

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

    final rootId = _rootId ?? current.note.id;
    final entries = _flatten(rootId);
    // Until the posts above are read, and if the post is under a collapsed
    // one, the page stays on its first post.
    final at = entries.indexWhere((e) => e.item.note.id == current.note.id);
    final first = at < 0 ? 0 : at;
    final earlierMissing =
        !_loading && (_posts[rootId]?.note.inReplyTo.isNotEmpty ?? false);

    Widget row(int index) {
      final entry = entries[index];
      final id = entry.item.note.id;
      final node = _ThreadNodeRow(
        key: _nodeKeys.putIfAbsent(id, GlobalKey.new),
        appState: widget.appState,
        item: entry.item,
        depth: entry.depth,
        isCurrent: id == current.note.id,
        answered: replyTargetLabel(
            _posts[entry.item.note.inReplyTo]?.note.attributedTo ??
                entry.item.note.inReplyTo),
        replyCount: _children[id]?.length ?? 0,
        // The replies to the first post have their own bar, with the order.
        collapsible: id != rootId,
        collapsed: _collapsed.contains(id),
        onToggleCollapse: () => _toggle(id),
        onJumpToParent: () => _jumpToParent(id),
      );
      if (id != rootId) return node;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (earlierMissing)
            _earlierHidden
                ? _Notice(text: l.threadEarlierHidden)
                : _Notice(
                    text: l.threadEarlierMissing,
                    onRetry: () => unawaited(_load())),
          node,
          if (!_loading || _posts.length > 1)
            _RepliesBar(
              count: _posts.length - 1,
              newestFirst: _newestFirst,
              onOrder: _setOrder,
            ),
        ],
      );
    }

    final side = edge ? 0.0 : 12.0;
    return Scaffold(
      backgroundColor: scaffold,
      appBar: AppBar(
        title: Text(l.noteThreadTitle),
        backgroundColor: scaffold,
      ),
      // The page opens on the post: what comes before it grows upwards.
      body: CustomScrollView(
        center: _currentKey,
        slivers: [
          SliverPadding(
            padding: EdgeInsets.symmetric(horizontal: side),
            sliver: SliverList.builder(
              itemCount: first,
              itemBuilder: (context, index) => row(first - 1 - index),
            ),
          ),
          SliverPadding(
            key: _currentKey,
            padding: EdgeInsets.fromLTRB(side, edge ? 0 : 12, side, 0),
            sliver: SliverList.builder(
              itemCount: entries.length - first,
              itemBuilder: (context, index) => row(first + index),
            ),
          ),
          SliverPadding(
            padding: EdgeInsets.fromLTRB(side, 0, side, 24),
            sliver: SliverList.list(
              children: [
                if (_error case final error?)
                  NetworkErrorCard(
                      message: error, onRetry: _load, compact: true),
                if (_loading)
                  Skeleton.posts(count: 2)
                else if (_looking)
                  _Notice(text: l.threadLookingForReplies, busy: true),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _ThreadEntry {
  const _ThreadEntry({required this.item, required this.depth});

  final TimelineItem item;
  final int depth;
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

/// Under the first post: how many replies the conversation has, and in which
/// order the replies to the first post are read.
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

class _ThreadNodeRow extends StatelessWidget {
  const _ThreadNodeRow({
    super.key,
    required this.appState,
    required this.item,
    required this.depth,
    required this.isCurrent,
    required this.answered,
    required this.replyCount,
    required this.collapsible,
    required this.collapsed,
    required this.onToggleCollapse,
    required this.onJumpToParent,
  });

  final AppState appState;
  final TimelineItem item;
  final int depth;
  final bool isCurrent;

  /// `@user@host` of whom the post answers.
  final String answered;
  final int replyCount;
  final bool collapsible;
  final bool collapsed;
  final VoidCallback onToggleCollapse;
  final VoidCallback onJumpToParent;

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final narrow = postsEdgeToEdge(context);
    // Indentation stops growing past a few levels so deep replies keep a
    // readable width on phones; the "In reply to" link keeps the relation.
    final maxRails = narrow ? 3 : 6;
    final rails = depth.clamp(0, maxRails);
    final quiet = TextButton.styleFrom(
      visualDensity: VisualDensity.compact,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      foregroundColor: scheme.onSurfaceVariant,
    );

    Widget body = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // Where the lines no longer say it, and on the post the page opened
        // on, whose conversation starts above it.
        if (depth > maxRails || (isCurrent && depth > 0))
          Padding(
            padding: const EdgeInsets.only(left: 8, top: 4),
            child: TextButton.icon(
              style: quiet,
              onPressed: onJumpToParent,
              icon: const Icon(Icons.arrow_upward_rounded, size: 16),
              label: Text('${l.noteThreadUp} $answered'),
            ),
          ),
        NoteCard(
          appState: appState,
          item: item,
          elevated: isCurrent,
          inThread: true,
        ),
        if (collapsible && replyCount > 0)
          Padding(
            padding: const EdgeInsets.only(left: 8, bottom: 4),
            child: TextButton.icon(
              style: quiet,
              onPressed: onToggleCollapse,
              icon: Icon(
                collapsed
                    ? Icons.expand_more_rounded
                    : Icons.expand_less_rounded,
                size: 18,
              ),
              label: Text(collapsed
                  ? l.noteRepliesShow(replyCount)
                  : l.noteHideReplies),
            ),
          ),
      ],
    );
    if (isCurrent) {
      body = DecoratedBox(
        decoration: BoxDecoration(
          color: scheme.primary.withAlpha(18),
          borderRadius:
              narrow ? null : BorderRadius.circular(UiTokens.radiusCard),
        ),
        child: body,
      );
    }
    body = Padding(padding: const EdgeInsets.only(bottom: 4), child: body);
    // Thread rails: one thin line per level, drawn as a left border so it
    // stretches with the content and runs unbroken from post to post.
    for (var level = rails; level >= 1; level--) {
      body = Container(
        margin: const EdgeInsets.only(left: 10),
        padding: const EdgeInsets.only(left: 8),
        decoration: BoxDecoration(
          border: Border(
            left: BorderSide(
              color: level == rails
                  ? scheme.primary.withAlpha(110)
                  : scheme.outlineVariant.withAlpha(140),
              width: 2,
            ),
          ),
        ),
        child: body,
      );
    }
    return body;
  }
}
