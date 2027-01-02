/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import 'interaction.dart';

enum UiThemeMode { system, light, dark }

enum UiDensity { normal, compact }

enum EmojiPickerStyle { image, text }

/// How much photos and videos are reduced before they are sent.
enum MediaQuality { standard, high }

/// Order of the posts: by popularity and time, or only by time.
enum FeedOrder { highlights, recent }

enum TranslationProvider { deepl, deeplx }

class UiPrefs {
  static const String _legacyTenorKey =
      'AIzaSyBX2FXmLsYCAG7oucPMsbWSfGzaWD2bLnM';
  static const String _defaultGiphyKey = 'JqCEl4nBczyPxQPX7ooxoQIzsKhnsi2e';

  const UiPrefs({
    required this.themeMode,
    required this.density,
    required this.accent,
    required this.textScale,
    required this.localeTag,
    required this.lastNotificationsSeenMs,
    required this.lastChatSeenMs,
    required this.chatThreadSeenMs,
    this.chatSeenBaselineMs = 0,
    this.deviceSyncPending = false,
    required this.pinnedChatThreads,
    this.mutedChats = const [],
    this.unreadChatMarks = const [],
    this.chatDrafts = const {},
    required this.mediaAutoplay,
    required this.mediaMuted,
    required this.mediaQuality,
    required this.feedOrder,
    required this.newsTextScale,
    required this.newsImages,
    this.peerVideo = true,
    required this.feedSource,
    required this.reelsOrder,
    required this.emojiPickerScale,
    required this.emojiPickerColumns,
    required this.emojiPickerStyle,
    required this.gifApiKey,
    required this.translationProvider,
    required this.translationAuthKey,
    required this.translationUsePro,
    required this.translationTimeoutMs,
    required this.translationDeepLxUrl,
    required this.telemetryEnabled,
    this.defaultReplyAudience = InteractionAudience.everyone,
    this.defaultQuoteAudience = InteractionAudience.everyone,
    required this.clientMonitoringEnabled,
    required this.relayAdminToken,
    required this.presenceStatus,
    required this.audioInputDeviceId,
    required this.audioOutputDeviceId,
  });

  final UiThemeMode themeMode;
  final UiDensity density;
  final int accent; // ARGB int
  final double textScale; // 0.85 .. 1.25
  final String localeTag; // '', 'en', 'it'
  final int lastNotificationsSeenMs;
  final int lastChatSeenMs;
  final Map<String, int> chatThreadSeenMs;

  /// Messages up to this moment were read before this device was linked.
  final int chatSeenBaselineMs;

  /// This device was linked and has not copied the whole account yet.
  final bool deviceSyncPending;
  final List<String> pinnedChatThreads;

  /// Chats that neither ring nor count among the unread ones.
  final List<String> mutedChats;

  /// Chats that the user marked as not read.
  final List<String> unreadChatMarks;

  /// What was being written in a chat, by thread.
  final Map<String, String> chatDrafts;
  final bool mediaAutoplay;
  final bool mediaMuted;
  final MediaQuality mediaQuality;
  final FeedOrder feedOrder;

  /// Size of the text of an article in the news reader, 1 for the usual one.
  final double newsTextScale;

  /// Whether the news reader loads the pictures of the articles.
  final bool newsImages;

  /// Whether the videos of PeerTube are shared with who is watching them, who
  /// then sees the address of this device.
  final bool peerVideo;

  /// Which posts the Home shows, by the name of the source; kept between starts
  /// and switches of account.
  final String feedSource;
  final FeedOrder reelsOrder;
  final double emojiPickerScale;
  final int emojiPickerColumns;
  final EmojiPickerStyle emojiPickerStyle;
  final String gifApiKey;
  final TranslationProvider translationProvider;
  final String translationAuthKey;
  final bool translationUsePro;
  final int translationTimeoutMs;
  final String translationDeepLxUrl;
  final bool telemetryEnabled;

  /// Who can reply to a new post and who can quote it, until the author
  /// chooses otherwise while writing.
  final InteractionAudience defaultReplyAudience;
  final InteractionAudience defaultQuoteAudience;
  final bool clientMonitoringEnabled;
  final String relayAdminToken;
  final String presenceStatus;

  /// Desktop call device selection. Empty means the system default.
  final String audioInputDeviceId;
  final String audioOutputDeviceId;

