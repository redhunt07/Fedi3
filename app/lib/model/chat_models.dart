/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

class ChatThreadItem {
  ChatThreadItem({
    required this.threadId,
    required this.kind,
    required this.title,
    required this.createdAtMs,
    required this.updatedAtMs,
    required this.lastMessageMs,
    required this.lastMessagePreview,
    this.lastMessageAction,
    this.lastMessageAttachments = const [],
    this.lastMessageEmojis = const {},
    this.lastMessageDeleted = false,
    this.lastMessageSender = '',
    this.peerUsernames = const [],
    this.peerActors = const [],
    this.unread = 0,
    this.photo,
    this.member = true,
  });

  final String threadId;
  final String kind;
  final String? title;
  final int createdAtMs;
  final int updatedAtMs;
  final int? lastMessageMs;
  final String? lastMessagePreview;

  /// Change to the group that the last message tells about.
  final String? lastMessageAction;

  /// Files of the last message: only type, name and whether it is a note.
  final List<ChatAttachment> lastMessageAttachments;

  /// Custom `:shortcode:` emoji named in the preview, as name to URL.
  final Map<String, String> lastMessageEmojis;
  final bool lastMessageDeleted;
  final String lastMessageSender;

  /// Something here was not read on this device, which read it until [seenMs].
  /// A message of [selfActor], sent from any device, is an answer to the rest.
  bool isUnread(int seenMs, String selfActor) =>
      (lastMessageMs ?? 0) > seenMs &&
      (lastMessageSender.isEmpty || lastMessageSender != selfActor);
  final List<String> peerUsernames;
  final List<String> peerActors;

  /// Messages not read by this account, up to 100.
  final int unread;

  /// Picture of a group.
  final ChatAttachment? photo;

  /// False in a group this account was taken out of.
  final bool member;

  factory ChatThreadItem.fromJson(Map<String, dynamic> json) {
    return ChatThreadItem(
      threadId: json['thread_id']?.toString() ?? '',
      kind: json['kind']?.toString() ?? 'group',
      title: json['title']?.toString(),
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      updatedAtMs: (json['updated_at_ms'] as num?)?.toInt() ?? 0,
      lastMessageMs: (json['last_message_ms'] as num?)?.toInt(),
      lastMessagePreview: json['last_message_preview']?.toString(),
      lastMessageAction: json['last_message_action']?.toString(),
      lastMessageAttachments: (json['last_message_attachments'] as List?)
              ?.whereType<Map>()
              .map((m) => ChatAttachment.fromJson(m.cast<String, dynamic>()))
              .toList(growable: false) ??
          const [],
      lastMessageEmojis: ChatPayload._parseEmojis(json['last_message_emojis']),
      lastMessageDeleted: json['last_message_deleted'] == true,
      lastMessageSender: json['last_message_sender']?.toString() ?? '',
      peerUsernames: (json['peer_usernames'] as List?)
              ?.map((e) => e.toString())
              .where((e) => e.isNotEmpty)
              .toList(growable: false) ??
          const [],
      peerActors: (json['peer_actors'] as List?)
              ?.map((e) => e.toString())
              .where((e) => e.isNotEmpty)
              .toList(growable: false) ??
          const [],
      unread: (json['unread'] as num?)?.toInt() ?? 0,
      photo: ChatAttachment.maybe(json['photo']),
      member: json['member'] != false,
    );
  }
}

/// What the members of a group agree on, and what this account may do there.
class ChatGroup {
  const ChatGroup({
    this.title = '',
    this.about = '',
    this.photo,
    this.rules = const ChatGroupRules(),
    this.role = '',
    this.owner = '',
    this.canSend = true,
    this.canAdd = false,
    this.canEdit = false,
    this.canPin = false,
    this.canManage = false,
  });

  final String title;
  final String about;
  final ChatAttachment? photo;
  final ChatGroupRules rules;

  /// Of this account. Empty when it is not in the group any more.
  final String role;

  /// Empty when nobody knows who owns the group.
  final String owner;
  final bool canSend;
  final bool canAdd;
  final bool canEdit;
  final bool canPin;

  /// Permissions, invitation link, and what the others wrote.
  final bool canManage;

  bool get member => role.isNotEmpty;
  bool get isOwner => role == 'owner';

  static ChatGroup? maybe(Object? raw) {
    if (raw is! Map) return null;
    return ChatGroup(
      title: raw['title']?.toString() ?? '',
      about: raw['about']?.toString() ?? '',
      photo: ChatAttachment.maybe(raw['photo']),
      rules: ChatGroupRules.fromJson(raw['rules']),
      role: raw['role']?.toString() ?? '',
      owner: raw['owner']?.toString() ?? '',
      canSend: raw['can_send'] == true,
      canAdd: raw['can_add'] == true,
      canEdit: raw['can_edit'] == true,
      canPin: raw['can_pin'] == true,
      canManage: raw['can_manage'] == true,
    );
  }
}

/// What the members who do not administer a group may do.
class ChatGroupRules {
  const ChatGroupRules({
    this.send = true,
    this.add = true,
    this.info = true,
    this.pin = false,
  });

