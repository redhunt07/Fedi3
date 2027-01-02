/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'package:material_ui/material_ui.dart';

import '../../l10n/gen/app_localizations.dart';
import '../../model/chat_models.dart';
import '../../utils/chat_text.dart';
import 'chat_notice.dart';

enum _Kind { gif, photo, video, audio, voice, videoNote, file }

final _gifName = RegExp(r'\.gif$', caseSensitive: false);
final _photoName =
    RegExp(r'\.(png|jpe?g|webp|bmp|heic|avif)$', caseSensitive: false);
final _videoName =
    RegExp(r'\.(mp4|webm|mov|m4v|mkv|ogv)$', caseSensitive: false);
final _audioName =
    RegExp(r'\.(m4a|mp3|ogg|opus|wav|aac|flac|oga)$', caseSensitive: false);

_Kind _kindOf(ChatAttachment a) {
  final type = a.mediaType.toLowerCase();
  final name = a.name?.trim() ?? '';
  if (type.startsWith('audio/')) return a.note ? _Kind.voice : _Kind.audio;
  if (type.startsWith('video/')) return a.note ? _Kind.videoNote : _Kind.video;
  if (type == 'image/gif' || _gifName.hasMatch(name)) return _Kind.gif;
  if (type.startsWith('image/') || _photoName.hasMatch(name)) {
    return _Kind.photo;
  }
  if (_videoName.hasMatch(name)) return _Kind.video;
  if (_audioName.hasMatch(name)) return _Kind.audio;
  return _Kind.file;
}

/// Words for the files of a message without text, null when there are none.
String? chatAttachmentsLabel(
    AppLocalizations l10n, List<ChatAttachment> attachments) {
  if (attachments.isEmpty) return null;
  if (attachments.length > 1) {
    return l10n.chatPreviewAttachments(attachments.length);
  }
  final file = attachments.single;
  final name = file.name?.trim() ?? '';
  return switch (_kindOf(file)) {
    _Kind.gif => l10n.chatGif,
    _Kind.photo => l10n.chatPreviewPhoto,
    _Kind.video => l10n.chatPreviewVideo,
    _Kind.audio => l10n.chatPreviewAudio,
    _Kind.voice => l10n.chatAudioNote,
    _Kind.videoNote => l10n.chatVideoNote,
    _Kind.file => name.isEmpty ? l10n.chatMediaFallback : name,
  };
}

/// One line about the last message of a chat, null when it has none.
String? chatThreadPreview(AppLocalizations l10n, ChatThreadItem thread) {
  if (thread.lastMessageDeleted) return l10n.chatMessageDeleted;
  final notice = chatSystemNotice(l10n, thread.lastMessageAction);
  if (notice != null) return notice;
  final text = thread.lastMessagePreview?.trim() ?? '';
  if (text.isNotEmpty) return shortMentions(text);
  return chatAttachmentsLabel(l10n, thread.lastMessageAttachments) ??
      (thread.lastMessageMs == null ? null : l10n.chatMessageEmpty);
}

/// Icon that goes with [chatThreadPreview] when the last message has files.
IconData? chatThreadPreviewIcon(ChatThreadItem thread) {
  final files = thread.lastMessageAttachments;
  if (thread.lastMessageDeleted || files.isEmpty) return null;
  if (files.length > 1) return Icons.attach_file_rounded;
  return switch (_kindOf(files.single)) {
    _Kind.gif => Icons.gif_box_outlined,
    _Kind.photo => Icons.image_outlined,
    _Kind.video || _Kind.videoNote => Icons.videocam_outlined,
    _Kind.audio => Icons.audiotrack_rounded,
    _Kind.voice => Icons.mic_none_rounded,
    _Kind.file => Icons.attach_file_rounded,
  };
}
