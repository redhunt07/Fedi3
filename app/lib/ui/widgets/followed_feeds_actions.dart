/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../state/app_state.dart';
import '../../state/followed_feeds.dart';
import '../utils/app_sheet.dart';

/// Limits of the core (`social_db/followed.rs`), named in its refusals.
const _maxTags = 50;
const _maxLists = 50;
const _maxMembers = 500;

/// What to tell the user when the core refuses a change to hashtags or lists.
String feedsErrorText(BuildContext context, Object error) {
  final l = context.l10n;
  final text = '$error';
  if (text.contains('invalid_tag')) return l.feedsTagInvalid;
  if (text.contains('too_many_tags')) return l.feedsTagTooMany(_maxTags);
  if (text.contains('too_many_lists')) return l.feedsListTooMany(_maxLists);
  if (text.contains('list_full_or_unknown')) {
    return l.feedsListFull(_maxMembers);
  }
  return l.err(text);
}

void _say(BuildContext context, String text) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

/// Runs a change and tells the user if the core refuses it. Returns whether
/// it was made.
Future<bool> runFeedsChange(
    BuildContext context, Future<void> Function() change) async {
  try {
    await change();
    return true;
  } catch (e) {
    if (context.mounted) _say(context, feedsErrorText(context, e));
    return false;
  }
}

/// Follows a hashtag or stops following it, and says what happened.
Future<void> setTagFollowed(BuildContext context, AppState appState,
    String input, bool followed) async {
  final l = context.l10n;
  final tag = normalizeTag(input);
  if (tag == null) return _say(context, l.feedsTagInvalid);
  final api = CoreApi(config: appState.config!);
  final done = await runFeedsChange(
      context, () => FollowedFeeds.instance.setTagFollowed(api, tag, followed));
  if (!done || !context.mounted) return;
  _say(context, followed ? l.feedsTagFollowed(tag) : l.feedsTagUnfollowed(tag));
}

/// Asks the name of a list. Returns it, or `null` if the user gives up.
Future<String?> askListName(BuildContext context, {String initial = ''}) {
  return showDialog<String>(
    context: context,
    builder: (_) => _ListNameDialog(initial: initial),
  );
}

/// Asks a name and creates the list. Returns its id.
Future<String?> createListFlow(BuildContext context, AppState appState) async {
  final title = await askListName(context);
  if (title == null || !context.mounted) return null;
  String? id;
  await runFeedsChange(context, () async {
    id = await FollowedFeeds.instance
        .createList(CoreApi(config: appState.config!), title);
  });
  return id;
}

class _ListNameDialog extends StatefulWidget {
  const _ListNameDialog({required this.initial});

  final String initial;

  @override
  State<_ListNameDialog> createState() => _ListNameDialogState();
}

class _ListNameDialogState extends State<_ListNameDialog> {
  late final _name = TextEditingController(text: widget.initial);

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final renaming = widget.initial.isNotEmpty;
    void submit() {
      final title = _name.text.trim();
      if (title.isNotEmpty) Navigator.of(context).pop(title);
    }

    return AlertDialog(
      title: Text(renaming ? l.feedsListRename : l.feedsListNew),
      content: TextField(
        controller: _name,
        autofocus: true,
        maxLength: 60,
        textCapitalization: TextCapitalization.sentences,
        decoration: InputDecoration(hintText: l.feedsListName),
        onSubmitted: (_) => submit(),
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.cancel)),
        ValueListenableBuilder(
          valueListenable: _name,
          builder: (context, value, _) => FilledButton(
            onPressed: value.text.trim().isEmpty ? null : submit,
            child: Text(renaming ? l.save : l.feedsListCreate),
          ),
        ),
      ],
    );
  }
}

/// The lists, each with a mark that puts [actor] in it or takes it out.
Future<void> showListPicker(
  BuildContext context,
  AppState appState, {
  required String actor,
  required String name,
}) {
  return showAppSheet<void>(
    context: context,
    showDragHandle: true,
    isScrollControlled: true,
    builder: (_) => _ListPicker(appState: appState, actor: actor, name: name),
  );
}

class _ListPicker extends StatefulWidget {
  const _ListPicker(
      {required this.appState, required this.actor, required this.name});

  final AppState appState;
  final String actor;
  final String name;

  @override
  State<_ListPicker> createState() => _ListPickerState();
}

class _ListPickerState extends State<_ListPicker> {
  /// Lists that hold the account; `null` until the core answers.
  Set<String>? _holding;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final feeds = await _api.fetchFeeds(actor: widget.actor);
      await FollowedFeeds.instance.load(_api);
      final lists = feeds['lists'];
      if (!mounted) return;
      setState(() => _holding = {
            if (lists is List)
              for (final list in lists.whereType<Map>())
                if (list['member'] == true) '${list['id']}',
          });
    } catch (e) {
      if (!mounted) return;
      _say(context, feedsErrorText(context, e));
      setState(() => _holding = {});
    }
  }

  Future<void> _set(String list, bool member) async {
    final done = await runFeedsChange(
        context,
        () => FollowedFeeds.instance
            .setListMember(_api, list, widget.actor, member));
    if (!done || !mounted) return;
    setState(() => member ? _holding!.add(list) : _holding!.remove(list));
  }

  Future<void> _create() async {
    final id = await createListFlow(context, widget.appState);
    if (id != null && mounted) await _set(id, true);
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final text = Theme.of(context).textTheme;
    final holding = _holding;
    return ListenableBuilder(
      listenable: FollowedFeeds.instance,
      builder: (context, _) => SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
              child: Text(
                l.feedsAddToListTitle(widget.name),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: text.titleMedium?.copyWith(fontWeight: FontWeight.w800),
              ),
            ),
            if (holding == null)
              const Padding(
                padding: EdgeInsets.all(24),
                child: Center(child: CircularProgressIndicator()),
              )
            else ...[
              for (final list in FollowedFeeds.instance.lists)
                CheckboxListTile(
                  key: ValueKey(list.id),
                  secondary: const Icon(Icons.people_alt_outlined),
                  title: Text(list.title,
                      maxLines: 1, overflow: TextOverflow.ellipsis),
                  subtitle: Text(l.feedsListMembers(list.members)),
                  value: holding.contains(list.id),
                  onChanged: (value) => _set(list.id, value ?? false),
                ),
              ListTile(
                leading: const Icon(Icons.add_rounded),
                title: Text(l.feedsListNew),
                onTap: _create,
              ),
            ],
            const SizedBox(height: 8),
          ],
        ),
      ),
    );
  }
}
