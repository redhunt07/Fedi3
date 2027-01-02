/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:share_plus/share_plus.dart';

import '../../core/core_api.dart';
import '../../l10n/l10n_ext.dart';
import '../../model/news_models.dart';
import '../../services/document_saver.dart';
import '../../state/app_state.dart';
import '../../state/news_store.dart';
import '../../utils/xml_text.dart';
import '../widgets/fedi3_ui.dart';
import '../widgets/network_error_card.dart';
import '../widgets/news/news_actions.dart';
import '../widgets/news/news_feed_icon.dart';
import '../widgets/settings_group.dart';

/// The followed feeds: add one by the address of its site, name it, put it in
/// a folder, remove it, and bring the list in from or out to another reader.
class NewsSourcesScreen extends StatefulWidget {
  const NewsSourcesScreen({super.key, required this.appState});

  final AppState appState;

  @override
  State<NewsSourcesScreen> createState() => _NewsSourcesScreenState();
}

class _NewsSourcesScreenState extends State<NewsSourcesScreen> {
  final _store = NewsStore.instance;
  final _address = TextEditingController();
  bool _adding = false;
  bool _busy = false;
  String? _error;

  CoreApi get _api => CoreApi(config: widget.appState.config!);

  @override
  void initState() {
    super.initState();
    if (widget.appState.isRunning) _load();
  }