  final bool send;
  final bool add;
  final bool info;
  final bool pin;

  factory ChatGroupRules.fromJson(Object? raw) => raw is Map
      ? ChatGroupRules(
          send: raw['send'] != false,
          add: raw['add'] != false,
          info: raw['info'] != false,
          pin: raw['pin'] == true,
        )
      : const ChatGroupRules();

  ChatGroupRules copyWith({bool? send, bool? add, bool? info, bool? pin}) =>
      ChatGroupRules(
        send: send ?? this.send,
        add: add ?? this.add,
        info: info ?? this.info,
        pin: pin ?? this.pin,
      );

  Map<String, dynamic> toJson() =>
      {'send': send, 'add': add, 'info': info, 'pin': pin};
}

class ChatSearchHit {
  ChatSearchHit({
    required this.messageId,
    required this.threadId,
    required this.threadKind,
    required this.threadTitle,
    required this.senderActor,
    required this.createdAtMs,
    required this.text,
  });

  final String messageId;
  final String threadId;
  final String threadKind;
  final String? threadTitle;
  final String senderActor;
  final int createdAtMs;
  final String text;

  factory ChatSearchHit.fromJson(Map<String, dynamic> json) {
    return ChatSearchHit(
      messageId: json['message_id']?.toString() ?? '',
      threadId: json['thread_id']?.toString() ?? '',
      threadKind: json['thread_kind']?.toString() ?? 'group',
      threadTitle: json['thread_title']?.toString(),
      senderActor: json['sender_actor']?.toString() ?? '',
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      text: json['text']?.toString() ?? '',
    );
  }
}

class ChatCallSignal {
  ChatCallSignal({
    required this.id,
    this.threadId = '',
    this.threadTitle = '',
    this.threadKind = '',
    required this.fromActor,
    required this.toActor,
    required this.callId,
    required this.action,
    required this.data,
    required this.createdAtMs,
  });

  final int id;
  final String threadId;
  final String threadTitle;

  /// `dm` or `group`; empty when the core does not say it.
  final String threadKind;
  final String fromActor;
  final String? toActor;
  final String callId;
  final String action;
  final Map<String, dynamic> data;
  final int createdAtMs;

  factory ChatCallSignal.fromJson(Map<String, dynamic> json) {
    return ChatCallSignal(
      id: (json['id'] as num?)?.toInt() ?? 0,
      threadId: json['thread_id']?.toString() ?? '',
      threadTitle: json['thread_title']?.toString() ?? '',
      threadKind: json['thread_kind']?.toString() ?? '',
      fromActor: json['from_actor']?.toString() ?? '',
      toActor: json['to_actor']?.toString(),
      callId: json['call_id']?.toString() ?? '',
      action: json['action']?.toString() ?? '',
      data: (json['data'] is Map)
          ? (json['data'] as Map).cast<String, dynamic>()
          : const {},
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
    );
  }
}

class ChatMessageItem {
  ChatMessageItem({
    required this.messageId,
    required this.threadId,
    required this.senderActor,
    required this.senderDevice,
    required this.createdAtMs,
    required this.editedAtMs,
    required this.deleted,
    required this.bodyJson,
  });

  final String messageId;
  final String threadId;
  final String senderActor;
  final String senderDevice;
  final int createdAtMs;
  final int? editedAtMs;
  final bool deleted;
  final String bodyJson;

  factory ChatMessageItem.fromJson(Map<String, dynamic> json) {
    return ChatMessageItem(
      messageId: json['message_id']?.toString() ?? '',
      threadId: json['thread_id']?.toString() ?? '',
      senderActor: json['sender_actor']?.toString() ?? '',
      senderDevice: json['sender_device']?.toString() ?? '',
      createdAtMs: (json['created_at_ms'] as num?)?.toInt() ?? 0,
      editedAtMs: (json['edited_at_ms'] as num?)?.toInt(),
      deleted: (json['deleted'] as bool?) ??
          ((json['deleted'] as num?)?.toInt() ?? 0) != 0,
      bodyJson: json['body_json']?.toString() ?? '{}',
    );
  }

  /// Decoded once: the list reads it several times for every message it draws.
  late final ChatPayload? payload = _decode(bodyJson);

  static ChatPayload? _decode(String bodyJson) {
    try {
      final raw = jsonDecode(bodyJson);
      if (raw is Map<String, dynamic>) {
        return ChatPayload.fromJson(raw);
      }
    } catch (_) {}
    return null;
  }
}

/// What a page linked in a message says about itself.
class ChatLinkPreview {
  const ChatLinkPreview({
    required this.url,
    this.title = '',
    this.description = '',
    this.site = '',
    this.image,
  });

  final String url;
  final String title;
  final String description;
  final String site;

  /// Small picture, encrypted like the other files of a chat.
  final ChatAttachment? image;

