/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/note_models.dart';
import '../../services/object_repository.dart';
import '../../state/app_state.dart';
import '../utils/post_layout.dart';
import '../widgets/skeleton.dart';
import '../widgets/network_error_card.dart';
import '../widgets/note_card.dart';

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
  final _notes = <String, Note>{};
  final _children = <String, List<String>>{};
  final _parentsById = <String, String>{};
  final _collapsed = <String>{};
  final _nodeKeys = <String, GlobalKey>{};
  final ScrollController _scroll = ScrollController();
  String? _rootId;
  String? _currentId;
  bool _loading = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_loadContext());
  }

  Future<void> _loadContext() async {
    final item = TimelineItem.tryFromActivity(widget.activity);
    final current = item?.note;
    if (current == null) return;
    _currentId = current.id;

    setState(() {
      _loading = true;
      _error = null;
      _notes.clear();
      _children.clear();
      _parentsById.clear();
    });

    try {
      final api = CoreApi(config: widget.appState.config!);
      _addNote(current);
      var top = current;
      var cur = current.inReplyTo.trim();
      for (var i = 0; i < 10; i++) {
        if (cur.isEmpty) break;
        Map<String, dynamic>? obj = await api.fetchCachedObject(cur);
        obj ??= await ObjectRepository.instance.fetchObject(cur);
        if (obj == null) break;
        final note = Note.tryParse(obj);
        if (note == null) break;
        _addNote(note);
        top = note;
        cur = note.inReplyTo.trim();
      }

      // The highest ancestor we could resolve is the visible root, even when
      // the real root is further up (more than ten levels or unreachable).
      _rootId = top.id;

      // Breadth-first, one level at a time with a few requests in flight:
      // a reply tree of 50 notes used to cost 50 sequential round trips.
      final seen = <String>{_rootId!};
      var frontier = <String>[_rootId!];
      const maxNodes = 200;
      const parallel = 6;
      while (frontier.isNotEmpty && _notes.length < maxNodes) {
        final next = <String>[];
        for (var i = 0; i < frontier.length; i += parallel) {
          final batch = frontier.skip(i).take(parallel);
          final pages = await Future.wait(batch.map((id) async {
            try {
              return await api.fetchNoteReplies(id, limit: 50);
            } catch (_) {
              return const <String, dynamic>{};
            }
          }));
          for (final resp in pages) {
            final items = (resp['items'] as List<dynamic>? ?? const [])
                .whereType<Map>()
                .map((m) => m.cast<String, dynamic>());
            for (final a in items) {
              final note = _noteFromActivity(a);
              if (note == null) continue;
              final nid = note.id.trim();
              if (nid.isEmpty || seen.contains(nid)) continue;
              _addNote(note);
              seen.add(nid);
              next.add(nid);
              if (_notes.length >= maxNodes) break;
            }
          }
          if (_notes.length >= maxNodes) break;
          // Show what arrived so far instead of a spinner for the whole tree.
          if (mounted) setState(_rebuildChildren);
        }
        frontier = next;
      }

      _rebuildChildren();
    } catch (e) {
      _error = e.toString();
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  void _addNote(Note note) {
    final id = note.id.trim();
    if (id.isEmpty) return;
    _notes[id] = note;
    final parent = note.inReplyTo.trim();
    if (parent.isNotEmpty) {
      _parentsById[id] = parent;
    }
  }

  void _rebuildChildren() {
    _children.clear();
    for (final entry in _notes.entries) {
      final parent = _parentsById[entry.key];
      if (parent == null) continue;
      if (!_notes.containsKey(parent)) continue;
      _children.putIfAbsent(parent, () => []).add(entry.key);
    }
  }

  Note? _noteFromActivity(Map<String, dynamic> activity) {
    final item = TimelineItem.tryFromActivity(activity);
    return item?.note;
  }

  @override
  Widget build(BuildContext context) {
    final item = TimelineItem.tryFromActivity(widget.activity);
    final rootId = _rootId ?? item?.note.id ?? '';
    final entries = _flattenThread(rootId);
    final edge = postsEdgeToEdge(context);
    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(title: Text(context.l10n.noteThreadTitle)),
      body: ListView(
        controller: _scroll,
        padding:
            edge ? const EdgeInsets.only(bottom: 12) : const EdgeInsets.all(12),
        children: [
          if (_error != null)
            NetworkErrorCard(
              message: _error,
              onRetry: _loadContext,
              compact: true,
            ),
          if (_loading) Skeleton.posts(count: 2),
          if (entries.isNotEmpty)
            for (final entry in entries)
              _ThreadNodeRow(
                key: _nodeKeys.putIfAbsent(entry.note.id, () => GlobalKey()),
                appState: widget.appState,
                note: entry.note,
                depth: entry.depth,
                isRoot: entry.note.id == rootId,
                isCurrent: entry.note.id == _currentId,
                replyCount: _children[entry.note.id]?.length ?? 0,
                collapsed: _collapsed.contains(entry.note.id),
                onToggleCollapse: () {
                  setState(() {
                    if (_collapsed.contains(entry.note.id)) {
                      _collapsed.remove(entry.note.id);
                    } else {
                      _collapsed.add(entry.note.id);
                    }
                  });
                },
                onJumpToParent: () => _jumpToParent(entry.note.id),
              ),
          if (entries.isEmpty && item != null)
            NoteCard(
              appState: widget.appState,
              item: item,
              elevated: true,
              showRawFallback: true,
              rawActivity: widget.activity,
              autoExpandThread: true,
              autoExpandReplies: true,
            ),
          if (entries.isEmpty && item == null)
            NoteCard(
              appState: widget.appState,
              item: TimelineItem(
                activityId: (widget.activity['id'] as String?)?.trim() ?? '',
                activityType:
                    (widget.activity['type'] as String?)?.trim() ?? '',
                actor: (widget.activity['actor'] as String?)?.trim() ?? '',
                note: Note(
                  id: '',
                  attributedTo: '',
                  contentHtml: '',
                  summary: '',
                  sensitive: false,
                  published: '',
                  inReplyTo: '',
                  attachments: const [],
                  emojis: const [],
                  hashtags: const [],
                ),
                boostedBy: '',
                inReplyToPreview: null,
                quotePreview: null,
              ),
              showRawFallback: true,
              rawActivity: widget.activity,
            ),
        ],
      ),
    );
  }

  List<_ThreadEntry> _flattenThread(String rootId) {
    final out = <_ThreadEntry>[];
    if (!_notes.containsKey(rootId)) return out;
    void walk(String id, int depth) {
      final note = _notes[id];
      if (note == null) return;
      out.add(_ThreadEntry(note: note, depth: depth));
      if (_collapsed.contains(id)) return;
      final kids = _children[id] ?? const [];
      final sorted = kids.toList()
        ..sort((a, b) {
          final da = DateTime.tryParse(_notes[a]?.published ?? '') ??
              DateTime.fromMillisecondsSinceEpoch(0);
          final db = DateTime.tryParse(_notes[b]?.published ?? '') ??
              DateTime.fromMillisecondsSinceEpoch(0);
          return da.compareTo(db);
        });
      for (final k in sorted) {
        walk(k, depth + 1);
      }
    }

    walk(rootId, 0);
    return out;
  }

  void _jumpToParent(String noteId) {
    final parent = _parentsById[noteId];
    if (parent == null) return;
    final key = _nodeKeys[parent];
    if (key == null) return;
    final ctx = key.currentContext;
    if (ctx == null) return;
    Scrollable.ensureVisible(ctx,
        duration: const Duration(milliseconds: 250), curve: Curves.easeOut);
  }
}

