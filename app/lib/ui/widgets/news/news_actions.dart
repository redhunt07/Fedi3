/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:share_plus/share_plus.dart';

import '../../../core/core_api.dart';
import '../../../l10n/l10n_ext.dart';
import '../../../model/chat_models.dart';
import '../../../model/news_models.dart';
import '../../../state/app_state.dart';
import '../../../state/news_store.dart';
import '../../screens/compose_screen.dart';
import '../../utils/open_url.dart';
import '../../utils/file_error.dart';

/// The core follows no more feeds than this.
const int maxNewsFeeds = 200;

void sayNews(BuildContext context, String text) {
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

/// What went wrong with a feed, in words.
String newsErrorText(BuildContext context, Object error) {
  final l = context.l10n;
  final file = fileErrorText(context, error);
  if (file != null) return file;
  final text = '$error';
  if (text.contains('invalid_url')) return l.newsAddInvalid;
  if (text.contains('no_feed')) return l.newsAddNoFeed;
  if (text.contains('unreachable')) return l.newsAddUnreachable;
  if (text.contains('too_many_feeds')) return l.newsAddTooMany(maxNewsFeeds);
  if (text.contains('invalid_opml')) return l.newsImportInvalid;
  if (text.contains('core_stopped')) return l.newsCoreStopped;
  if (text.contains('invalid_folder') || text.contains('invalid_title')) {
    return l.newsNameInvalid;
  }
  return l.err(text);
}

/// Why the last download of a feed failed, in words.
String newsFeedProblem(BuildContext context, String code) {
  final l = context.l10n;
  if (code == 'not_a_feed') return l.newsFeedProblemFormat;
  if (code.startsWith('http_')) {
    return l.newsFeedProblemHttp(code.substring(5));
  }
  return l.newsFeedProblemUnreachable;
}

/// Runs a change and says why it failed. Returns whether it went through.
Future<bool> runNewsChange(
    BuildContext context, Future<void> Function() change) async {
  try {
    await change();
    return true;
  } catch (e) {
    if (context.mounted) sayNews(context, newsErrorText(context, e));
    return false;
  }
}

/// Marks as read everything that the reader is showing.
Future<void> markNewsViewRead(BuildContext context, AppState appState) async {
  final store = NewsStore.instance;
  final view = store.view.value;
  await runNewsChange(
      context,
      () => store.markAllRead(CoreApi(config: appState.config!),
          feed: view.feed, folder: view.folder));
}

/// The title of an article and its address, as a post or a message starts.
String newsShareText(NewsArticle article) => [
      if (article.title.isNotEmpty) article.title,
      if (article.link.isNotEmpty) article.link,
    ].join('\n\n');

/// Opens the editor on a post about the article.
void publishNewsArticle(
    BuildContext context, AppState appState, NewsArticle article) {
  Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => ComposeScreen(
        appState: appState,
        initialText: newsShareText(article),
      ),
    ),
  );
}

Future<void> openNewsOriginal(BuildContext context, NewsArticle article) async {
  if (await openUrlExternal(article.link) || !context.mounted) return;
  sayNews(context, context.l10n.newsOpenFailed);
}

Future<void> copyNewsLink(BuildContext context, NewsArticle article) async {
  await Clipboard.setData(ClipboardData(text: article.link));
  if (context.mounted) sayNews(context, context.l10n.newsLinkCopied);
}

/// Sends the article to one of the chats of the account.
Future<void> sendNewsToChat(
    BuildContext context, AppState appState, NewsArticle article) async {
  final l = context.l10n;
  final api = CoreApi(config: appState.config!);
  List<ChatThreadItem> threads;
  try {
    final answer = await api.fetchChatThreads(limit: 100);
    final items = answer['items'];
    threads = [
      if (items is List)
        for (final item in items.whereType<Map>())
          ChatThreadItem.fromJson(item.cast<String, dynamic>()),
    ];
  } catch (e) {
    if (context.mounted) sayNews(context, l.err('$e'));
    return;
  }
  if (!context.mounted) return;
  String titleOf(ChatThreadItem thread) {
    final title = thread.title?.trim() ?? '';
    if (title.isNotEmpty) return title;
    final peers = thread.peerUsernames.join(', ');
    if (thread.kind == 'dm' && peers.isNotEmpty) return peers;
    return l.chatGroup;
  }

  final target = await showModalBottomSheet<ChatThreadItem>(
    context: context,
    showDragHandle: true,
    builder: (context) => SafeArea(
      child: threads.isEmpty
          ? Padding(
              padding: const EdgeInsets.fromLTRB(24, 8, 24, 32),
              child: Text(l.newsChatNone, textAlign: TextAlign.center),
            )
          : ListView(
              shrinkWrap: true,
              children: [
                Padding(
                  padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
                  child: Text(l.newsSendToChat,
                      style: Theme.of(context).textTheme.titleMedium),
                ),
                for (final thread in threads)
                  ListTile(
                    leading: Icon(thread.kind == 'dm'
                        ? Icons.person_outline_rounded
                        : Icons.group_outlined),
                    title: Text(titleOf(thread),
                        maxLines: 1, overflow: TextOverflow.ellipsis),
                    onTap: () => Navigator.of(context).pop(thread),
                  ),
              ],
            ),
    ),
  );
  if (target == null || !context.mounted) return;
  try {
    await api.sendChatMessage(
      threadId: target.threadId,
      recipients: const [],
      text: newsShareText(article),
    );
    if (context.mounted) sayNews(context, l.newsSentToChat(titleOf(target)));
  } catch (e) {
    if (context.mounted) sayNews(context, l.err('$e'));
  }
}

/// The ways an article leaves the reader: a post, a chat, the clipboard, or
/// another app of the phone.
Future<void> showNewsShareSheet(
    BuildContext context, AppState appState, NewsArticle article) async {
  final l = context.l10n;
  final action = await showModalBottomSheet<VoidCallback>(
    context: context,
    showDragHandle: true,
    builder: (sheet) {
      Widget row(IconData icon, String title, VoidCallback run) => ListTile(
            leading: Icon(icon),
            title: Text(title),
            onTap: () => Navigator.of(sheet).pop(run),
          );
      return SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            row(Icons.edit_rounded, l.newsPublish,
                () => publishNewsArticle(context, appState, article)),
            row(Icons.chat_bubble_outline_rounded, l.newsSendToChat,
                () => sendNewsToChat(context, appState, article)),
            if (article.link.isNotEmpty) ...[
              row(Icons.link_rounded, l.newsCopyLink,
                  () => copyNewsLink(context, article)),
              if (Platform.isAndroid || Platform.isIOS)
                row(
                    Icons.ios_share_rounded,
                    l.newsShareOther,
                    () => SharePlus.instance.share(ShareParams(
                        text: newsShareText(article), subject: article.title))),
            ],
          ],
        ),
      );
    },
  );
  if (context.mounted) action?.call();
}

/// Marks an article and says why it failed.
Future<bool> markNewsArticle(
        BuildContext context, AppState appState, NewsArticle article,
        {bool? read, bool? saved}) =>
    runNewsChange(
        context,
        () => NewsStore.instance.mark(
            CoreApi(config: appState.config!), article.id,
            read: read, saved: saved));