  static UiPrefs defaults() => const UiPrefs(
        themeMode: UiThemeMode.system,
        density: UiDensity.normal,
        accent: 0xFF4AA8FF,
        textScale: 1.0,
        localeTag: '',
        lastNotificationsSeenMs: 0,
        lastChatSeenMs: 0,
        chatThreadSeenMs: {},
        pinnedChatThreads: [],
        mediaAutoplay: true,
        mediaMuted: false,
        mediaQuality: MediaQuality.standard,
        feedOrder: FeedOrder.highlights,
        newsTextScale: 1,
        newsImages: true,
        feedSource: 'all',
        reelsOrder: FeedOrder.highlights,
        emojiPickerScale: 1.0,
        emojiPickerColumns: 8,
        emojiPickerStyle: EmojiPickerStyle.image,
        gifApiKey: _defaultGiphyKey,
        translationProvider: TranslationProvider.deepl,
        translationAuthKey: '',
        translationUsePro: false,
        translationTimeoutMs: 10000,
        // No public address works without a personal key any more.
        translationDeepLxUrl: '',
        telemetryEnabled: false,
        clientMonitoringEnabled: false,
        relayAdminToken: '',
        presenceStatus: 'online',
        audioInputDeviceId: '',
        audioOutputDeviceId: '',
      );

  UiPrefs copyWith({
    UiThemeMode? themeMode,
    UiDensity? density,
    int? accent,
    double? textScale,
    String? localeTag,
    int? lastNotificationsSeenMs,
    int? lastChatSeenMs,
    Map<String, int>? chatThreadSeenMs,
    int? chatSeenBaselineMs,
    bool? deviceSyncPending,
    List<String>? pinnedChatThreads,
    List<String>? mutedChats,
    List<String>? unreadChatMarks,
    Map<String, String>? chatDrafts,
    bool? mediaAutoplay,
    bool? mediaMuted,
    MediaQuality? mediaQuality,
    FeedOrder? feedOrder,
    double? newsTextScale,
    bool? newsImages,
    bool? peerVideo,
    String? feedSource,
    FeedOrder? reelsOrder,
    double? emojiPickerScale,
    int? emojiPickerColumns,
    EmojiPickerStyle? emojiPickerStyle,
    String? gifApiKey,
    TranslationProvider? translationProvider,
    String? translationAuthKey,
    bool? translationUsePro,
    int? translationTimeoutMs,
    String? translationDeepLxUrl,
    bool? telemetryEnabled,
    InteractionAudience? defaultReplyAudience,
    InteractionAudience? defaultQuoteAudience,
    bool? clientMonitoringEnabled,
    String? relayAdminToken,
    String? presenceStatus,
    String? audioInputDeviceId,
    String? audioOutputDeviceId,
  }) {
    return UiPrefs(
      themeMode: themeMode ?? this.themeMode,
      density: density ?? this.density,
      accent: accent ?? this.accent,
      textScale: textScale ?? this.textScale,
      localeTag: localeTag ?? this.localeTag,
      lastNotificationsSeenMs:
          lastNotificationsSeenMs ?? this.lastNotificationsSeenMs,
      lastChatSeenMs: lastChatSeenMs ?? this.lastChatSeenMs,
      chatThreadSeenMs: chatThreadSeenMs ?? this.chatThreadSeenMs,
      chatSeenBaselineMs: chatSeenBaselineMs ?? this.chatSeenBaselineMs,
      deviceSyncPending: deviceSyncPending ?? this.deviceSyncPending,
      pinnedChatThreads: pinnedChatThreads ?? this.pinnedChatThreads,
      mutedChats: mutedChats ?? this.mutedChats,
      unreadChatMarks: unreadChatMarks ?? this.unreadChatMarks,
      chatDrafts: chatDrafts ?? this.chatDrafts,
      mediaAutoplay: mediaAutoplay ?? this.mediaAutoplay,
      mediaMuted: mediaMuted ?? this.mediaMuted,
      mediaQuality: mediaQuality ?? this.mediaQuality,
      feedOrder: feedOrder ?? this.feedOrder,
      newsTextScale: newsTextScale ?? this.newsTextScale,
      newsImages: newsImages ?? this.newsImages,
      peerVideo: peerVideo ?? this.peerVideo,
      feedSource: feedSource ?? this.feedSource,
      reelsOrder: reelsOrder ?? this.reelsOrder,
      emojiPickerScale: emojiPickerScale ?? this.emojiPickerScale,
      emojiPickerColumns: emojiPickerColumns ?? this.emojiPickerColumns,
      emojiPickerStyle: emojiPickerStyle ?? this.emojiPickerStyle,
      gifApiKey: gifApiKey ?? this.gifApiKey,
      translationProvider: translationProvider ?? this.translationProvider,
      translationAuthKey: translationAuthKey ?? this.translationAuthKey,
      translationUsePro: translationUsePro ?? this.translationUsePro,
      translationTimeoutMs: translationTimeoutMs ?? this.translationTimeoutMs,
      translationDeepLxUrl: translationDeepLxUrl ?? this.translationDeepLxUrl,
      telemetryEnabled: telemetryEnabled ?? this.telemetryEnabled,
      defaultReplyAudience: defaultReplyAudience ?? this.defaultReplyAudience,
      defaultQuoteAudience: defaultQuoteAudience ?? this.defaultQuoteAudience,
      clientMonitoringEnabled:
          clientMonitoringEnabled ?? this.clientMonitoringEnabled,
      relayAdminToken: relayAdminToken ?? this.relayAdminToken,
      presenceStatus: presenceStatus ?? this.presenceStatus,
      audioInputDeviceId: audioInputDeviceId ?? this.audioInputDeviceId,
      audioOutputDeviceId: audioOutputDeviceId ?? this.audioOutputDeviceId,
    );
  }