class _ThreadEntry {
  const _ThreadEntry({required this.note, required this.depth});

  final Note note;
  final int depth;
}

class _ThreadNodeRow extends StatelessWidget {
  const _ThreadNodeRow({
    super.key,
    required this.appState,
    required this.note,
    required this.depth,
    required this.isRoot,
    required this.isCurrent,
    required this.replyCount,
    required this.collapsed,
    required this.onToggleCollapse,
    required this.onJumpToParent,
  });

  final AppState appState;
  final Note note;
  final int depth;
  final bool isRoot;
  final bool isCurrent;
  final int replyCount;
  final bool collapsed;
  final VoidCallback onToggleCollapse;
  final VoidCallback onJumpToParent;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final narrow = postsEdgeToEdge(context);
    // Indentation stops growing past a few levels so deep replies keep a
    // readable width on phones; the "In reply to" link keeps the relation.
    final maxRails = narrow ? 3 : 6;
    final rails = depth.clamp(0, maxRails);
    final flattened = depth > maxRails;

    Widget body = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (flattened)
          Padding(
            padding: const EdgeInsets.only(left: 8, top: 4),
            child: TextButton.icon(
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8),
              ),
              onPressed: onJumpToParent,
              icon: const Icon(Icons.subdirectory_arrow_right, size: 16),
              label: Text(context.l10n.noteThreadUp),
            ),
          ),
        NoteCard(
          appState: appState,
          item: TimelineItem(
            activityId: note.id,
            activityType: 'Create',
            actor: note.attributedTo,
            note: note,
            boostedBy: '',
            inReplyToPreview: null,
            quotePreview: null,
          ),
          elevated: isCurrent,
          showRawFallback: false,
          autoExpandThread: false,
          autoExpandReplies: false,
        ),
        if (replyCount > 0)
          Padding(
            padding: const EdgeInsets.only(left: 8, bottom: 4),
            child: TextButton.icon(
              style: TextButton.styleFrom(
                visualDensity: VisualDensity.compact,
                padding: const EdgeInsets.symmetric(horizontal: 8),
              ),
              onPressed: onToggleCollapse,
              icon: Icon(
                collapsed ? Icons.expand_more : Icons.expand_less,
                size: 18,
              ),
              label: Text(
                '${collapsed ? context.l10n.noteShowReplies : context.l10n.noteHideReplies} ($replyCount)',
              ),
            ),
          ),
      ],
    );
    if (isCurrent || isRoot) {
      body = DecoratedBox(
        decoration: BoxDecoration(
          color: scheme.primary.withAlpha(isCurrent ? 18 : 10),
          borderRadius: narrow ? null : BorderRadius.circular(16),
        ),
        child: body,
      );
    }
    // Thread rails: one thin line per level, drawn as a left border so it
    // stretches with the content.
    for (var level = rails; level >= 1; level--) {
      final innermost = level == rails;
      body = Container(
        margin: const EdgeInsets.only(left: 10),
        padding: const EdgeInsets.only(left: 8),
        decoration: BoxDecoration(
          border: Border(
            left: BorderSide(
              color: innermost
                  ? scheme.primary.withAlpha(110)
                  : scheme.outlineVariant.withAlpha(140),
              width: 2,
            ),
          ),
        ),
        child: body,
      );
    }
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: body,
    );
  }
}
