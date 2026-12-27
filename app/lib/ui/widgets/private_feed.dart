/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../model/private_post.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../screens/private_post_screen.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import 'network_error_card.dart';
import 'private_post_card.dart';
import 'skeleton.dart';

/// A list of private posts, newest first: those for friends, or those of the
/// community [threadId]. It follows what arrives while it is open.
class PrivateFeed extends StatefulWidget {
  const PrivateFeed({
    super.key,
    required this.appState,
    required this.empty,
    this.threadId,
    this.header,
  });

  final AppState appState;
  final String? threadId;

  /// Shown above the posts, and above [empty] when there are none.
  final Widget? header;
  final Widget empty;

  @override
  State<PrivateFeed> createState() => _PrivateFeedState();
}

class _PrivateFeedState extends State<PrivateFeed> {
  static const _events = {'post', 'react', 'delete', 'feed'};

  final _scroll = ScrollController();
  StreamSubscription<CoreEvent>? _stream;
  Timer? _debounce;
  List<PrivatePost> _posts = const [];
  String? _next;
  bool _loading = true;
  bool _loadingMore = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _scroll.addListener(_onScroll);
    _load();
    final cfg = widget.appState.config;
    if (cfg != null) {
      _stream = CoreEventStream(config: cfg)
          .stream(kind: 'chat', reconnect: true)
          .listen((event) {
        if (event.kind != 'chat' || !_events.contains(event.activityType)) {
          return;
        }
        // Several reactions in a row read the list once.
        _debounce?.cancel();
        _debounce = Timer(const Duration(milliseconds: 300), _load);
      }, onError: (_) {});
    }
  }

  @override
  void dispose() {
    _debounce?.cancel();
    _stream?.cancel();
    _scroll.dispose();
    super.dispose();
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null ? null : CoreApi(config: cfg);
  }

  /// Reads again as many posts as are shown, so that the place is kept.
  Future<void> _load() async {
    final api = _api;
    if (api == null || !mounted) return;
    try {
      final (posts, next) = await api.fetchPrivateFeed(
        threadId: widget.threadId,
        limit: _posts.length.clamp(30, 100),
      );
      if (!mounted) return;
      setState(() {
        _posts = posts;
        _next = next;
        _error = null;
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = e.toString();
        _loading = false;
      });
    }
  }

  Future<void> _loadMore() async {
    final api = _api;
    final cursor = _next;
    if (api == null || cursor == null || _loadingMore) return;
    setState(() => _loadingMore = true);
    try {
      final (posts, next) =
          await api.fetchPrivateFeed(threadId: widget.threadId, cursor: cursor);
      if (!mounted) return;
      final known = {for (final p in _posts) p.id};
      setState(() {
        _posts = [..._posts, ...posts.where((p) => !known.contains(p.id))];
        _next = next;
      });
    } catch (_) {
      // The next scroll tries again.
    } finally {
      if (mounted) setState(() => _loadingMore = false);
    }
  }

  void _onScroll() {
    if (_scroll.position.extentAfter < 600) _loadMore();
  }

  void _open(PrivatePost post, {bool answer = false}) {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => PrivatePostScreen(
          appState: widget.appState, post: post, answer: answer),
    ));
  }

  @override
  Widget build(BuildContext context) {
    final edge = postsEdgeToEdge(context);
    if (_loading) return Skeleton.posts();
    final header = widget.header;
    final extra = header == null ? 0 : 1;
    Widget child;
    if (_error != null && _posts.isEmpty) {
      child = ListView(
        padding: const EdgeInsets.all(16),
        children: [
          if (header != null) header,
          NetworkErrorCard(message: _error!, onRetry: _load),
        ],
      );
    } else if (_posts.isEmpty) {
      child = LayoutBuilder(
        builder: (context, box) => SingleChildScrollView(
          physics: const AlwaysScrollableScrollPhysics(),
          child: ConstrainedBox(
            constraints: BoxConstraints(minHeight: box.maxHeight),
            child: Column(
              children: [
                if (header != null) header,
                widget.empty,
              ],
            ),
          ),
        ),
      );
    } else {
      child = ListView.separated(
        controller: _scroll,
        physics: const AlwaysScrollableScrollPhysics(),
        padding: edge
            ? const EdgeInsets.only(bottom: 96)
            : const EdgeInsets.fromLTRB(16, 16, 16, 96),
        itemCount: _posts.length + extra,
        separatorBuilder: (_, __) => SizedBox(height: edge ? 0 : 12),
        itemBuilder: (context, index) {
          if (index < extra) return header!;
          final post = _posts[index - extra];
          return PrivatePostCard(
            key: ValueKey(post.id),
            appState: widget.appState,
            post: post,
            onChanged: _load,
            onOpen: () => _open(post),
            onReply: () => _open(post, answer: true),
          );
        },
      );
    }
    return RefreshIndicator(
      onRefresh: _load,
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
          child: child,
        ),
      ),
    );
  }
}