  /// Until when the messages of a conversation were read.
  int threadSeenMs(String threadId) {
    final seen = chatThreadSeenMs[threadId] ?? 0;
    return seen > chatSeenBaselineMs ? seen : chatSeenBaselineMs;
  }

  Map<String, dynamic> toJson() => {
        'themeMode': themeMode.name,
        'density': density.name,
        'accent': accent,
        'textScale': textScale,
        'localeTag': localeTag,
        'lastNotificationsSeenMs': lastNotificationsSeenMs,
        'lastChatSeenMs': lastChatSeenMs,
        'chatThreadSeenMs': chatThreadSeenMs,
        'chatSeenBaselineMs': chatSeenBaselineMs,
        'deviceSyncPending': deviceSyncPending,
        'pinnedChatThreads': pinnedChatThreads,
        'mutedChats': mutedChats,
        'unreadChatMarks': unreadChatMarks,
        'chatDrafts': chatDrafts,
        'mediaAutoplay': mediaAutoplay,
        'mediaMuted': mediaMuted,
        'mediaQuality': mediaQuality.name,
        'feedOrder': feedOrder.name,
        'newsTextScale': newsTextScale,
        'newsImages': newsImages,
        'peerVideo': peerVideo,
        'feedSource': feedSource,
        'reelsOrder': reelsOrder.name,
        'emojiPickerScale': emojiPickerScale,
        'emojiPickerColumns': emojiPickerColumns,
        'emojiPickerStyle': emojiPickerStyle.name,
        'gifApiKey': gifApiKey,
        'translationProvider': translationProvider.name,
        'translationAuthKey': translationAuthKey,
        'translationUsePro': translationUsePro,
        'translationTimeoutMs': translationTimeoutMs,
        'translationDeepLxUrl': translationDeepLxUrl,
        'telemetryEnabled': telemetryEnabled,
        'defaultReplyAudience': defaultReplyAudience.name,
        'defaultQuoteAudience': defaultQuoteAudience.name,
        'clientMonitoringEnabled': clientMonitoringEnabled,
        'relayAdminToken': relayAdminToken,
        'presenceStatus': presenceStatus,
        'audioInputDeviceId': audioInputDeviceId,
        'audioOutputDeviceId': audioOutputDeviceId,
      };

  Map<String, dynamic> get json => toJson();

  /// The preferences that belong to the open account, not to the device.
  static const accountKeys = [
    'lastNotificationsSeenMs',
    'lastChatSeenMs',
    'chatThreadSeenMs',
    'chatSeenBaselineMs',
    'deviceSyncPending',
    'pinnedChatThreads',
    'mutedChats',
    'unreadChatMarks',
    'chatDrafts',
    'relayAdminToken',
    'presenceStatus',
  ];

