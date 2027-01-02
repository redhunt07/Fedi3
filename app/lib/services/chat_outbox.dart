/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../core/core_api.dart';
import '../model/chat_models.dart';
import '../model/core_config.dart';
import 'chat_link_previewer.dart';
import 'media_upload_service.dart';

/// A file chosen for a message.
class PickedMedia {
  PickedMedia({required this.name, required this.bytes});

  final String name;
  final Uint8List bytes;

  /// The attachment, once the file was uploaded: a retry does not upload it again.
  Map<String, dynamic>? uploaded;
}

/// A chat message on its way to the core.
class OutgoingMessage {
  OutgoingMessage({
    required this.clientId,
    required this.account,
    required this.threadId,
    required this.text,
    this.media = const [],
    this.replyTo,
    this.emojis,
  });

  /// The same for every try, so that the core never stores it twice.
  final String clientId;

  /// The actor that writes it.
  final String account;
  final String threadId;
  final String text;
  final List<PickedMedia> media;
  final String? replyTo;
  final List<Map<String, dynamic>>? emojis;
  final int createdAtMs = DateTime.now().millisecondsSinceEpoch;

  /// Card of the page linked in [text], made while the message leaves.
  ChatLinkPreview? linkPreview;

  /// Given by the core when it accepts the message.
  String? messageId;
  Object? error;

  bool get failed => error != null;

  /// How the chat draws it until the core returns the stored one.
  late final ChatMessageItem item = ChatMessageItem(
    messageId: 'local:$clientId',
    threadId: threadId,
    senderActor: account,
    senderDevice: '',
    createdAtMs: createdAtMs,
    editedAtMs: null,
    deleted: false,
    bodyJson: jsonEncode({
      'op': 'message',
      'text': text,
      'reply_to': replyTo,
      'emojis': emojis,
    }),
  );
}

/// Sends chat messages one at a time for each chat, in the order they were
/// written. It outlives the chat page: leaving it neither stops a message nor
/// loses one that failed. It is only in memory.
class ChatOutbox extends ChangeNotifier {
  ChatOutbox._();

  static final ChatOutbox instance = ChatOutbox._();

  final List<OutgoingMessage> _messages = [];
  final Map<(String, String), Future<void>> _last = {};

  /// Everything still held for a chat, oldest first.
  List<OutgoingMessage> waiting(String account, String threadId) => _messages
      .where((m) => m.account == account && m.threadId == threadId)
      .toList(growable: false);

  /// Stored by the core; kept until the chat has loaded them.
  List<OutgoingMessage> accepted(String account, String threadId) =>
      waiting(account, threadId)
          .where((m) => m.messageId != null)
          .toList(growable: false);

  /// Sends [message], or tries again one that failed. Completes when the core
  /// answered; a failure is left in [OutgoingMessage.error].
  Future<void> send(CoreConfig config, OutgoingMessage message) async {
    message.error = null;
    if (!_messages.contains(message)) _messages.add(message);
    notifyListeners();
    final chat = (message.account, message.threadId);
    final before = _last[chat];
    final done = Completer<void>();
    _last[chat] = done.future;
    if (before != null) await before;
    try {
      final api = CoreApi(config: config);
      final attachments = <Map<String, dynamic>>[
        for (final file in message.media)
          file.uploaded ??= await MediaUploadService.uploadChat(api,
              bytes: file.bytes, filename: file.name),
      ];
      final answer = await api.sendChatMessage(
        threadId: message.threadId,
        clientMessageId: message.clientId,
        recipients: const [],
        text: message.text,
        attachments: attachments,
        replyTo: message.replyTo,
        emojis: message.emojis,
        linkPreview: (message.linkPreview ??=
                await ChatLinkPreviewer.of(api, message.text))
            ?.toJson(),
      );
      message.messageId = answer['message_id']?.toString() ?? '';
    } catch (e) {
      message.error = e;
    } finally {
      done.complete();
      if (identical(_last[chat], done.future)) _last.remove(chat);
      notifyListeners();
    }
  }

  void discard(OutgoingMessage message) => remove([message]);

  void remove(List<OutgoingMessage> messages) {
    if (messages.isEmpty) return;
    _messages.removeWhere(messages.contains);
    notifyListeners();
  }

  @visibleForTesting
  void reset() {
    _messages.clear();
    _last.clear();
  }
}
