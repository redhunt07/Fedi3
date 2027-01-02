/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../services/media_upload_service.dart';
import '../../model/chat_models.dart';
import '../../services/actor_repository.dart';
import '../../services/core_event_stream.dart';
import '../../state/app_state.dart';
import '../theme/ui_tokens.dart';
import '../utils/app_sheet.dart';
import '../utils/chat_actions.dart';
import '../utils/chat_media_url.dart';
import '../widgets/chat/chat_avatar.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/person_tile.dart';
import '../widgets/settings_group.dart';
import 'private_people_screen.dart';
import '../utils/file_error.dart';

/// What the chat does after the page closed.
enum GroupInfoResult { search, removed }

/// Everything about a group: who is in it, what they may do, its name and photo.
class GroupInfoScreen extends StatefulWidget {
  const GroupInfoScreen({
    super.key,
    required this.appState,
    required this.threadId,
    required this.title,
  });

  final AppState appState;
  final String threadId;
  final String title;

  @override
  State<GroupInfoScreen> createState() => _GroupInfoScreenState();
}

class _GroupInfoScreenState extends State<GroupInfoScreen> {
  ChatGroup? _group;
  List<(String, String)> _members = const [];
  final Map<String, ActorProfile> _profiles = {};
  String? _error;
  bool _busy = false;
  StreamSubscription<CoreEvent>? _events;
  Timer? _reload;

  CoreApi get _api => CoreApi(config: widget.appState.config!);
  String get _self => selfActorOf(widget.appState);

  @override
  void initState() {
    super.initState();
    unawaited(_load());
    final cfg = widget.appState.config;
    if (cfg == null) return;
    // The other members change the group too.
    _events = CoreEventStream(config: cfg)
        .stream(kind: 'chat', reconnect: true)
        .listen((event) {
      if (event.activityId != widget.threadId ||
          !const {'group', 'system', 'sync'}.contains(event.activityType)) {
        return;
      }
      _reload?.cancel();
      _reload = Timer(const Duration(milliseconds: 300), _load);
    }, onError: (_) {});
  }

  @override
  void dispose() {
    _reload?.cancel();
    _events?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    if (!mounted || widget.appState.config == null) return;
    try {
      final resp = await _api.fetchChatMembers(threadId: widget.threadId);
      final members = [
        for (final item
            in (resp['items'] as List? ?? const []).whereType<Map>())
          (
            item['actor_id']?.toString() ?? '',
            item['role']?.toString() ?? 'member',
          ),
      ];
      int rank((String, String) m) =>
          switch (m.$2) { 'owner' => 0, 'admin' => 1, _ => 2 };
      members.sort((a, b) => rank(a).compareTo(rank(b)));
      if (!mounted) return;
      setState(() {
        _members = members;
        _group = ChatGroup.maybe(resp['group']) ?? const ChatGroup();
        _error = null;
      });
      for (final (actor, _) in members) {
        if (!_profiles.containsKey(actor)) unawaited(_loadProfile(actor));
      }
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  Future<void> _loadProfile(String actor) async {
    try {
      final profile = await ActorRepository.instance.getActor(actor);
      if (mounted && profile != null) {
        setState(() => _profiles[actor] = profile);
      }
    } catch (_) {
      // The address is shown instead.
    }
  }

  String _nameOf(String actor) {
    final name = _profiles[actor]?.displayName.trim() ?? '';
    return name.isNotEmpty ? name : actorHandle(actor, _profiles[actor]);
  }

  void _say(String text) =>
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

  Future<void> _run(Future<void> Function() action) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await action();
    } catch (e) {
      if (mounted) {
        _say(fileErrorText(context, e) ?? context.l10n.err('$e'));
      }
    } finally {
      if (mounted) setState(() => _busy = false);
      await _load();
    }
  }

  Future<void> _addPeople() async {
    final l = context.l10n;
    final picked = await Navigator.of(context).push(
      MaterialPageRoute<List<String>>(
        builder: (_) => PeoplePickerScreen(
          appState: widget.appState,
          title: l.groupAddPeople,
          confirm: l.groupAddPeople,
          exclude: {for (final (actor, _) in _members) actor},
          anyone: true,
        ),
      ),
    );
    if (picked == null || picked.isEmpty) return;
    await _run(() =>
        _api.updateChatThreadMembers(threadId: widget.threadId, add: picked));
  }