  /// What leaves with the account when another one is opened.
  Map<String, dynamic> accountJson() {
    final all = toJson();
    return {for (final key in accountKeys) key: all[key]};
  }

  /// What was read up to a moment, and nothing else, makes these preferences
  /// different from [other].
  bool differsOnlyInReadPositions(UiPrefs other) {
    const positions = {
      'lastNotificationsSeenMs',
      'lastChatSeenMs',
      'chatThreadSeenMs',
    };
    String rest(UiPrefs prefs) => jsonEncode(
        prefs.toJson()..removeWhere((key, _) => positions.contains(key)));
    return rest(this) == rest(other);
  }

  /// These preferences with the account part replaced by [account]; what it
  /// does not hold goes back to the default, as for a new account.
  UiPrefs withAccountJson(Map<String, dynamic> account) {
    final all = toJson()..removeWhere((key, _) => accountKeys.contains(key));
    for (final key in accountKeys) {
      if (account.containsKey(key)) all[key] = account[key];
    }
    return UiPrefs.fromJson(all);
  }

  static String _parsePresence(String? v) {
    switch (v?.trim().toLowerCase()) {
      case 'online':
        return 'online';
      case 'busy':
        return 'busy';
      case 'afk':
        return 'afk';
      case 'offline':
        return 'offline';
      default:
        return 'online';
    }
  }

  static List<String> _strings(Object? raw) => raw is List
      ? raw.map((e) => e.toString()).where((e) => e.isNotEmpty).toList()
      : const [];