  @override
  void dispose() {
    _address.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      await _store.load(_api);
      if (mounted) setState(() => _error = null);
    } catch (e) {
      if (mounted) setState(() => _error = '$e');
    }
  }

  Future<void> _add() async {
    final typed = _address.text.trim();
    if (typed.isEmpty || _adding) return;
    final l = context.l10n;
    setState(() => _adding = true);
    String? title;
    final done = await runNewsChange(context, () async {
      final url = await _store.addFeed(_api, typed);
      title = _store.feed(url)?.title;
    });
    if (!mounted) return;
    setState(() => _adding = false);
    if (!done) return;
    _address.clear();
    sayNews(context, l.newsFeedAdded(title ?? typed));
  }

  Future<void> _rename(NewsFeed feed) async {
    final l = context.l10n;
    final title = await _askText(
      context,
      title: l.newsFeedRename,
      hint: l.newsFeedName,
      initial: feed.title,
      maxLength: 120,
    );
    if (title == null || title == feed.title || !mounted) return;
    await runNewsChange(
        context, () => _store.updateFeed(_api, feed.url, title: title));
  }

  Future<void> _move(NewsFeed feed) async {
    final folder = await showDialog<String>(
      context: context,
      builder: (_) =>
          _FolderDialog(folders: _store.folders, current: feed.folder),
    );
    if (folder == null || folder == feed.folder || !mounted) return;
    await runNewsChange(
        context, () => _store.updateFeed(_api, feed.url, folder: folder));
  }

  Future<void> _renameFolder(String folder) async {
    final l = context.l10n;
    final name = await _askText(
      context,
      title: l.newsFolderRename,
      hint: l.newsFolderName,
      initial: folder,
      maxLength: 40,
    );
    if (name == null || name == folder || !mounted) return;
    await runNewsChange(context, () => _store.renameFolder(_api, folder, name));
  }

  Future<void> _remove(NewsFeed feed) async {
    final l = context.l10n;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(l.newsFeedRemoveTitle(feed.title)),
        content: Text(l.newsFeedRemoveBody),
        actions: [
          TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(l.cancel)),
          FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(l.newsFeedRemove)),
        ],
      ),
    );
    if (confirmed != true || !mounted) return;
    await runNewsChange(context, () => _store.removeFeed(_api, feed.url));
  }

  Future<void> _import() async {
    final l = context.l10n;
    XFile? file;
    try {
      file = await openFile(acceptedTypeGroups: [
        // Android knows these files under too many kinds to name them all.
        if (!Platform.isAndroid)
          XTypeGroup(
            label: l.newsImportFileType,
            extensions: const ['opml', 'xml'],
            mimeTypes: const ['text/x-opml', 'text/xml', 'application/xml'],
            uniformTypeIdentifiers: const ['public.xml'],
          ),
      ]);
    } catch (e) {
      if (mounted) sayNews(context, newsErrorText(context, e));
      return;
    }
    if (file == null || !mounted) return;
    setState(() => _busy = true);
    ({int added, int skipped})? result;
    await runNewsChange(context, () async {
      final list = decodeXmlText(await file!.readAsBytes());
      result = await _sendList(list);
    });
    if (!mounted) return;
    setState(() => _busy = false);
    final done = result;
    if (done == null) return;
    sayNews(
        context,
        done.skipped == 0
            ? l.newsImportDone(done.added)
            : '${l.newsImportDone(done.added)}. '
                '${l.newsImportSkipped(done.skipped, maxNewsFeeds)}');
  }

  /// Importing twice adds nothing twice, so a core that was still stopping
  /// behind the file picker is simply asked again.
  Future<({int added, int skipped})> _sendList(String list) async {
    for (var attempt = 0;; attempt++) {
      if (!await widget.appState.waitForCore()) {
        throw CoreApiException(CoreApiErrorKind.network, 'core_stopped');
      }
      try {
        return await _store.importOpml(_api, list);
      } on CoreApiException catch (e) {
        if (attempt > 0 || e.kind != CoreApiErrorKind.network) rethrow;
      }
    }
  }

  Future<void> _export() async {
    final l = context.l10n;
    const name = 'fedi3-notizie.opml';
    await runNewsChange(context, () async {
      final text = await _api.exportNewsOpml();
      var saved = false;
      if (Platform.isAndroid) {
        saved = await DocumentSaver.save(name: name, text: text);
      } else if (Platform.isIOS) {
        final dir = await getTemporaryDirectory();
        final out = File('${dir.path}/$name');
        await out.writeAsString(text, flush: true);
        await SharePlus.instance.share(ShareParams(
          files: [XFile(out.path, mimeType: 'text/x-opml', name: name)],
        ));
      } else {
        final place = await getSaveLocation(suggestedName: name);
        if (place != null) {
          await File(place.path).writeAsString(text, flush: true);
          saved = true;
        }
      }
      if (saved && mounted) sayNews(context, l.newsExportDone);
    });
  }

  Widget _feedRow(BuildContext context, NewsFeed feed) {
    final l = context.l10n;
    final scheme = Theme.of(context).colorScheme;
    final problem =
        feed.error.isEmpty ? null : newsFeedProblem(context, feed.error);
    final host = Uri.tryParse(feed.siteUrl.isEmpty ? feed.url : feed.siteUrl)
            ?.host
            .replaceFirst(RegExp(r'^www\.'), '') ??
        '';
    return ListTile(
      key: ValueKey(feed.url),
      leading: NewsFeedIcon(
          seed: feed.url, title: feed.title, iconUrl: feed.iconUrl, size: 38),
      title: Text(feed.title, maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: Text(
        problem ??
            [
              if (host.isNotEmpty) host,
              if (feed.unread > 0) l.newsToRead(feed.unread),
            ].join(' · '),
        maxLines: 2,
        overflow: TextOverflow.ellipsis,
        style: problem == null ? null : TextStyle(color: scheme.error),
      ),
      onTap: () {
        _store.view.value = NewsView(feed: feed.url);
        Navigator.of(context).maybePop();
      },
      trailing: PopupMenuButton<VoidCallback>(
        tooltip: l.noteMoreActions,
        icon: const Icon(Icons.more_horiz_rounded),
        onSelected: (action) => action(),
        itemBuilder: (context) => [
          PopupMenuItem(
              value: () => _rename(feed), child: Text(l.newsFeedRename)),
          PopupMenuItem(value: () => _move(feed), child: Text(l.newsFeedMove)),
          PopupMenuItem(
            value: () => _remove(feed),
            child:
                Text(l.newsFeedRemove, style: TextStyle(color: scheme.error)),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    final muted = Theme.of(context).colorScheme.onSurfaceVariant;
    return Scaffold(
      appBar: AppBar(title: Text(l.newsSourcesTitle)),
      body: !widget.appState.isRunning
          ? EmptyState(icon: Icons.cloud_off_rounded, title: l.newsCoreStopped)
          : ListenableBuilder(
              listenable: _store,
              builder: (context, _) {
                final loose =
                    _store.feeds.where((f) => f.folder.isEmpty).toList();
                return RefreshIndicator(
                  onRefresh: _load,
                  child: SettingsPage(
                    children: [
                      if (_error != null)
                        NetworkErrorCard(
                            message: _error, onRetry: _load, compact: true),
                      Padding(
                        padding: const EdgeInsets.fromLTRB(16, 4, 16, 20),
                        child: Text(l.newsSourcesIntro,
                            style: TextStyle(color: muted)),
                      ),
                      SettingsGroup(
                        title: l.newsAddFeed,
                        hint: l.newsAddHint,
                        children: [
                          Padding(
                            padding: const EdgeInsets.fromLTRB(16, 12, 12, 12),
                            child: Row(
                              children: [
                                Expanded(
                                  child: TextField(
                                    controller: _address,
                                    autocorrect: false,
                                    enabled: !_adding,
                                    keyboardType: TextInputType.url,
                                    textInputAction: TextInputAction.done,
                                    decoration: InputDecoration(
                                      hintText: l.newsAddField,
                                      prefixIcon:
                                          const Icon(Icons.rss_feed_rounded),
                                      isDense: true,
                                    ),
                                    onSubmitted: (_) => _add(),
                                  ),
                                ),
                                const SizedBox(width: 8),
                                FilledButton.tonal(
                                  onPressed: _adding ? null : _add,
                                  child: _adding
                                      ? const SizedBox(
                                          width: 18,
                                          height: 18,
                                          child: CircularProgressIndicator(
                                              strokeWidth: 2))
                                      : Text(l.newsAdd),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                      if (_store.isEmpty)
                        SettingsGroup(
                          title: l.newsFollowedTitle,
                          children: [
                            Padding(
                              padding: const EdgeInsets.all(16),
                              child: Text(l.newsFollowedEmpty,
                                  style: TextStyle(color: muted)),
                            ),
                          ],
                        ),
                      if (loose.isNotEmpty)
                        SettingsGroup(
                          title: l.newsFollowedTitle,
                          children: [
                            for (final feed in loose) _feedRow(context, feed),
                          ],
                        ),
                      for (final folder in _store.folders)
                        SettingsGroup(
                          key: ValueKey('folder-$folder'),
                          title: folder,
                          children: [
                            for (final feed in _store.feeds
                                .where((f) => f.folder == folder))
                              _feedRow(context, feed),
                            SettingsRow(
                              icon: Icons.drive_file_rename_outline_rounded,
                              title: l.newsFolderRename,
                              onTap: () => _renameFolder(folder),
                            ),
                          ],
                        ),
                      SettingsGroup(
                        title: l.newsOtherReaders,
                        hint: l.newsOtherReadersHint,
                        children: [
                          SettingsRow(
                            icon: Icons.file_upload_outlined,
                            title: l.newsImport,
                            subtitle: l.newsImportHint,
                            trailing: _busy
                                ? const SizedBox(
                                    width: 18,
                                    height: 18,
                                    child: CircularProgressIndicator(
                                        strokeWidth: 2))
                                : null,
                            onTap: _busy ? null : _import,
                          ),
                          if (!_store.isEmpty)
                            SettingsRow(
                              icon: Icons.file_download_outlined,
                              title: l.newsExport,
                              onTap: _export,
                            ),
                        ],
                      ),
                    ],
                  ),
                );
              },
            ),
    );
  }
}

/// Asks a short text. Returns it, or `null` if the user gives up.
Future<String?> _askText(
  BuildContext context, {
  required String title,
  required String hint,
  required String initial,
  required int maxLength,
}) {
  return showDialog<String>(
    context: context,
    builder: (_) => _TextDialog(
        title: title, hint: hint, initial: initial, maxLength: maxLength),
  );
}

class _TextDialog extends StatefulWidget {
  const _TextDialog({
    required this.title,
    required this.hint,
    required this.initial,
    required this.maxLength,
  });

  final String title;
  final String hint;
  final String initial;
  final int maxLength;

  @override
  State<_TextDialog> createState() => _TextDialogState();
}

class _TextDialogState extends State<_TextDialog> {
  late final _text = TextEditingController(text: widget.initial);

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    void submit() {
      final value = _text.text.trim();
      if (value.isNotEmpty) Navigator.of(context).pop(value);
    }

    return AlertDialog(
      title: Text(widget.title),
      content: TextField(
        controller: _text,
        autofocus: true,
        maxLength: widget.maxLength,
        textCapitalization: TextCapitalization.sentences,
        decoration: InputDecoration(hintText: widget.hint),
        onSubmitted: (_) => submit(),
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.cancel)),
        ValueListenableBuilder(
          valueListenable: _text,
          builder: (context, value, _) => FilledButton(
            onPressed: value.text.trim().isEmpty ? null : submit,
            child: Text(l.save),
          ),
        ),
      ],
    );
  }
}

/// Chooses the folder of a feed: one in use, a new one, or none. Returns its
/// name, empty for none.
class _FolderDialog extends StatefulWidget {
  const _FolderDialog({required this.folders, required this.current});

  final List<String> folders;
  final String current;

  @override
  State<_FolderDialog> createState() => _FolderDialogState();
}

class _FolderDialogState extends State<_FolderDialog> {
  final _name = TextEditingController();

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = context.l10n;
    void choose(String folder) => Navigator.of(context).pop(folder);
    void submit() {
      final value = _name.text.trim();
      if (value.isNotEmpty) choose(value);
    }

    return AlertDialog(
      scrollable: true,
      title: Text(l.newsFeedMove),
      content: SizedBox(
        width: 360,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                ChoiceChip(
                  label: Text(l.newsFolderNone),
                  selected: widget.current.isEmpty,
                  onSelected: (_) => choose(''),
                ),
                for (final folder in widget.folders)
                  ChoiceChip(
                    label: Text(folder),
                    selected: widget.current == folder,
                    onSelected: (_) => choose(folder),
                  ),
              ],
            ),
            const SizedBox(height: 16),
            TextField(
              controller: _name,
              maxLength: 40,
              textCapitalization: TextCapitalization.sentences,
              decoration: InputDecoration(
                hintText: l.newsFolderNew,
                prefixIcon: const Icon(Icons.create_new_folder_outlined),
              ),
              onSubmitted: (_) => submit(),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.cancel)),
        ValueListenableBuilder(
          valueListenable: _name,
          builder: (context, value, _) => FilledButton(
            onPressed: value.text.trim().isEmpty ? null : submit,
            child: Text(l.save),
          ),
        ),
      ],
    );
  }
}