  static ChatLinkPreview? tryParse(Object? json) {
    if (json is! Map) return null;
    final url = json['url']?.toString().trim() ?? '';
    if (url.isEmpty) return null;
    final image = json['image'];
    return ChatLinkPreview(
      url: url,
      title: json['title']?.toString().trim() ?? '',
      description: json['description']?.toString().trim() ?? '',
      site: json['site']?.toString().trim() ?? '',
      image: image is Map
          ? ChatAttachment.fromJson(image.cast<String, dynamic>())
          : null,
    );
  }

  Map<String, dynamic> toJson() => {
        'url': url,
        'title': title,
        'description': description,
        'site': site,
        if (image != null) 'image': image!.toJson(),
      };
}

class ChatPayload {
  ChatPayload({
    required this.op,
    this.text,
    this.replyTo,
    this.messageId,
    this.status,
    this.threadId,
    this.attachments,
    this.action,
    this.targets,
    this.members,
    this.title,
    this.reaction,
    this.emojis = const {},
    this.linkPreview,
  });

  final String op;
  final String? text;
  final String? replyTo;
  final String? messageId;
  final String? status;
  final String? threadId;
  final List<ChatAttachment>? attachments;
  final String? action;
  final List<String>? targets;
  final List<String>? members;
  final String? title;
  final String? reaction;

  /// Custom `:shortcode:` emoji the sender named in [text], as name to URL.
  final Map<String, String> emojis;

  /// Card of the page linked in [text], made by the sender.
  final ChatLinkPreview? linkPreview;

  factory ChatPayload.fromJson(Map<String, dynamic> json) {
    return ChatPayload(
      op: json['op']?.toString() ?? '',
      text: json['text']?.toString(),
      replyTo: json['reply_to']?.toString(),
      messageId: json['message_id']?.toString(),
      status: json['status']?.toString(),
      threadId: json['thread_id']?.toString(),
      attachments: (json['attachments'] is List)
          ? (json['attachments'] as List)
              .whereType<Map>()
              .map((m) => ChatAttachment.fromJson(m.cast<String, dynamic>()))
              .toList()
          : null,
      action: json['action']?.toString(),
      targets: (json['targets'] is List)
          ? (json['targets'] as List).map((v) => v.toString()).toList()
          : null,
      members: (json['members'] is List)
          ? (json['members'] as List).map((v) => v.toString()).toList()
          : null,
      title: json['title']?.toString(),
      reaction: json['reaction']?.toString(),
      emojis: _parseEmojis(json['emojis']),
      linkPreview: ChatLinkPreview.tryParse(json['link_preview']),
    );
  }

  static Map<String, String> _parseEmojis(dynamic raw) {
    if (raw is! List) return const {};
    final out = <String, String>{};
    for (final e in raw) {
      if (e is! Map) continue;
      final name = e['name']?.toString().trim() ?? '';
      final url = e['url']?.toString().trim() ?? '';
      if (name.isNotEmpty && url.isNotEmpty) out[name] = url;
    }
    return out;
  }
}

class ChatAttachment {
  const ChatAttachment({
    required this.id,
    required this.url,
    required this.mediaType,
    this.name,
    this.width,
    this.height,
    this.blurhash,
    this.thumb,
    this.note = false,
    this.durationMs,
    this.waveform,
  });

  final String id;
  final String url;
  final String mediaType;
  final String? name;
  final int? width;
  final int? height;
  final String? blurhash;

  /// Encrypted preview of an encrypted file.
  final String? thumb;

  /// Recorded in the chat: a voice or a video message, not a file.
  final bool note;
  final int? durationMs;

  /// Shape of a voice message (see `Waveform`).
  final String? waveform;

  Duration? get duration => durationMs == null || durationMs! <= 0
      ? null
      : Duration(milliseconds: durationMs!);

  static ChatAttachment? maybe(Object? raw) {
    if (raw is! Map) return null;
    final file = ChatAttachment.fromJson(raw.cast<String, dynamic>());
    return file.url.isEmpty ? null : file;
  }

  /// Same file in another message: the key and the preview go with it.
  Map<String, dynamic> toJson() => {
        'id': id,
        'url': url,
        'mediaType': mediaType,
        if (name != null && name!.trim().isNotEmpty) 'name': name,
        if (width != null) 'width': width,
        if (height != null) 'height': height,
        if (blurhash != null) 'blurhash': blurhash,
        if (thumb != null) 'thumb': thumb,
        if (note) 'note': true,
        if (durationMs != null) 'durationMs': durationMs,
        if (waveform != null) 'waveform': waveform,
      };

  factory ChatAttachment.fromJson(Map<String, dynamic> json) {
    final mediaType = json['mediaType']?.toString().trim() ?? '';
    return ChatAttachment(
      id: json['id']?.toString() ?? '',
      url: json['url']?.toString() ?? '',
      mediaType: mediaType.isNotEmpty
          ? mediaType
          : json['media_type']?.toString().trim() ?? '',
      name: json['name']?.toString(),
      width: (json['width'] as num?)?.toInt(),
      height: (json['height'] as num?)?.toInt(),
      blurhash: json['blurhash']?.toString(),
      thumb: json['thumb']?.toString(),
      note: json['note'] == true,
      durationMs: (json['durationMs'] as num?)?.toInt(),
      waveform: json['waveform']?.toString(),
    );
  }
}
