/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/private_post.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/post_layout.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/private_feed.dart';
import 'community_screen.dart';
import 'compose_screen.dart';
import 'private_people_screen.dart';

/// What is shared with few people: the posts for friends and the private
/// communities. Everything here is encrypted for its readers and is never
/// published, searched or boosted.
class PrivateScreen extends StatefulWidget {
  const PrivateScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<PrivateScreen> createState() => _PrivateScreenState();
}

class _PrivateScreenState extends State<PrivateScreen>
    with SingleTickerProviderStateMixin {
  late final _tabs = TabController(length: 2, vsync: this)
    ..addListener(() => setState(() {}));
  StreamSubscription<CoreEvent>? _stream;
  FriendsList? _friends;
  List<Community>? _communities;
  String? _communitiesError;

  @override
  void initState() {
    super.initState();
    _loadFriends();
    _loadCommunities();
    final cfg = widget.appState.config;
    if (cfg != null) {
      // Opening the page reads what arrived.
      unawaited(CoreApi(config: cfg).markPrivateSeen().catchError((_) {}));
      _stream = CoreEventStream(config: cfg)
          .stream(kind: 'chat', reconnect: true)
          .listen((event) {
        if (event.activityType != 'feed' && event.activityType != 'thread') {
          return;
        }
        _loadFriends();
        _loadCommunities();
      }, onError: (_) {});
    }
  }

  @override
  void dispose() {
    final cfg = widget.appState.config;
    if (cfg != null) {
      unawaited(CoreApi(config: cfg).markPrivateSeen().catchError((_) {}));
    }
    _stream?.cancel();
    _tabs.dispose();
    super.dispose();
  }

  CoreApi? get _api {
    final cfg = widget.appState.config;
    return cfg == null ? null : CoreApi(config: cfg);
  }

  Future<void> _loadFriends() async {
    try {
      final list = await _api?.fetchFriends();
      if (mounted && list != null) setState(() => _friends = list);
    } catch (_) {
      // The header shows no count until the next change.
    }
  }

  Future<void> _loadCommunities() async {
    try {
      final list = await _api?.fetchCommunities();
      if (!mounted || list == null) return;
      setState(() {
        _communities = list;
        _communitiesError = null;
      });
    } catch (e) {
      if (mounted) setState(() => _communitiesError = e.toString());
    }
  }

  Future<void> _manageFriends() async {
    await Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => FriendsScreen(appState: widget.appState)));
    await _loadFriends();
  }

  void _writeToFriends() {
    if (_friends?.friends.isEmpty ?? true) {
      // Nobody would read it: the list comes first.
      _manageFriends();
      return;
    }
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ComposeScreen(
          appState: widget.appState, audience: const FriendsAudience()),
    ));
  }

  Future<void> _openCommunity(Community community) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) =>
          CommunityScreen(appState: widget.appState, community: community),
    ));
    await _loadCommunities();
  }

  Future<void> _newCommunity() async {
    final l = context.l10n;
    final controller = TextEditingController();
    final title = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.privateCommunityNew),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.privateCommunityNewHint),
            const SizedBox(height: 12),
            TextField(
              controller: controller,
              autofocus: true,
              maxLength: 80,
              textCapitalization: TextCapitalization.sentences,
              decoration: InputDecoration(labelText: l.privateCommunityName),
              onSubmitted: (value) => Navigator.of(context).pop(value),
            ),
          ],
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(controller.text),
              child: Text(l.privateCommunityCreate)),
        ],
      ),
    );
    final name = title?.trim() ?? '';
    final api = _api;
    if (name.isEmpty || api == null || !mounted) return;
    final members = await Navigator.of(context).push(
      MaterialPageRoute<List<String>>(
        builder: (_) => PeoplePickerScreen(
          appState: widget.appState,
          title: l.privateCommunityInvite,
          confirm: l.privateCommunityCreate,
        ),
      ),
    );
    if (members == null || members.isEmpty || !mounted) return;
    try {
      final threadId = await api.createCommunity(title: name, members: members);
      await _loadCommunities();
      if (!mounted) return;
      await _openCommunity(Community(
          threadId: threadId,
          title: name,
          members: members.length + 1,
          owner: true));
    } catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(l.composeErrGeneric('$e'))));
    }
  }

  Widget _friendsHeader(BuildContext context) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final edge = postsEdgeToEdge(context);
    final count = _friends?.friends.length;
    return Padding(
      padding: edge
          ? const EdgeInsets.fromLTRB(12, 12, 12, 4)
          : const EdgeInsets.only(bottom: 4),
      child: Material(
        color: scheme.primary.withAlpha(18),
        borderRadius: BorderRadius.circular(UiTokens.radiusCard),
        child: InkWell(
          borderRadius: BorderRadius.circular(UiTokens.radiusCard),
          onTap: _manageFriends,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(14, 12, 8, 12),
            child: Row(
              children: [
                Icon(Icons.star_rounded, color: scheme.primary),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        count == null
                            ? l.privateFriendsTitle
                            : l.privateFriendsCount(count),
                        style: const TextStyle(fontWeight: FontWeight.w700),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        l.privateFriendsHeaderHint,
                        style: TextStyle(
                            color: scheme.onSurfaceVariant,
                            fontSize: UiTokens.textMeta),
                      ),
                    ],
                  ),
                ),
                Icon(Icons.chevron_right_rounded,
                    color: scheme.onSurfaceVariant),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _communitiesTab(BuildContext context) {
    final l = context.l10n;
    final communities = _communities;
    if (communities == null) {
      return _communitiesError == null
          ? const Center(child: CircularProgressIndicator())
          : Padding(
              padding: const EdgeInsets.all(16),
              child: NetworkErrorCard(
                  message: _communitiesError!, onRetry: _loadCommunities),
            );
    }
    if (communities.isEmpty) {
      return EmptyState(
        icon: Icons.lock_outline_rounded,
        title: l.privateCommunitiesEmpty,
        message: l.privateCommunitiesEmptyHint,
        action: FilledButton.icon(
          onPressed: _newCommunity,
          icon: const Icon(Icons.add_rounded),
          label: Text(l.privateCommunityNew),
        ),
      );
    }
    final scheme = Theme.of(context).colorScheme;
    return RefreshIndicator(
      onRefresh: _loadCommunities,
      child: ListView.separated(
        padding: const EdgeInsets.fromLTRB(12, 12, 12, 96),
        itemCount: communities.length,
        separatorBuilder: (_, __) => const SizedBox(height: 6),
        itemBuilder: (context, index) {
          final community = communities[index];
          return Card(
            margin: EdgeInsets.zero,
            elevation: 0,
            child: ListTile(
              onTap: () => _openCommunity(community),
              leading: CircleAvatar(
                backgroundColor: scheme.primary.withAlpha(30),
                child: Icon(Icons.lock_rounded, color: scheme.primary),
              ),
              title: Text(
                community.title.isEmpty ? l.privateCommunity : community.title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontWeight: FontWeight.w700),
              ),
              subtitle: Text(l.privateCommunityMembers(community.members)),
              trailing: const Icon(Icons.chevron_right_rounded),
            ),
          );
        },
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final friendsTab = _tabs.index == 0;
    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(
        title: Text(l.privateTitle),
        bottom: TabBar(
          controller: _tabs,
          tabs: [
            Tab(text: l.privateFriends),
            Tab(text: l.privateCommunities),
          ],
        ),
      ),
      floatingActionButton: friendsTab
          ? FloatingActionButton.extended(
              onPressed: _writeToFriends,
              icon: const Icon(Icons.edit_rounded),
              label: Text(l.privateWriteFriends),
            )
          : (_communities?.isNotEmpty ?? false)
              ? FloatingActionButton.extended(
                  onPressed: _newCommunity,
                  icon: const Icon(Icons.add_rounded),
                  label: Text(l.privateCommunityNew),
                )
              : null,
      body: TabBarView(
        controller: _tabs,
        children: [
          PrivateFeed(
            appState: widget.appState,
            header: _friendsHeader(context),
            empty: EmptyState(
              icon: Icons.star_outline_rounded,
              title: l.privateFriendsNoPosts,
              message: l.privateFriendsNoPostsHint,
            ),
          ),
          Center(
            child: ConstrainedBox(
              constraints:
                  const BoxConstraints(maxWidth: UiTokens.contentMaxWidth),
              child: _communitiesTab(context),
            ),
          ),
        ],
      ),
    );
  }
}
