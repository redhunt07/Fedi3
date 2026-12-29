/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/private_post.dart';
import '../../state/app_state.dart';
import '../utils/post_layout.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/private_feed.dart';
import 'compose_screen.dart';
import 'private_people_screen.dart';

/// The posts of a private community: every member reads and writes them, and
/// nobody else can.
class CommunityScreen extends StatefulWidget {
  const CommunityScreen({
    super.key,
    required this.appState,
    required this.community,
  });

  final AppState appState;
  final Community community;

  @override
  State<CommunityScreen> createState() => _CommunityScreenState();
}

class _CommunityScreenState extends State<CommunityScreen> {
  late String _title = widget.community.title;

  Community get _community => widget.community;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  void _compose() {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => ComposeScreen(
        appState: widget.appState,
        audience:
            CommunityAudience(threadId: _community.threadId, title: _title),
      ),
    ));
  }

  void _members() {
    Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => CommunityMembersScreen(
          appState: widget.appState, community: _community),
    ));
  }

  Future<void> _rename() async {
    final l = context.l10n;
    final controller = TextEditingController(text: _title);
    final title = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.privateCommunityRename),
        content: TextField(
          controller: controller,
          autofocus: true,
          maxLength: 80,
          decoration: InputDecoration(labelText: l.privateCommunityName),
          onSubmitted: (value) => Navigator.of(context).pop(value),
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(controller.text),
              child: Text(l.save)),
        ],
      ),
    );
    final name = title?.trim() ?? '';
    if (name.isEmpty || name == _title || !mounted) return;
    try {
      await _api.updateChatThreadTitle(
          threadId: _community.threadId, title: name);
      if (mounted) setState(() => _title = name);
    } catch (e) {
      if (mounted) _fail(e);
    }
  }

  /// The creator deletes the community for everybody; a member leaves it.
  Future<void> _leave() async {
    final l = context.l10n;
    final owner = _community.owner;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(owner ? l.privateCommunityDelete : l.privateCommunityLeave),
        content: Text(
            owner ? l.privateCommunityDeleteHint : l.privateCommunityLeaveHint),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(
                  owner ? l.privateCommunityDelete : l.privateCommunityLeave)),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    try {
      if (owner) {
        await _api.deleteChatThread(threadId: _community.threadId);
      } else {
        await _api.leaveChatThread(threadId: _community.threadId);
      }
      if (mounted) Navigator.of(context).pop();
    } catch (e) {
      if (mounted) _fail(e);
    }
  }

  void _fail(Object error) => ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text(context.l10n.composeErrGeneric('$error'))));

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    return Scaffold(
      backgroundColor: postBackground(context),
      appBar: AppBar(
        title: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.lock_rounded, size: 18),
            const SizedBox(width: 8),
            Flexible(child: Text(_title, overflow: TextOverflow.ellipsis)),
          ],
        ),
        actions: [
          IconButton(
            tooltip: l.chatMembers,
            onPressed: _members,
            icon: const Icon(Icons.group_outlined),
          ),
          PopupMenuButton<VoidCallback>(
            onSelected: (action) => action(),
            itemBuilder: (context) => [
              PopupMenuItem(
                  value: _rename,
                  child: MenuRow(
                      icon: Icons.edit_outlined,
                      label: l.privateCommunityRename)),
              PopupMenuItem(
                value: _leave,
                child: MenuRow(
                    icon: _community.owner
                        ? Icons.delete_outline_rounded
                        : Icons.logout_rounded,
                    label: _community.owner
                        ? l.privateCommunityDelete
                        : l.privateCommunityLeave,
                    danger: true),
              ),
            ],
          ),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: _compose,
        icon: const Icon(Icons.edit_rounded),
        label: Text(l.privateWrite),
      ),
      body: PrivateFeed(
        appState: widget.appState,
        threadId: _community.threadId,
        empty: EmptyState(
          icon: Icons.forum_outlined,
          title: l.privateCommunityNoPosts,
          message: l.privateCommunityNoPostsHint,
        ),
      ),
    );
  }
}