  Future<void> _edit() async {
    final group = _group;
    if (group == null) return;
    final l = context.l10n;
    final title = TextEditingController(
        text: group.title.isEmpty ? widget.title : group.title);
    final about = TextEditingController(text: group.about);
    final save = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.groupEdit),
        content: SizedBox(
          width: 420,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(
                controller: title,
                maxLength: 128,
                textCapitalization: TextCapitalization.sentences,
                decoration: InputDecoration(labelText: l.chatNewGroupName),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: about,
                maxLength: 255,
                minLines: 2,
                maxLines: 5,
                textCapitalization: TextCapitalization.sentences,
                decoration: InputDecoration(
                    labelText: l.groupAbout, hintText: l.groupAboutHint),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l.chatSave)),
        ],
      ),
    );
    final name = title.text.trim();
    final text = about.text.trim();
    // The dialog still draws the fields while it closes.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      Future<void>.delayed(const Duration(seconds: 1), () {
        title.dispose();
        about.dispose();
      });
    });
    if (save != true || name.isEmpty) return;
    await _run(() => _api.updateChatGroup(
        threadId: widget.threadId, title: name, about: text));
  }

  Future<void> _photoMenu() async {
    final l = context.l10n;
    final action = await showAppSheet<String>(
      context: context,
      showDragHandle: true,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          ListTile(
            leading: const Icon(Icons.photo_library_outlined),
            title: Text(l.groupPhotoChange),
            onTap: () => Navigator.of(context).pop('change'),
          ),
          if (_group?.photo != null)
            ListTile(
              leading: const Icon(Icons.delete_outline_rounded),
              title: Text(l.groupPhotoRemove),
              onTap: () => Navigator.of(context).pop('remove'),
            ),
        ],
      ),
    );
    if (!mounted) return;
    if (action == 'remove') {
      await _run(() =>
          _api.updateChatGroup(threadId: widget.threadId, photo: const {}));
    } else if (action == 'change') {
      await _run(_changePhoto);
    }
  }

  Future<void> _changePhoto() async {
    final file = await openFile(acceptedTypeGroups: const [
      XTypeGroup(
        label: 'images',
        extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif'],
        mimeTypes: ['image/*'],
        uniformTypeIdentifiers: ['public.image'],
      ),
    ]);
    if (file == null) return;
    final bytes = await file.readAsBytes();
    final sent = await MediaUploadService.uploadChat(
      _api,
      bytes: bytes,
      filename: file.name.isEmpty ? 'photo.jpg' : file.name,
      picture: true,
    );
    final photo = ChatAttachment.maybe(sent);
    if (photo == null || !photo.mediaType.startsWith('image/')) {
      if (mounted) _say(context.l10n.groupPhotoNotImage);
      return;
    }
    await _api.updateChatGroup(
        threadId: widget.threadId, photo: photo.toJson());
  }

  Future<void> _copyLink() => _run(() async {
        final link = await _api.fetchChatInviteLink(threadId: widget.threadId);
        await Clipboard.setData(ClipboardData(text: link));
        if (mounted) _say(context.l10n.chatInviteCopied);
      });

  Future<void> _resetLink() async {
    final l = context.l10n;
    if (!await confirmChatAction(context,
        title: l.groupInviteReset,
        hint: l.groupInviteResetHint,
        action: l.groupInviteReset)) {
      return;
    }
    await _run(() async {
      final link = await _api.fetchChatInviteLink(
          threadId: widget.threadId, reset: true);
      await Clipboard.setData(ClipboardData(text: link));
      if (mounted) _say(context.l10n.chatInviteCopied);
    });
  }

  Future<void> _setRules(ChatGroupRules rules) =>
      _run(() => _api.updateChatGroup(threadId: widget.threadId, rules: rules));

  Future<void> _onMember(String actor, String action) async {
    final l = context.l10n;
    final name = _nameOf(actor);
    Future<void> role(String role) => _run(() => _api.setChatMemberRole(
        threadId: widget.threadId, actor: actor, role: role));
    switch (action) {
      case 'promote':
        await role('admin');
      case 'demote':
        await role('member');
      case 'transfer':
        if (await confirmChatAction(context,
            title: l.groupTransfer,
            hint: l.groupTransferHint(name),
            action: l.groupTransfer)) {
          await role('owner');
        }
      case 'remove':
        if (await confirmChatAction(context,
            title: l.groupRemove,
            hint: l.groupRemoveHint(name),
            action: l.groupRemove)) {
          await _run(() => _api.updateChatThreadMembers(
              threadId: widget.threadId, remove: [actor]));
        }
    }
  }

  Future<void> _remove({required bool everybody}) async {
    final gone = await removeChat(
      context,
      widget.appState,
      threadId: widget.threadId,
      group: true,
      everybody: everybody,
      owner: _group?.isOwner ?? false,
      member: _group?.member ?? true,
    );
    if (gone && mounted) Navigator.of(context).pop(GroupInfoResult.removed);
  }

  Future<void> _toggleMute() async {
    await toggleChatMuted(widget.appState, widget.threadId);
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final group = _group;
    if (group == null) {
      return Scaffold(
        appBar: AppBar(title: Text(l.groupInfo)),
        body: _error == null
            ? const Center(child: CircularProgressIndicator())
            : Padding(
                padding: const EdgeInsets.all(16),
                child: NetworkErrorCard(message: _error, onRetry: _load),
              ),
      );
    }
    final muted = widget.appState.prefs.mutedChats.contains(widget.threadId);
    return Scaffold(
      appBar: AppBar(
        title: Text(l.groupInfo),
        actions: [
          if (group.canEdit)
            IconButton(
              tooltip: l.groupEdit,
              onPressed: _busy ? null : _edit,
              icon: const Icon(Icons.edit_outlined),
            ),
        ],
        bottom: _busy
            ? const PreferredSize(
                preferredSize: Size.fromHeight(2),
                child: LinearProgressIndicator(minHeight: 2),
              )
            : null,
      ),
      body: SettingsPage(
        children: [
          _header(group),
          if (!group.member) SettingsNotice(text: l.chatNotMember),
          if (group.member && group.owner.isEmpty)
            SettingsNotice(text: l.groupOwnerUnknown),
          SettingsGroup(
            children: [
              if (group.about.isNotEmpty)
                SettingsBody(title: l.groupAbout, child: Text(group.about)),
              SettingsSwitch(
                icon: muted
                    ? Icons.notifications_off_outlined
                    : Icons.notifications_outlined,
                title: l.chatMute,
                value: muted,
                onChanged: (_) => _toggleMute(),
              ),
              SettingsRow(
                icon: Icons.search_rounded,
                title: l.chatSearchTooltip,
                onTap: () => Navigator.of(context).pop(GroupInfoResult.search),
              ),
            ],
          ),
          if (group.canAdd)
            SettingsGroup(
              hint: l.groupInviteHint,
              children: [
                SettingsRow(
                  icon: Icons.link_rounded,
                  title: l.groupInviteCopy,
                  trailing: const Icon(Icons.copy_rounded, size: 20),
                  onTap: _busy ? null : _copyLink,
                ),
                if (group.canManage)
                  SettingsRow(
                    icon: Icons.restart_alt_rounded,
                    title: l.groupInviteReset,
                    onTap: _busy ? null : _resetLink,
                  ),
              ],
            ),
          if (group.canManage) _permissions(group.rules),
          SettingsGroup(
            title: l.groupMembersCount(_members.length),
            children: [
              if (group.canAdd)
                SettingsRow(
                  icon: Icons.person_add_alt_1_outlined,
                  title: l.groupAddPeople,
                  onTap: _busy ? null : _addPeople,
                ),
              for (final (actor, role) in _members) _member(group, actor, role),
            ],
          ),
          SettingsGroup(
            children: [
              SettingsRow(
                icon: group.member
                    ? Icons.logout_rounded
                    : Icons.delete_outline_rounded,
                title: group.member ? l.chatLeaveGroup : l.chatDeleteThread,
                danger: true,
                onTap: _busy ? null : () => _remove(everybody: false),
              ),
              if (group.isOwner)
                SettingsRow(
                  icon: Icons.delete_outline_rounded,
                  title: l.chatDeleteGroup,
                  danger: true,
                  onTap: _busy ? null : () => _remove(everybody: true),
                ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _header(ChatGroup group) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final title = group.title.isEmpty ? widget.title : group.title;
    final picture = ChatAvatar(
      name: title,
      group: true,
      size: 96,
      imageUrl: groupPhotoUrl(widget.appState.config, group.photo),
    );
    return Padding(
      padding: const EdgeInsets.only(bottom: 20, top: 4),
      child: Column(
        children: [
          if (!group.canEdit)
            picture
          else
            Semantics(
              button: true,
              label: l.groupPhotoChange,
              child: InkWell(
                customBorder: const CircleBorder(),
                onTap: _busy ? null : _photoMenu,
                child: Stack(
                  children: [
                    picture,
                    Positioned(
                      right: 0,
                      bottom: 0,
                      child: CircleAvatar(
                        radius: 16,
                        backgroundColor: scheme.primary,
                        child: Icon(Icons.photo_camera_outlined,
                            size: 17, color: scheme.onPrimary),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          const SizedBox(height: 12),
          Text(
            title,
            textAlign: TextAlign.center,
            style: Theme.of(context)
                .textTheme
                .titleLarge
                ?.copyWith(fontWeight: FontWeight.w700),
          ),
          const SizedBox(height: 2),
          Text(
            l.groupMembersCount(_members.length),
            style: TextStyle(
                color: scheme.onSurfaceVariant, fontSize: UiTokens.textMeta),
          ),
        ],
      ),
    );
  }

  Widget _permissions(ChatGroupRules rules) {
    final l = context.l10n;
    Widget rule(String title, bool value, ChatGroupRules Function(bool) next) =>
        SettingsSwitch(
          title: title,
          value: value,
          onChanged: _busy ? null : (on) => _setRules(next(on)),
        );
    return SettingsGroup(
      title: l.groupPermissions,
      hint: l.groupPermissionsHint,
      children: [
        rule(l.groupCanSend, rules.send, (on) => rules.copyWith(send: on)),
        rule(l.groupCanAdd, rules.add, (on) => rules.copyWith(add: on)),
        rule(l.groupCanEdit, rules.info, (on) => rules.copyWith(info: on)),
        rule(l.groupCanPin, rules.pin, (on) => rules.copyWith(pin: on)),
      ],
    );
  }

  Widget _member(ChatGroup group, String actor, String role) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final own = actor == _self;
    final plain = role == 'member';
    final mayRemove =
        !own && role != 'owner' && (group.isOwner || group.canManage && plain);
    final label = switch (role) {
      'owner' => l.chatRoleOwner,
      'admin' => l.chatRoleAdmin,
      _ => '',
    };
    return PersonTile(
      appState: widget.appState,
      actorUrl: actor,
      profile: _profiles[actor],
      lookUp: false,
      trailing: label.isEmpty && !mayRemove
          ? null
          : Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (label.isNotEmpty)
                  Text(label,
                      style: TextStyle(
                          fontSize: UiTokens.textCaption,
                          color: scheme.primary)),
                if (mayRemove)
                  PopupMenuButton<String>(
                    enabled: !_busy,
                    tooltip: l.chatMoreActions,
                    onSelected: (action) => _onMember(actor, action),
                    itemBuilder: (context) => [
                      if (group.isOwner)
                        PopupMenuItem(
                          value: plain ? 'promote' : 'demote',
                          child: MenuRow(
                            icon: plain
                                ? Icons.add_moderator_outlined
                                : Icons.remove_moderator_outlined,
                            label: plain ? l.groupPromote : l.groupDemote,
                          ),
                        ),
                      if (group.isOwner)
                        PopupMenuItem(
                          value: 'transfer',
                          child: MenuRow(
                              icon: Icons.swap_horiz_rounded,
                              label: l.groupTransfer),
                        ),
                      PopupMenuItem(
                        value: 'remove',
                        child: MenuRow(
                            icon: Icons.person_remove_outlined,
                            label: l.groupRemove,
                            danger: true),
                      ),
                    ],
                  ),
              ],
            ),
    );
  }
}