  static UiPrefs fromJson(Map<String, dynamic> raw) {
    UiThemeMode parseTheme(String? v) {
      for (final m in UiThemeMode.values) {
        if (m.name == v) return m;
      }
      return UiThemeMode.system;
    }

    UiDensity parseDensity(String? v) {
      for (final d in UiDensity.values) {
        if (d.name == v) return d;
      }
      return UiDensity.normal;
    }

    EmojiPickerStyle parseEmojiPickerStyle(String? v) {
      for (final s in EmojiPickerStyle.values) {
        if (s.name == v) return s;
      }
      return UiPrefs.defaults().emojiPickerStyle;
    }

    TranslationProvider parseTranslationProvider(String? v) {
      for (final p in TranslationProvider.values) {
        if (p.name == v) return p;
      }
      return UiPrefs.defaults().translationProvider;
    }

    final accent = (raw['accent'] is num)
        ? (raw['accent'] as num).toInt()
        : UiPrefs.defaults().accent;
    final scale = (raw['textScale'] is num)
        ? (raw['textScale'] as num).toDouble()
        : UiPrefs.defaults().textScale;
    final timeoutMs = (raw['translationTimeoutMs'] is num)
        ? (raw['translationTimeoutMs'] as num).toInt()
        : UiPrefs.defaults().translationTimeoutMs;
    final seenRaw = raw['chatThreadSeenMs'];
    final seenMap = <String, int>{};
    if (seenRaw is Map) {
      for (final entry in seenRaw.entries) {
        final key = entry.key.toString();
        final value = entry.value;
        if (key.isEmpty) continue;
        if (value is num) {
          seenMap[key] = value.toInt();
        } else if (value is String) {
          final parsed = int.tryParse(value);
          if (parsed != null) seenMap[key] = parsed;
        }
      }
    }
    final rawGifKey = (raw['gifApiKey'] as String? ?? '').trim();
    final gifApiKey = (rawGifKey == _legacyTenorKey || rawGifKey.isEmpty)
        ? _defaultGiphyKey
        : rawGifKey;
    return UiPrefs(
      themeMode: parseTheme(raw['themeMode']?.toString()),
      density: parseDensity(raw['density']?.toString()),
      accent: accent,
      textScale: scale.clamp(0.75, 1.5),
      localeTag: (raw['localeTag'] as String? ?? '').trim(),
      lastNotificationsSeenMs: (raw['lastNotificationsSeenMs'] is num)
          ? (raw['lastNotificationsSeenMs'] as num).toInt()
          : 0,
      lastChatSeenMs: (raw['lastChatSeenMs'] is num)
          ? (raw['lastChatSeenMs'] as num).toInt()
          : 0,
      chatThreadSeenMs: seenMap,
      chatSeenBaselineMs: (raw['chatSeenBaselineMs'] is num)
          ? (raw['chatSeenBaselineMs'] as num).toInt()
          : 0,
      deviceSyncPending: raw['deviceSyncPending'] == true,
      pinnedChatThreads: _strings(raw['pinnedChatThreads']),
      mutedChats: _strings(raw['mutedChats']),
      unreadChatMarks: _strings(raw['unreadChatMarks']),
      chatDrafts: {
        if (raw['chatDrafts'] case final Map drafts)
          for (final entry in drafts.entries)
            if (entry.value is String) entry.key.toString(): entry.value,
      },
      mediaAutoplay: raw['mediaAutoplay'] == null
          ? UiPrefs.defaults().mediaAutoplay
          : raw['mediaAutoplay'] == true,
      mediaMuted: raw['mediaMuted'] == null
          ? UiPrefs.defaults().mediaMuted
          : raw['mediaMuted'] == true,
      mediaQuality: MediaQuality.values.asNameMap()[raw['mediaQuality']] ??
          UiPrefs.defaults().mediaQuality,
      feedOrder: FeedOrder.values.asNameMap()[raw['feedOrder']] ??
          UiPrefs.defaults().feedOrder,
      newsTextScale: raw['newsTextScale'] is num
          ? (raw['newsTextScale'] as num).toDouble().clamp(0.85, 1.5)
          : 1,
      newsImages: raw['newsImages'] is bool ? raw['newsImages'] as bool : true,
      peerVideo: raw['peerVideo'] != false,
      feedSource: raw['feedSource'] is String
          ? raw['feedSource'] as String
          : UiPrefs.defaults().feedSource,
      reelsOrder: FeedOrder.values.asNameMap()[raw['reelsOrder']] ??
          UiPrefs.defaults().reelsOrder,
      emojiPickerScale: (raw['emojiPickerScale'] is num)
          ? (raw['emojiPickerScale'] as num).toDouble().clamp(0.7, 1.6)
          : UiPrefs.defaults().emojiPickerScale,
      emojiPickerColumns: (raw['emojiPickerColumns'] is num)
          ? (raw['emojiPickerColumns'] as num).toInt().clamp(5, 12)
          : UiPrefs.defaults().emojiPickerColumns,
      emojiPickerStyle:
          parseEmojiPickerStyle(raw['emojiPickerStyle']?.toString()),
      gifApiKey: gifApiKey,
      translationProvider:
          parseTranslationProvider(raw['translationProvider']?.toString()),
      translationAuthKey: (raw['translationAuthKey'] as String? ?? '').trim(),
      translationUsePro: raw['translationUsePro'] == true,
      translationTimeoutMs: timeoutMs.clamp(2000, 60000),
      translationDeepLxUrl: (raw['translationDeepLxUrl'] as String? ??
              UiPrefs.defaults().translationDeepLxUrl)
          .trim(),
      telemetryEnabled: raw['telemetryEnabled'] == true,
      defaultReplyAudience:
          InteractionAudience.parse(raw['defaultReplyAudience']),
      defaultQuoteAudience:
          InteractionAudience.parse(raw['defaultQuoteAudience']),
      clientMonitoringEnabled: raw['clientMonitoringEnabled'] == true,
      relayAdminToken: (raw['relayAdminToken'] as String? ?? '').trim(),
      presenceStatus: _parsePresence(raw['presenceStatus']?.toString()),
      audioInputDeviceId: (raw['audioInputDeviceId'] as String? ?? '').trim(),
      audioOutputDeviceId: (raw['audioOutputDeviceId'] as String? ?? '').trim(),
    );
  }

  ThemeMode get flutterThemeMode {
    switch (themeMode) {
      case UiThemeMode.light:
        return ThemeMode.light;
      case UiThemeMode.dark:
        return ThemeMode.dark;
      case UiThemeMode.system:
        return ThemeMode.system;
    }
  }

  Locale? get flutterLocale {
    final tag = localeTag.trim();
    if (tag.isEmpty) return null;
    return Locale(tag);
  }

  VisualDensity get visualDensity => density == UiDensity.compact
      ? VisualDensity.compact
      : VisualDensity.standard;

  Color get accentColor => Color(accent);
}
