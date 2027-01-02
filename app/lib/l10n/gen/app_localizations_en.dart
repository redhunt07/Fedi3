// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get mediaQualityTitle => 'Quality of the photos and videos you send';

  @override
  String get mediaQualityStandard => 'Standard: lighter and faster';

  @override
  String get mediaQualityHigh => 'High: more detail, larger files';

  @override
  String mediaPreparingVideo(int percent) {
    return 'Preparing the video… $percent%';
  }

  @override
  String get fileErrUnsupported =>
      'This file cannot be used: its format is not supported, or it is damaged.';

  @override
  String get fileErrUnreadable =>
      'This file could not be read. If it is on a cloud drive, check the connection or download it to this device first.';

  @override
  String get fileErrTooLarge => 'This file is too large.';

  @override
  String get fileReading => 'Opening the file…';

  @override
  String get visualFileTooLarge =>
      'The file exceeds the 20 MiB limit. Select a shorter or compressed video.';

  @override
  String get visualTitle => 'Stories & Reels';

  @override
  String get visualStories => 'Stories';

  @override
  String get visualReels => 'Reels';

  @override
  String get visualEmpty => 'No visual posts yet';

  @override
  String get visualMore => 'Load more';

  @override
  String get visualDiscussion => 'Open discussion';

  @override
  String get visualExpired => 'This story has expired';

  @override
  String get visualNewReel => 'New reel';

  @override
  String get visualStoryPublicHint =>
      'Public photo or video. The story disappears from Fedi3 feeds after 24 hours.';

  @override
  String get visualReelPublicHint =>
      'Public video. Reels stay available until deleted.';

  @override
  String get visualPickGallery => 'Gallery';

  @override
  String get visualRecordVideo => 'Record video';

  @override
  String get visualPickStoryHint => 'Choose a photo or video';

  @override
  String get visualPickReelHint => 'Choose a video';

  @override
  String get visualCaption => 'Caption (optional)';

  @override
  String get visualCameraDenied =>
      'Allow camera and microphone access in the system settings to shoot here.';

  @override
  String get visualCameraUnavailable =>
      'Camera not available. You can still pick from the gallery.';

  @override
  String get visualCameraRetry => 'Try again';

  @override
  String get visualFlash => 'Flash';

  @override
  String get visualFlipCamera => 'Switch camera';

  @override
  String get visualShutterHintStory => 'Tap for a photo, hold for a video';

  @override
  String get visualShutterHintReel => 'Tap or hold to record';

  @override
  String get visualRetake => 'Retake';

  @override
  String get visualShareStory => 'Your story';

  @override
  String get visualShareReel => 'Share';

  @override
  String get visualStopRecording => 'Stop recording';

  @override
  String get visualTakePhoto => 'Take photo';

  @override
  String get appTitle => 'Fedi3';

  @override
  String get navTimeline => 'Home';

  @override
  String get navCompose => 'Compose';

  @override
  String get navNotifications => 'Notifications';

  @override
  String get navSearch => 'Search';

  @override
  String get navChat => 'Chat';

  @override
  String get settingsRelaysHint =>
      'Choose relays, discover peers, and check connectivity.';

  @override
  String get navRelays => 'Relays';

  @override
  String get navSettings => 'Settings';

  @override
  String get save => 'Save';

  @override
  String get cancel => 'Cancel';

  @override
  String get ok => 'OK';

  @override
  String err(String error) {
    return 'Error: $error';
  }

  @override
  String get copy => 'Copy';

  @override
  String get copied => 'Copied';

  @override
  String get enabled => 'Enabled';

  @override
  String get disabled => 'Disabled';

  @override
  String get coreAuthErrorTitle => 'Core authentication failed';

  @override
  String get coreAuthErrorHint =>
      'Check the internal token in Security settings. If a separate development core is running, use the same token or stop it and start the core from the app.';

  @override
  String get networkErrorTitle => 'Network issue';

  @override
  String get networkErrorHint => 'Check your connection and try again.';

  @override
  String get networkErrorRetry => 'Retry';

  @override
  String get coreOnline => 'Core online';

  @override
  String get relayRefusedTitle => 'The relay does not recognize this device';

  @override
  String get relayRefusedShort => 'Relay access refused';

  @override
  String get relayRefusedHint =>
      'The account token saved here is not the one registered on the relay, so the relay does not accept files from this device or deliver messages to it. On a device where the account works, open Settings → Advanced → Server and connection and copy the Account token on the relay without saving. Paste it into the same page here and save. If no device works, ask the administrator of the relay for a new token. Do not remove the account from this device.';

  @override
  String get relayRefusedFix => 'How to fix it';

  @override
  String get relayRefusedOpen => 'Enter the token';

  @override
  String get coreOffline => 'Core offline';

  @override
  String get searchTitle => 'Search';

  @override
  String get searchHint => 'Search posts, users, hashtags';

  @override
  String get searchTabPosts => 'Posts';

  @override
  String get searchTabUsers => 'Users';

  @override
  String get searchTabHashtags => 'Hashtags';

  @override
  String get searchRecent => 'Recent searches';

  @override
  String get searchClearHistory => 'Clear history';

  @override
  String get searchNoResults => 'No results';

  @override
  String get searchShowingFor => 'Showing results for';

  @override
  String get searchSourceTitle => 'Where to search';

  @override
  String get searchScopeNetwork => 'Whole Fedi3 network';

  @override
  String get searchScopeNetworkHint =>
      'This device and the relays, which share their public posts';

  @override
  String get searchScopeDevice => 'This device only';

  @override
  String get searchScopeDeviceHint =>
      'The posts already here. What you type never leaves the device';

  @override
  String get searchFromTitle => 'Written by';

  @override
  String get searchFromHint => 'name or name@server';

  @override
  String get searchContentMedia => 'With media';

  @override
  String get searchContentLinks => 'With links';

  @override
  String get searchContentPolls => 'With polls';

  @override
  String get searchPeriodTitle => 'When';

  @override
  String get searchPeriodAny => 'Any time';

  @override
  String get searchPeriodDay => 'Last 24 hours';

  @override
  String get searchPeriodWeek => 'Last week';

  @override
  String get searchPeriodMonth => 'Last month';

  @override
  String get searchPeriodYear => 'Last year';

  @override
  String get searchTips =>
      'You can also type \"exact words\", -word to leave one out, #hashtag and from:name.';

  @override
  String get searchNetworkUnavailable =>
      'The relay is not answering: these are only the posts on this device.';

  @override
  String get searchNoResultsHint =>
      'Only public posts can be found. Try fewer words or remove a filter.';

  @override
  String get searchClear => 'Clear';

  @override
  String searchTagCount(int count) {
    return '$count posts';
  }

  @override
  String get chatTitle => 'Chat';

  @override
  String get chatThreadTitle => 'Conversation';

  @override
  String get chatNewTitle => 'New chat';

  @override
  String get chatNewTooltip => 'Start a new chat';

  @override
  String get chatNewMissingFields => 'Add recipients and a message.';

  @override
  String get chatNewFailed => 'Failed to create chat.';

  @override
  String get chatRecipients => 'Recipients';

  @override
  String get chatRecipientsHint =>
      'e.g. @alice@example.com, https://server/users/bob';

  @override
  String get chatMessage => 'Message';

  @override
  String get chatMessageHint => 'Write a message…';

  @override
  String get chatCreate => 'Create';

  @override
  String get chatSend => 'Send';

  @override
  String get chatRefresh => 'Refresh';

  @override
  String get chatThreadsEmpty => 'No chats yet';

  @override
  String get chatE2eBadge => 'End-to-end encrypted';

  @override
  String get announcementsTitle => 'Announcements';

  @override
  String get announcementsSubtitle => 'Official updates from the maintainers';

  @override
  String get announcementsEmpty => 'No announcements available.';

  @override
  String get announcementsRefresh => 'Refresh';

  @override
  String get announcementsNewAlert => 'New announcements from the maintainers';

  @override
  String get announcementsOpen => 'Open';

  @override
  String get announcementsOffline =>
      'Cannot reach the repository: showing the last cached copy.';

  @override
  String get announcementsSource => 'Git source';

  @override
  String announcementsLastSync(String when) {
    return 'Last check: $when';
  }

  @override
  String get announcementsMarkRead => 'Mark as read';

  @override
  String get chatSelectThreadHint => 'Select a conversation to read it here.';

  @override
  String get chatEmptyHint =>
      'End-to-end encrypted conversations will appear here.';

  @override
  String get chatEmpty => 'No messages yet';

  @override
  String get chatNoMessages => 'No messages';

  @override
  String get chatDirectMessage => 'Direct message';

  @override
  String get chatGroup => 'Group chat';

  @override
  String get chatMessageDeleted => 'Message deleted';

  @override
  String get chatMessageEmpty => 'Empty message';

  @override
  String get chatEdit => 'Edit';

  @override
  String get chatDelete => 'Delete';

  @override
  String get chatEditTitle => 'Edit message';

  @override
  String get chatDeleteTitle => 'Delete message';

  @override
  String get chatSave => 'Save';

  @override
  String get chatNewDmTab => 'Message';

  @override
  String get chatNewGroupTab => 'Group';

  @override
  String get chatNewSearchHint => 'Search mutual contacts';

  @override
  String get chatNewMutualEmpty => 'No mutual contacts';

  @override
  String get chatNewMutualHint =>
      'Follow someone and have them follow you back to start a chat.';

  @override
  String get chatNewSortTitle => 'Sort';

  @override
  String get chatNewSortInteractions => 'Interactions';

  @override
  String get chatNewSortAlpha => 'A-Z';

  @override
  String chatNewInteractions(int count) {
    return 'Interactions: $count';
  }

  @override
  String get chatNewGroupName => 'Group name';

  @override
  String get chatNewGroupNameHint => 'e.g. Project team';

  @override
  String get chatNewCreateGroup => 'Create group';

  @override
  String chatNewSelectedCount(int count) {
    return '$count selected';
  }

  @override
  String get chatNewGroupDefault => 'Group';

  @override
  String get chatRoleOwner => 'Owner';

  @override
  String get chatRoleAdmin => 'Admin';

  @override
  String get callAudio => 'Audio call';

  @override
  String get callVideo => 'Video call';

  @override
  String get callIncoming => 'Incoming call';

  @override
  String get callMissed => 'Missed call';

  @override
  String get callMissedVideo => 'Missed video call';

  @override
  String get callIncomingVideo => 'Video call';

  @override
  String get callIncomingAudio => 'Audio call';

  @override
  String get callAccept => 'Accept';

  @override
  String get callDecline => 'Decline';

  @override
  String get chatAudioNote => 'Audio note';

  @override
  String get chatVideoNote => 'Video message';

  @override
  String get chatSendNote => 'Send note';

  @override
  String get voicePlay => 'Play';

  @override
  String get voicePause => 'Pause';

  @override
  String get voiceResume => 'Continue recording';

  @override
  String get voiceListen => 'Stop and listen';

  @override
  String get voiceDiscard => 'Discard';

  @override
  String get voiceRecordFailed => 'Could not record. Check the microphone.';

  @override
  String get videoRecordFailed =>
      'Could not record. Check the camera and the microphone.';

  @override
  String get callNoPermission => 'Microphone permission denied';

  @override
  String get callMute => 'Mute';

  @override
  String get callUnmute => 'Unmute';

  @override
  String get callCamera => 'Camera';

  @override
  String get callScreenShare => 'Share screen';

  @override
  String get callEnd => 'End call';

  @override
  String get callConnecting => 'Connecting…';

  @override
  String get callWaiting => 'Waiting…';

  @override
  String get callNoAnswer => 'No answer';

  @override
  String get callReconnecting => 'Reconnecting…';

  @override
  String get callRinging => 'Ringing…';

  @override
  String get callEnded => 'Call ended';

  @override
  String get callEndedDeclined => 'Call declined';

  @override
  String get callEndedBusy => 'On another call';

  @override
  String get callEndedLost => 'Connection lost';

  @override
  String get callEndedFailed => 'The call could not start';

  @override
  String get callMicrophoneHint =>
      'Check the microphone, its permission and the network, then call again.';

  @override
  String get callReturn => 'Return to the call';

  @override
  String get callWeakConnection => 'Weak connection';

  @override
  String get callSpeaker => 'Speaker';

  @override
  String get callCameraFailed => 'Could not turn on the camera.';

  @override
  String get callScreenShareFailed => 'Could not share the screen.';

  @override
  String get chatSearchAllTitle => 'Search chats';

  @override
  String get chatSearchAllHint => 'Search all conversations';

  @override
  String get chatSearchTooltip => 'Search messages';

  @override
  String get chatSearchHint => 'Search in chat';

  @override
  String get chatSearchNoResults => 'No messages found';

  @override
  String get chatForward => 'Forward';

  @override
  String get chatForwardTitle => 'Forward to…';

  @override
  String get chatForwarded => 'Message forwarded';

  @override
  String get chatMediaFallback => 'Attachment';

  @override
  String get chatPreviewPhoto => 'Photo';

  @override
  String get chatPreviewVideo => 'Video';

  @override
  String get chatPreviewAudio => 'Audio';

  @override
  String chatPreviewAttachments(int count) {
    return '$count attachments';
  }

  @override
  String get chatNewMessage => 'New message';

  @override
  String get chatNewMessageBody => 'You have a new message.';

  @override
  String get chatOpen => 'Open';

  @override
  String get chatGif => 'GIF';

  @override
  String get chatGifSearchHint => 'Search GIFs…';

  @override
  String get chatGifEmpty => 'No GIFs found';

  @override
  String get chatGifMissingKey =>
      'Add a GIF API key in Settings to enable search.';

  @override
  String get chatEdited => 'edited';

  @override
  String get chatRecordingEmpty => 'Nothing was recorded. Try again.';

  @override
  String get chatStatusPending => 'Pending';

  @override
  String get chatStatusQueued => 'Queued';

  @override
  String get chatStatusSent => 'Sent';

  @override
  String get chatStatusDelivered => 'Delivered';

  @override
  String get chatStatusSeenAll => 'Read by everyone';

  @override
  String get chatStatusSeen => 'Seen';

  @override
  String get chatReply => 'Reply';

  @override
  String get chatReplyClear => 'Cancel reply';

  @override
  String get chatReplyUnknown => 'Original message';

  @override
  String get chatMembers => 'Members';

  @override
  String get chatReact => 'React';

  @override
  String get chatDeleteThread => 'Delete chat';

  @override
  String get chatDeleteThreadHint =>
      'This chat will be removed from your device.';

  @override
  String get chatDeleteGroup => 'Delete group';

  @override
  String get chatDeleteGroupHint =>
      'The group will be deleted for every member.';

  @override
  String get chatLeaveGroup => 'Leave group';

  @override
  String get chatLeaveGroupHint =>
      'The group will remain available to the other members.';

  @override
  String get chatLatest => 'Go to the latest message';

  @override
  String get chatMoreActions => 'More actions';

  @override
  String get chatPin => 'Pin chat';

  @override
  String get chatUnpin => 'Unpin chat';

  @override
  String get chatPinMessage => 'Pin message';

  @override
  String get chatUnpinMessage => 'Unpin message';

  @override
  String get chatPinned => 'Message pinned';

  @override
  String get chatPinnedMessage => 'PINNED MESSAGE';

  @override
  String get chatUnpinned => 'Message unpinned';

  @override
  String get chatInviteCopied => 'Invite link copied';

  @override
  String get chatJoinTitle => 'Join a group';

  @override
  String get chatJoinHint => 'Paste the invite link (fedi3://chat/...)';

  @override
  String get chatJoinAction => 'Join';

  @override
  String get chatJoinInvalid => 'Invalid invite link';

  @override
  String chatTyping(String name) {
    return '$name is typing…';
  }

  @override
  String get chatTypingDirect => 'typing…';

  @override
  String chatTypingTwo(String first, String second) {
    return '$first and $second are typing…';
  }

  @override
  String get chatTypingMany => 'Several people are typing…';

  @override
  String chatSeenBy(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Seen by $count people',
      one: 'Seen by 1 person',
    );
    return '$_temp0';
  }

  @override
  String get chatSeenNotYet => 'Not seen yet';

  @override
  String get chatSeenByNobody => 'Nobody has seen it yet';

  @override
  String chatSeenAt(String when) {
    return 'Seen: $when';
  }

  @override
  String get coreStart => 'Start core';

  @override
  String get coreStop => 'Stop core';

  @override
  String get timelineEmptyHint =>
      'Follow people or explore the Fediverse to fill this timeline.';

  @override
  String get timelineEmptyFilterHint => 'No post matches the filters in use.';

  @override
  String get listNoItems => 'No items';

  @override
  String get listEnd => 'End';

  @override
  String get listLoadMore => 'Load more';

  @override
  String timelineNewPosts(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count new posts',
      one: '1 new post',
    );
    return '$_temp0';
  }

  @override
  String get timelineRefreshTitle => 'Refresh';

  @override
  String get timelineRefreshHint =>
      'Fetch what was published while you were offline';

  @override
  String get activityBoost => 'Boost';

  @override
  String get activityReply => 'Reply';

  @override
  String get activityLike => 'Like';

  @override
  String get activityReact => 'React';

  @override
  String get activityReplyTitle => 'Reply';

  @override
  String get activityReplyHint => 'Write a reply.';

  @override
  String get activityCancel => 'Cancel';

  @override
  String get activitySend => 'Send';

  @override
  String get activityUnsupported => 'Unsupported item';

  @override
  String get activityViewRaw => 'View raw';

  @override
  String get activityHideRaw => 'Hide raw';

  @override
  String get noteInReplyTo => 'In reply to';

  @override
  String noteBoostedBy(String name) {
    return 'Boosted by $name';
  }

  @override
  String get noteThreadTitle => 'Conversation';

  @override
  String get noteLoadingThread => 'Loading…';

  @override
  String get noteShowReplies => 'Show replies';

  @override
  String get noteHideReplies => 'Hide replies';

  @override
  String get noteLoadingReplies => 'Loading replies…';

  @override
  String noteRepliesShow(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Show $count replies',
      one: 'Show 1 reply',
    );
    return '$_temp0';
  }

  @override
  String get noteRepliesNone => 'No replies to show';

  @override
  String get noteInteractionsShow => 'Show who';

  @override
  String get noteInteractionsLocal => 'Those known to this device';

  @override
  String get noteLikedBy => 'Liked by';

  @override
  String get noteBoostsOf => 'Boosted by';

  @override
  String get noteQuotedBy => 'Quoted by';

  @override
  String get noteOpenConversation => 'Open the conversation';

  @override
  String threadReplies(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count replies',
      one: '1 reply',
      zero: 'No replies yet',
    );
    return '$_temp0';
  }

  @override
  String get threadOrderTooltip => 'Order of the replies';

  @override
  String get threadOrderOldest => 'Oldest first';

  @override
  String get threadOrderNewest => 'Newest first';

  @override
  String get threadLookingForReplies => 'Looking for other replies…';

  @override
  String get threadLookingForEarlier => 'Looking for the earlier posts…';

  @override
  String get threadEarlierMissing =>
      'The server of the earlier posts of this conversation is not answering now.';

  @override
  String get threadEarlierHidden =>
      'This answers a post that was deleted or is not public, so you cannot see it.';

  @override
  String noteInteractionsMore(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other:
          'and $count other people, whom the server of the post does not name',
      one: 'and 1 other person, whom the server of the post does not name',
    );
    return '$_temp0';
  }

  @override
  String get noteMoreReactions => 'Show all the reactions';

  @override
  String get noteAuthorTag => 'Author';

  @override
  String get threadReplyMissing => 'This reply cannot be shown here';

  @override
  String threadReplyMissingFrom(String author) {
    return 'The reply of $author cannot be shown here';
  }

  @override
  String get threadOpenInBrowser => 'Open in the browser';

  @override
  String threadShowAll(int count) {
    return 'Show the whole conversation ($count)';
  }

  @override
  String get noteReactionAdd => 'Add reaction';

  @override
  String get noteContentWarning => 'Content warning';

  @override
  String get noteShowContent => 'Show';

  @override
  String get noteHideContent => 'Hide';

  @override
  String get noteActions => 'Actions';

  @override
  String get noteEdit => 'Edit';

  @override
  String get noteDelete => 'Delete';

  @override
  String get noteDeleted => 'Note deleted';

  @override
  String get noteEditTitle => 'Edit post';

  @override
  String get noteEditSave => 'Save';

  @override
  String get noteEditMissingAudience => 'Missing audience';

  @override
  String get noteDeleteTitle => 'Delete note';

  @override
  String get noteDeleteHint => 'Are you sure you want to delete this note?';

  @override
  String get noteDeleteConfirm => 'Delete';

  @override
  String get noteDeleteMissingAudience => 'Missing audience';

  @override
  String get timeAgoJustNow => 'just now';

  @override
  String timeAgoMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes ago',
      one: '1 minute ago',
    );
    return '$_temp0';
  }

  @override
  String timeAgoHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours ago',
      one: '1 hour ago',
    );
    return '$_temp0';
  }

  @override
  String timeAgoDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String timeAgoMonths(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count months ago',
      one: '1 month ago',
    );
    return '$_temp0';
  }

  @override
  String timeAgoYears(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count years ago',
      one: '1 year ago',
    );
    return '$_temp0';
  }

  @override
  String timeShortMinutes(int count) {
    return '$count min';
  }

  @override
  String timeShortHours(int count) {
    return '$count h';
  }

  @override
  String timeShortDays(int count) {
    return '$count d';
  }

  @override
  String get firstRunTitle => 'Welcome';

  @override
  String get firstRunIntro =>
      'Your social network, on your device. Federated, private, yours.';

  @override
  String get firstRunLoginTitle => 'I already have an account';

  @override
  String get firstRunLoginHint =>
      'Sign in with a Fedi3 account you already set up.';

  @override
  String get firstRunCreateTitle => 'Create new account';

  @override
  String get firstRunCreateHint =>
      'Set up your identity in a few seconds, we\'ll guide you step by step.';

  @override
  String get inviteTitle => 'Invite someone';

  @override
  String get inviteTileHint =>
      'A link and a QR code to bring friends to Fedi3.';

  @override
  String get inviteHint =>
      'Whoever opens this link can install Fedi3, create an account on your relay and follow you.';

  @override
  String get inviteUnavailable =>
      'Your account has no public relay address, so there is no link to share.';

  @override
  String get inviteRelayOutdated =>
      'Your relay does not have the invitation page yet: it must be updated before you share the link.';

  @override
  String get inviteShare => 'Share the invitation';

  @override
  String inviteShareText(String url) {
    return 'Join me on Fedi3: $url';
  }

  @override
  String get inviteHaveOne => 'I have an invitation';

  @override
  String get inviteLinkLabel => 'Invitation link';

  @override
  String get inviteInvalid => 'This is not a Fedi3 invitation.';

  @override
  String get inviteContinue => 'Continue';

  @override
  String inviteReceived(String handle) {
    return '$handle invited you';
  }

  @override
  String get inviteReceivedHint =>
      'Create an account and find them already among the people to follow. You will use their relay, or choose another one.';

  @override
  String get starterTitle => 'Who to follow';

  @override
  String get starterHint =>
      'Pick a few accounts to fill your home feed. You can stop following them at any time.';

  @override
  String get starterTileHint => 'People on your relay and lists by topic.';

  @override
  String get starterInvitedBy => 'Who invited you';

  @override
  String get starterRelayPeople => 'On your relay';

  @override
  String get starterRelayPeopleHint =>
      'People who use Fedi3 near you on the network.';

  @override
  String get starterSelectAll => 'Select all';

  @override
  String get starterSelectNone => 'Select none';

  @override
  String starterFollow(int count) {
    return 'Follow $count';
  }

  @override
  String get starterSkip => 'Not now';

  @override
  String starterFollowed(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'You now follow $count accounts',
      one: 'You now follow 1 account',
    );
    return '$_temp0';
  }

  @override
  String starterFollowFailed(String accounts) {
    return 'Not reachable right now: $accounts';
  }

  @override
  String get onboardingErrClosedRelay =>
      'This relay is invite-only. Choose another one, or paste the code its operator gave you above.';

  @override
  String get onboardingErrUserTaken =>
      'This username is already in use on this relay. Choose another one.';

  @override
  String get firstRunRelayPreviewTitle => 'Relay network preview';

  @override
  String get firstRunRelayPreviewRelays => 'Relays';

  @override
  String get firstRunRelayPreviewPeers => 'Peers';

  @override
  String get firstRunRelayPreviewEmpty => 'No data yet';

  @override
  String get firstRunRelayPreviewError => 'Failed to load relay preview.';

  @override
  String get relayDirectoryTitle => 'Relay directory';

  @override
  String get relayDirectoryHint =>
      'Relays published in relays/relays.json, ranked by the latency measured from this device.';

  @override
  String get relayDirectoryRefresh => 'Refresh';

  @override
  String get relayDirectoryMeasuring => 'Measuring relay latency…';

  @override
  String get relayDirectoryEmpty => 'No relays available';

  @override
  String relayDirectoryError(String error) {
    return 'Directory unavailable: $error';
  }

  @override
  String get relayDirectoryAddYours => 'Add your relay';

  @override
  String get relayDirectoryUse => 'Use';

  @override
  String relayDirectoryRank(int rank) {
    return '#$rank';
  }

  @override
  String get relayDirectoryTapHint => 'Tap a relay to use it.';

  @override
  String relayLatencyMs(int ms) {
    return '$ms ms';
  }

  @override
  String get relayLatencyOffline => 'unreachable';

  @override
  String get relayLatencyTlsMismatch => 'TLS host mismatch';

  @override
  String get relayLatencyTlsCertificate => 'invalid TLS certificate';

  @override
  String get relayLatencyTimeout => 'timeout';

  @override
  String get relayLatencyHttpError => 'HTTP error';

  @override
  String get relayLatencyNetworkError => 'network error';

  @override
  String relayLatencyMeasuredAt(String time) {
    return 'Measured at $time';
  }

  @override
  String get onboardingCreateTitle => 'Create account';

  @override
  String get onboardingCreateIntro =>
      'Fill the required fields to create a new setup. The core will start automatically after saving.';

  @override
  String get onboardingLoginTitle => 'Log in';

  @override
  String get onboardingLoginIntro =>
      'Use a device where you are already signed in: with a QR code, or with a backup file. No keys to type.';

  @override
  String get onboardingImportBackup => 'Import a backup file';

  @override
  String get onboardingRelaySelect => 'Relay selection';

  @override
  String get onboardingRelayDiscover => 'Discover';

  @override
  String get onboardingRelayDiscovering => 'Discovering…';

  @override
  String get onboardingRelayListHint =>
      'Pick a relay from the shared list or enter one manually.';

  @override
  String get onboardingRelayPick => 'Select a relay';

  @override
  String get onboardingRelayCustom => 'Use custom relay settings';

  @override
  String get onboardingAdvanced => 'Advanced settings';

  @override
  String get onboardingRecoveryTitle => 'Recovery key';

  @override
  String get onboardingInstanceUrl => 'Instance URL (https://...)';

  @override
  String get onboardingRecoveryCode => 'Second code (relay token)';

  @override
  String get onboardingRecoveryCodeField => 'Recovery key';

  @override
  String get onboardingTwoCodes => 'I have two separate codes';

  @override
  String get onboardingErrSecondCode =>
      'This key was created by an earlier version: also enter the second code (relay token) you saved with it.';

  @override
  String get onboardingInviteCode => 'Relay invite code';

  @override
  String get onboardingErrInviteShort =>
      'The invite code is too short (at least 16 characters).';

  @override
  String get editAccountRelayToken => 'Account token on the relay';

  @override
  String get editAccountRelayTokenHint =>
      'Created by the app. Change it only to reconnect a device the relay does not recognise.';

  @override
  String get securityInternalTokenDev =>
      'For developers only. You do not need to know or save it.';

  @override
  String get securityShowRecoveryKey => 'Show recovery key';

  @override
  String get onboardingConnect => 'Connect';

  @override
  String get onboardingManualConfig => 'Configure manually';

  @override
  String get onboardingRecoveryHint =>
      'Keep this key somewhere safe: you need it to get into your account from another device or after a restore. Anyone who knows it can get in as you.';

  @override
  String get onboardingCopy => 'Copy';

  @override
  String get composeTitle => 'Compose';

  @override
  String composeCharCount(int used, int max) {
    return '$used/$max';
  }

  @override
  String composeCoreNotRunning(String settings, String start) {
    return 'Core not running: go to $settings and press $start.';
  }

  @override
  String get composeWhatsHappening => 'Write what you think.';

  @override
  String get composePublic => 'Public';

  @override
  String get composePublicHint => 'If off: followers-only';

  @override
  String get backgroundServiceTitle => 'Background notifications';

  @override
  String get backgroundServiceHint =>
      'Messages, calls and notifications arrive while the app is closed.';

  @override
  String get backgroundServiceRunning => 'Service active';

  @override
  String get backgroundServiceIdle => 'Service paused (app in foreground)';

  @override
  String get backgroundSetupTitle => 'Don\'t miss calls and messages';

  @override
  String get backgroundSetupBody =>
      'Android needs your permission to let Fedi3 receive calls and messages while it is closed.';

  @override
  String get backgroundSetupNotifications => 'Notifications';

  @override
  String get backgroundSetupNotificationsHint =>
      'Shows new messages and who is calling.';

  @override
  String get backgroundSetupServiceHint =>
      'Waits for news while the app is closed.';

  @override
  String get backgroundSetupBattery => 'No battery limits';

  @override
  String get backgroundSetupBatteryHint =>
      'Calls and messages arrive at once, also with the screen off.';

  @override
  String get backgroundSetupFullScreen => 'Calls on the locked screen';

  @override
  String get backgroundSetupFullScreenHint =>
      'A call turns the screen on and you answer without unlocking.';

  @override
  String get backgroundSetupAllow => 'Allow';

  @override
  String get backgroundSetupDone => 'Allowed';

  @override
  String get backgroundNotificationsTitle => 'Allow notifications';

  @override
  String get backgroundNotificationsHint =>
      'Android does not let Fedi3 show notifications, so you see neither messages nor calls. Tap to allow them.';

  @override
  String get backgroundBatteryTitle => 'Allow calls with the screen off';

  @override
  String get backgroundBatteryHint =>
      'Android limits Fedi3 to save battery, so calls and messages can arrive late. Tap to lift the limit.';

  @override
  String get backgroundFullScreenTitle => 'Show calls on the locked screen';

  @override
  String get backgroundFullScreenHint =>
      'Android does not let an incoming call turn the screen on. Tap to allow it.';

  @override
  String get backgroundServiceNotificationBody => 'Checking for new activity';

  @override
  String get pushSourceTitle => 'How news arrives';

  @override
  String get pushSourceGoogle => 'Google';

  @override
  String pushSourceApp(String app) {
    return '$app (UnifiedPush)';
  }

  @override
  String get pushSourceDirect => 'Direct connection';

  @override
  String get pushWorks =>
      'Your phone is woken up only when something arrives. The signal does not say who wrote or what.';

  @override
  String get pushStarting => 'Connecting. Until then Fedi3 checks by itself.';

  @override
  String get pushDirect =>
      'Fedi3 stays on and checks by itself. It uses more battery.';

  @override
  String get pushNoGoogle =>
      'This phone has no Google services, so Fedi3 stays on and checks by itself.';

  @override
  String get pushNoApp =>
      'The app you chose is no longer installed, so Fedi3 stays on and checks by itself.';

  @override
  String get pushNoRelay =>
      'Your relay cannot wake up the phone yet, so Fedi3 stays on and checks by itself.';

  @override
  String get pushNoAccountRelay =>
      'Your account uses no relay, so nothing can wake up the phone: Fedi3 stays on by itself. It uses more battery.';

  @override
  String get pushRefused =>
      'The push service does not answer, so Fedi3 stays on and checks by itself. It tries again when you open the app.';

  @override
  String get pushNeedsApp =>
      'To use UnifiedPush, install an app such as ntfy and come back here.';

  @override
  String get composeAddMediaTitle => 'Add media';

  @override
  String get composeAddMediaHint => 'Images, videos or audio';

  @override
  String get composeDropMediaTitle => 'Drop your media here';

  @override
  String get composeDropMediaHint =>
      'Images, videos or audio — or choose files';

  @override
  String get composeChooseFiles => 'Choose files';

  @override
  String get composeAddMediaPath => 'Add media (path)';

  @override
  String get replyRemoveAttachment => 'Remove attachment';

  @override
  String get composeAddMedia => 'Attach media';

  @override
  String get composeDropHere => 'Drop files to attach';

  @override
  String get composeClearDraft => 'Clear draft';

  @override
  String get composeDraftSaved => 'Draft saved';

  @override
  String get composeDraftRestored => 'Draft restored';

  @override
  String get composeDraftCleared => 'Draft cleared';

  @override
  String get composeDraftResumeTooltip => 'Resume draft';

  @override
  String get composeDraftDeleteTooltip => 'Delete draft';

  @override
  String get composeQuickHint => 'What\'s happening in the Fediverse?';

  @override
  String get translationTitle => 'Translation';

  @override
  String get translationHint => 'DeepL or DeepLX settings';

  @override
  String get translationProviderLabel => 'Provider';

  @override
  String get translationProviderDeepL => 'DeepL';

  @override
  String get translationProviderDeepLX => 'DeepLX';

  @override
  String get translationAuthKeyLabel => 'Auth key';

  @override
  String get translationAuthKeyHint => 'DeepL API key';

  @override
  String get translationUseProLabel => 'Pro account';

  @override
  String get translationUseProHint =>
      'Use api.deepl.com instead of api-free.deepl.com';

  @override
  String get translationDeepLXUrlLabel => 'DeepLX endpoint';

  @override
  String get translationDeepLXUrlHint => 'https://…/translate';

  @override
  String get translationDeepLHint =>
      'A DeepL API key is needed. The free one is created on deepl.com, in the page of your account.';

  @override
  String get translationDeepLXHint =>
      'Write the full address of your DeepLX service. The public one now asks for a personal key inside the address.';

  @override
  String get noteTranslateSetup =>
      'Translation is not set up: it needs a DeepL key or the address of a DeepLX service.';

  @override
  String get noteTranslateRefused =>
      'The translation service answered without translating. Check the key or the address in the settings.';

  @override
  String get noteTranslateOpenSettings => 'Translation settings';

  @override
  String get scanCameraUnavailable => 'The camera is not available';

  @override
  String get scanCameraUnavailableHint =>
      'Allow Fedi3 to use the camera in the system settings, then try again.';

  @override
  String get translationTimeoutLabel => 'Timeout';

  @override
  String translationTimeoutValue(int seconds) {
    String _temp0 = intl.Intl.pluralLogic(
      seconds,
      locale: localeName,
      other: '$seconds seconds',
      one: '$seconds second',
    );
    return '$_temp0';
  }

  @override
  String translationTargetLabel(String lang) {
    return 'Target language: $lang';
  }

  @override
  String get noteTranslate => 'Translate';

  @override
  String get noteShowTranslation => 'Show translation';

  @override
  String get noteShowOriginal => 'Show original';

  @override
  String noteTranslatedFrom(String lang) {
    return 'Translated from $lang';
  }

  @override
  String noteTranslateFailed(String error) {
    return 'Translation failed: $error';
  }

  @override
  String get composePost => 'Post';

  @override
  String get composeAttachments => 'Attachments';

  @override
  String composeMediaId(String id) {
    return 'mediaId=$id';
  }

  @override
  String get composeFileFallback => 'file';

  @override
  String get composeMediaFilePathLabel => 'Media file path (desktop/dev)';

  @override
  String get composeMediaFilePathHint =>
      'C:\\\\path\\\\img.png or /home/user/img.png';

  @override
  String get composeNotUploaded => 'Not uploaded';

  @override
  String get composeQueuedOk => 'OK: queued for delivery';

  @override
  String get composeErrEmptyContent => 'ERR: empty content';

  @override
  String composeErrUnableReadFile(String error) {
    return 'ERR: unable to read file: $error';
  }

  @override
  String composeErrUnablePickFile(String error) {
    return 'ERR: file picker failed: $error';
  }

  @override
  String composeErrInvalidMediaType(String type) {
    return 'ERR: invalid media type: $type';
  }

  @override
  String composeErrGeneric(String error) {
    return 'Error: $error';
  }

  @override
  String get settingsSearchHint => 'Search settings';

  @override
  String get settingsNothingFound => 'No setting found';

  @override
  String get settingsPrivacySection => 'Privacy and security';

  @override
  String get settingsLookSection => 'App';

  @override
  String get settingsAdvanced => 'Advanced';

  @override
  String get settingsAdvancedPageHint =>
      'Server, relays, network and diagnostics';

  @override
  String get settingsAccentName => 'Color';

  @override
  String get uiEmojiPickerHint => 'Size, columns and style';

  @override
  String get settingsSaved => 'Settings saved';

  @override
  String get settingsTitle => 'Settings';

  @override
  String get settingsCore => 'Core';

  @override
  String settingsCoreRunning(int handle) {
    return 'Running (handle=$handle)';
  }

  @override
  String get settingsCoreStopped => 'Stopped';

  @override
  String get savedTitle => 'Saved';

  @override
  String get savedHint => 'Available offline';

  @override
  String get savedEmptyTitle => 'No saved posts';

  @override
  String get savedEmptyHint => 'Tap the bookmark on a post to find it here.';

  @override
  String get savedRefresh => 'Refresh saved';

  @override
  String get settingsAccount => 'Account';

  @override
  String get settingsFollowSection => 'Follow / Unfollow';

  @override
  String get settingsActorUrlLabel => 'Actor URL (https://...)';

  @override
  String get settingsFollow => 'Follow';

  @override
  String get settingsUnfollow => 'Unfollow';

  @override
  String get settingsAdvancedDev => 'Advanced (dev)';

  @override
  String get settingsAdvancedDevHint => 'Start/Stop + migration status';

  @override
  String get profileEditTitle => 'Profile';

  @override
  String get profileEditAction => 'Edit profile';

  @override
  String get profileLoadMore => 'Load more';

  @override
  String get profileEditHint => 'Public profile, avatar, banner, fields';

  @override
  String get profileDisplayName => 'Display name';

  @override
  String get profileBio => 'Bio';

  @override
  String get profileFollowers => 'Followers';

  @override
  String get profileFollowing => 'Following';

  @override
  String get profileTabReplies => 'Replies';

  @override
  String get profileFollowed => 'Following';

  @override
  String get profileRequested => 'Requested';

  @override
  String get profileMessage => 'Message';

  @override
  String profileUnfollowTitle(String name) {
    return 'Stop following $name?';
  }

  @override
  String get profileCopyHandle => 'Copy address';

  @override
  String get profileHandleCopied => 'Address copied';

  @override
  String get profileDiscardTitle => 'Discard the changes?';

  @override
  String get profileDiscard => 'Discard';

  @override
  String get profileKeepEditing => 'Keep editing';

  @override
  String get profileFieldRemove => 'Remove field';

  @override
  String get profileChoosePhoto => 'Choose a photo';

  @override
  String get profileAvatar => 'Avatar';

  @override
  String get profileBanner => 'Banner';

  @override
  String get profileFilePathHint => 'File path (desktop)';

  @override
  String get profileUpload => 'Upload';

  @override
  String get profileSave => 'Save';

  @override
  String get profileSavedOk => 'Profile saved';

  @override
  String profileErrSave(String error) {
    return 'Save failed: $error';
  }

  @override
  String profileErrUpload(String error) {
    return 'Upload failed: $error';
  }

  @override
  String get profileErrCoreNotRunning => 'Core not running.';

  @override
  String get profileFieldsTitle => 'Profile fields';

  @override
  String get profileFieldAdd => 'Add field';

  @override
  String get profileFieldEdit => 'Edit field';

  @override
  String get profileFieldName => 'Name';

  @override
  String get profileFieldValue => 'Value';

  @override
  String get profileFieldNameEmpty => '(empty)';

  @override
  String get privacyTitle => 'Privacy';

  @override
  String get privacyHint => 'Who can follow you, reply to you and quote you';

  @override
  String get privacyLockedAccount => 'Locked account (manual follow approval)';

  @override
  String get privacyLockedAccountHint =>
      'When enabled, incoming follow requests require approval.';

  @override
  String get telemetrySectionTitle => 'Diagnostics';

  @override
  String get telemetryEnabled => 'Local diagnostics';

  @override
  String get telemetryEnabledHint =>
      'Save diagnostic errors and performance information on this device. Nothing is uploaded automatically; you can export the log manually.';

  @override
  String get telemetryMonitoringEnabled => 'Client monitoring (debug/staging)';

  @override
  String get telemetryMonitoringHint =>
      'Keep a local diagnostics log for troubleshooting.';

  @override
  String get telemetryOpen => 'Open diagnostics';

  @override
  String get telemetryTitle => 'Diagnostics';

  @override
  String get telemetryRefresh => 'Refresh';

  @override
  String get telemetryExport => 'Export';

  @override
  String get telemetryExportEmpty => 'No diagnostics to export';

  @override
  String get telemetryClear => 'Clear';

  @override
  String get telemetryEmpty => 'No diagnostics yet';

  @override
  String get securityTitle => 'Security';

  @override
  String get securityHint => 'Notifications, app lock and recovery key';

  @override
  String get securityInternalToken => 'Internal token';

  @override
  String get securityInternalTokenHint =>
      'Protects the link between the app and its internal engine';

  @override
  String get securityRegenerate => 'Regenerate';

  @override
  String get securityHintInternalEndpoints =>
      'Keep this token private. If exposed, others on your network could call internal endpoints.';

  @override
  String get moderationTitle => 'Moderation';

  @override
  String get moderationHintTitle =>
      'Blocked and muted accounts, muted words, blocked servers';

  @override
  String get networkingTitle => 'Networking';

  @override
  String get networkingHintTitle => 'Relay, P2P, and AP relays';

  @override
  String get networkingRelay => 'Relay public base URL';

  @override
  String get networkingRelayWs => 'Relay WebSocket';

  @override
  String get networkingBind => 'Local bind';

  @override
  String get networkingP2p => 'P2P';

  @override
  String get networkingRelaysTitle => 'Relay discovery';

  @override
  String networkingRelaysCount(int count) {
    return '$count relays known';
  }

  @override
  String get networkingRelaysEmpty => 'No relays yet';

  @override
  String get networkingRelayDirectoryTitle => 'Shared relay directory';

  @override
  String get networkingRelayDirectoryHint =>
      'Ranked by latency measured from this device. Refresh to probe again.';

  @override
  String get relayAdminTitle => 'Relay admin';

  @override
  String get relayAdminHint => 'Manage relay users and audit';

  @override
  String get relayAdminRelayWsLabel => 'Relay WS';

  @override
  String get relayAdminTokenLabel => 'Admin token';

  @override
  String get relayAdminTokenHint => 'Paste admin token';

  @override
  String get relayAdminTokenMissing => 'Add an admin token to use relay admin.';

  @override
  String get relayAdminUsers => 'Users';

  @override
  String get relayAdminAudit => 'Audit';

  @override
  String get relayAdminRegister => 'Register';

  @override
  String get relayAdminRegisterHint => 'username (e.g. alice)';

  @override
  String get relayAdminUsername => 'Username';

  @override
  String get relayAdminGenerateToken => 'Generate token';

  @override
  String get relayAdminRotate => 'Rotate token';

  @override
  String get relayAdminEnable => 'Enable';

  @override
  String get relayAdminDisable => 'Disable';

  @override
  String get relayAdminDelete => 'Delete';

  @override
  String get relayAdminAuditFailed => 'Failed';

  @override
  String get relayAdminUserEnabled => 'Enabled';

  @override
  String get relayAdminUserDisabled => 'Disabled';

  @override
  String get relayAdminUserSearchHint => 'Search users…';

  @override
  String relayAdminDeleteConfirm(String username) {
    return 'Delete user $username?';
  }

  @override
  String get relayAdminAuditExport => 'Export audit';

  @override
  String relayAdminAuditExported(String path) {
    return 'Audit exported: $path';
  }

  @override
  String get relayAdminAuditSearchHint => 'Search audit…';

  @override
  String get relayAdminAuditFailedOnly => 'Failed only';

  @override
  String get relayAdminAuditReverse => 'Reverse order';

  @override
  String relayAdminUsersCount(int count) {
    return 'Users: $count';
  }

  @override
  String relayAdminUsersDisabledCount(int count) {
    return 'Disabled: $count';
  }

  @override
  String get relayAdminAuditLast => 'Last audit';

  @override
  String get networkingRelaysError => 'Relay sync failed';

  @override
  String get networkingApRelays => 'ActivityPub relays';

  @override
  String get networkingApRelaysEmpty => 'No AP relays configured';

  @override
  String get networkingEditAccount => 'Edit account/networking';

  @override
  String get networkingHint => 'Some changes require restarting the core.';

  @override
  String get backupTitle => 'Backup';

  @override
  String get backupHint => 'Move your account to another device with a file';

  @override
  String get backupExportTitle => 'Export';

  @override
  String get backupExportSave => 'Save backup file';

  @override
  String get backupExportCopy => 'Copy backup JSON';

  @override
  String get backupExportOk => 'OK: copied to clipboard';

  @override
  String get backupExportSaved => 'OK: saved backup file';

  @override
  String get backupImportTitle => 'Import';

  @override
  String get backupImportHint => 'Paste a previously copied backup here.';

  @override
  String get backupImportApply => 'Import now';

  @override
  String get backupImportFile => 'Import from file';

  @override
  String get backupImportOk => 'OK: imported (core restarted)';

  @override
  String backupErr(String error) {
    return 'Backup error: $error';
  }

  @override
  String get statusRelay => 'Relay';

  @override
  String get statusP2p => 'P2P';

  @override
  String get statusMailbox => 'Mailbox';

  @override
  String get statusWebrtc => 'WebRTC';

  @override
  String get statusRelayRtt => 'R';

  @override
  String get statusP2pRtt => 'P';

  @override
  String get statusMailboxRtt => 'M';

  @override
  String get statusRelayTraffic => 'R ↑/↓';

  @override
  String get statusP2pTraffic => 'P ↑/↓';

  @override
  String get statusMailboxTraffic => 'M ↑/↓';

  @override
  String get statusWebrtcTraffic => 'W ↑/↓';

  @override
  String get statusCoreStoppedShort => 'core off';

  @override
  String get statusUnknownShort => '?';

  @override
  String get presenceChangeTooltip => 'Change status';

  @override
  String get suggestedTitle => 'Suggested accounts';

  @override
  String get suggestedHint =>
      'Active people across the Fediverse you might follow';

  @override
  String get trendingTitle => 'Discover';

  @override
  String get trendingHint => 'Trending hashtags across the Fediverse';

  @override
  String get presenceTitle => 'Status';

  @override
  String get presenceHint => 'Choose how you appear to others.';

  @override
  String get presenceOnline => 'Online';

  @override
  String get presenceBusy => 'Busy';

  @override
  String get presenceAfk => 'AFK';

  @override
  String get presenceOffline => 'Offline';

  @override
  String get statusConnectedShort => 'on';

  @override
  String get statusDisconnectedShort => 'off';

  @override
  String get statusNoPeersShort => '0/0';

  @override
  String get settingsOk => 'OK';

  @override
  String settingsErr(String error) {
    return 'Error: $error';
  }

  @override
  String get relaysTitle => 'Relays';

  @override
  String get relaysCurrent => 'Current relay';

  @override
  String get relaysOnlineUsers => 'Online users';

  @override
  String get relaysOnlinePeers => 'Online peers';

  @override
  String get relaysTotalUsers => 'Known users';

  @override
  String get relaysPeersSeen => 'Peers seen';

  @override
  String get relaysRelayCount => 'Relays in mesh';

  @override
  String get relaysViewRaw => 'View raw telemetry';

  @override
  String get relaysTelemetry => 'Telemetry';

  @override
  String get relaysKnown => 'Known relays';

  @override
  String relaysLastSeenLabel(String time) {
    return 'Last seen $time';
  }

  @override
  String relaysLastSeen(String ms) {
    return 'last_seen=$ms';
  }

  @override
  String get relaysPeersTitle => 'Known peers';

  @override
  String get relaysPeersSearchHint => 'Search peers';

  @override
  String get relaysPeersEmpty => 'No peers found';

  @override
  String relaysDevices(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count devices',
      one: '1 device',
    );
    return '$_temp0';
  }

  @override
  String get relaysRecommended => 'Recommended';

  @override
  String relaysLatency(int ms) {
    return 'Latency: $ms ms';
  }

  @override
  String get relaysCoverageTitle => 'Search coverage';

  @override
  String relaysCoverageUsers(int indexed, int total) {
    return '$indexed/$total users indexed';
  }

  @override
  String relaysCoverageLast(String ms) {
    return 'Last index: $ms';
  }

  @override
  String get onboardingTitle => 'Fedi3 setup';

  @override
  String get onboardingIntro =>
      'Create your local instance and connect it to a relay (for legacy compatibility).';

  @override
  String get onboardingUsername => 'Username';

  @override
  String get onboardingDomain => 'Domain (handle: user@domain)';

  @override
  String get onboardingRelayPublicUrl =>
      'Relay public URL (https://relay... or http://127.0.0.1:8787)';

  @override
  String get onboardingRelayWs => 'Relay WS (wss://... or ws://127.0.0.1:8787)';

  @override
  String get onboardingRelayToken => 'Relay token';

  @override
  String get onboardingBind => 'Local bind (host:port)';

  @override
  String get onboardingEnableP2p => 'Enable P2P';

  @override
  String get onboardingSave => 'Save & open app';

  @override
  String get onboardingRelayTokenTooShort =>
      'Relay token too short (min 16 characters).';

  @override
  String get editAccountTitle => 'Edit account';

  @override
  String get editAccountSave => 'Save';

  @override
  String get editAccountCoreRunningWarning =>
      'Core is running: it will be stopped automatically before saving to avoid inconsistencies.';

  @override
  String get editAccountRelayPublicUrl =>
      'Relay public URL (https://relay.example.com)';

  @override
  String get editAccountRelayWs => 'Relay WS (wss://relay.example.com)';

  @override
  String get devCoreTitle => 'Dev core controls';

  @override
  String get devCoreConfigSaved => 'Config (saved)';

  @override
  String get devCoreStart => 'Start';

  @override
  String get devCoreStop => 'Stop';

  @override
  String get devCoreFetchMigration => 'Fetch migration status';

  @override
  String devCoreVersion(String version) {
    return 'Core version: $version';
  }

  @override
  String devCoreNotLoaded(String error) {
    return 'Core not loaded: $error';
  }

  @override
  String get notificationsTitle => 'Notifications';

  @override
  String get notificationsEmpty => 'No notifications';

  @override
  String get notificationsToday => 'Today';

  @override
  String get notificationsYesterday => 'Yesterday';

  @override
  String get notificationsThisWeek => 'This week';

  @override
  String get notificationsEarlier => 'Earlier';

  @override
  String get notificationsCoreNotRunning => 'Core not running.';

  @override
  String get notificationsGeneric => 'Notification';

  @override
  String get notificationsFollow => 'New follower';

  @override
  String get notificationsFollowAccepted => 'Follow accepted';

  @override
  String get notificationsFollowRejected => 'Follow rejected';

  @override
  String get notificationsLike => 'Liked your post';

  @override
  String get notificationsReact => 'Reacted to your post';

  @override
  String get notificationsBoost => 'Boosted your post';

  @override
  String get notificationsMentionOrReply => 'Mention / reply';

  @override
  String get notificationsPostNoText => 'Post without text';

  @override
  String get notificationsPostUnavailable => 'This post is no longer available';

  @override
  String get uiSettingsTitle => 'Appearance & language';

  @override
  String get uiSettingsHint => 'Theme, language, density, font size';

  @override
  String get uiLanguage => 'Language';

  @override
  String get uiLanguageSystem => 'System default';

  @override
  String get uiTheme => 'Theme';

  @override
  String get uiThemeSystem => 'System';

  @override
  String get uiThemeLight => 'Light';

  @override
  String get uiThemeDark => 'Dark';

  @override
  String get uiDensity => 'Density';

  @override
  String get uiDensityNormal => 'Normal';

  @override
  String get uiDensityCompact => 'Compact';

  @override
  String get uiAccent => 'Accent color';

  @override
  String get uiFontSize => 'Font size';

  @override
  String get uiFontSizeHint => 'Affects the whole app';

  @override
  String get gifSettingsTitle => 'GIFs';

  @override
  String get gifSettingsHint => 'Giphy API key';

  @override
  String get gifProviderLabel => 'Provider';

  @override
  String get gifProviderHint => 'Use your own API key to enable GIF search.';

  @override
  String get gifProviderTenor => 'Tenor';

  @override
  String get gifProviderGiphy => 'Giphy';

  @override
  String get gifApiKeyLabel => 'API key';

  @override
  String get gifApiKeyHint => 'Paste your Giphy API key';

  @override
  String get gifSettingsDefaultHint =>
      'You can use the default Giphy key for now.';

  @override
  String get gifSettingsUseDefault => 'Use default key';

  @override
  String get composeContentWarningTitle => 'Content warning';

  @override
  String get composeContentWarningHint => 'Hide content behind a warning';

  @override
  String get composeContentWarningTextLabel => 'Warning text';

  @override
  String get composeSensitiveMediaTitle => 'Sensitive media';

  @override
  String get composeSensitiveMediaHint => 'Mark media as sensitive';

  @override
  String get composeEmojiButton => 'Emoji';

  @override
  String get composeMfmCheatsheet => 'MFM cheatsheet';

  @override
  String get composerBlockStyle => 'Block style';

  @override
  String get composerParagraph => 'Paragraph';

  @override
  String get composerH1 => 'Heading 1';

  @override
  String get composerH2 => 'Heading 2';

  @override
  String get composerH3 => 'Heading 3';

  @override
  String get composerQuote => 'Quote';

  @override
  String get composerFont => 'Font';

  @override
  String get composerSans => 'Sans serif';

  @override
  String get composerSerif => 'Serif';

  @override
  String get composerMono => 'Monospace';

  @override
  String get composerSize => 'Size';

  @override
  String get composerSizeS => 'Small';

  @override
  String get composerSizeL => 'Large';

  @override
  String get composerSizeXL => 'Extra large';

  @override
  String get composerAlignLeft => 'Align left';

  @override
  String get composerAlignCenter => 'Center';

  @override
  String get composerAlignRight => 'Align right';

  @override
  String get composerUndo => 'Undo';

  @override
  String get composerRedo => 'Redo';

  @override
  String get composerEdit => 'Edit';

  @override
  String get composerPreview => 'Preview';

  @override
  String get composerBold => 'Bold';

  @override
  String get composerItalic => 'Italic';

  @override
  String get composerStrike => 'Strikethrough';

  @override
  String get composerCode => 'Code';

  @override
  String get composerLink => 'Link';

  @override
  String get composerBulletList => 'Bullet list';

  @override
  String get composerNumberedList => 'Numbered list';

  @override
  String get composerDivider => 'Divider';

  @override
  String get composerEmoji => 'Emoji';

  @override
  String composerStats(int words, int chars, int minutes) {
    return '$words words · $chars characters · $minutes min read';
  }

  @override
  String get composerPreviewMode => 'Live preview';

  @override
  String get composerPreviewEmpty => 'Type something to see the preview.';

  @override
  String get composerInsertLink => 'Insert link';

  @override
  String get composerLinkUrl => 'URL';

  @override
  String get composerInsert => 'Insert';

  @override
  String get composeMfmCheatsheetTitle => 'MFM cheatsheet';

  @override
  String get composeMfmCheatsheetBody =>
      '**bold** -> bold\n*italic* -> italic\n~~strike~~ -> strike\n`code` -> inline code\n#tag -> hashtag\n:emoji: -> custom emoji\nLine breaks: new line';

  @override
  String get close => 'Close';

  @override
  String get trayShow => 'Open Fedi3';

  @override
  String get trayQuit => 'Quit Fedi3';

  @override
  String get trayTooltip => 'Fedi3 keeps running in the background';

  @override
  String trayUnread(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Fedi3: $count unread notifications',
      one: 'Fedi3: 1 unread notification',
    );
    return '$_temp0';
  }

  @override
  String get composeVisibilityTitle => 'Visibility';

  @override
  String get composeVisibilityHint => 'Who can see this post';

  @override
  String get composeVisibilityPublic => 'Public';

  @override
  String get composeVisibilityHome => 'Home';

  @override
  String get composeVisibilityFollowers => 'Followers only';

  @override
  String get composeVisibilityDirect => 'Direct';

  @override
  String get composeVisibilityPublicHint =>
      'Anyone, also in the public timelines';

  @override
  String get composeVisibilityHomeHint =>
      'Anyone, but not in the public timelines';

  @override
  String get composeVisibilityFollowersHint => 'Only the people who follow you';

  @override
  String get composeVisibilityDirectOnly => 'Only the person you name';

  @override
  String get composeVisibilityPrivate => 'Private, encrypted';

  @override
  String get composeVisibilityFriendsHint =>
      'Only the friends you chose. Encrypted, it cannot be shared';

  @override
  String get composeVisibilityCommunityHint =>
      'Only the members of this community. Encrypted';

  @override
  String get privateTitle => 'Private';

  @override
  String get privateTooltip => 'Private: friends and communities';

  @override
  String get privateFriends => 'Friends';

  @override
  String get privateCommunities => 'Communities';

  @override
  String get privateCommunity => 'Community';

  @override
  String get privateWrite => 'Write';

  @override
  String get privateWriteFriends => 'Write to friends';

  @override
  String get privateDelete => 'Delete';

  @override
  String get privateDeleteTitle => 'Delete the post?';

  @override
  String get privateDeleteHint =>
      'It also goes away for those who received it.';

  @override
  String get privateAnswerHint => 'Write an answer';

  @override
  String get privateAnswerAuthorOnly => 'Only the author reads your answer';

  @override
  String get privateAnswerAllFriends => 'All your friends read it';

  @override
  String get privateAnswerCommunity => 'The members of the community read it';

  @override
  String privateAnswerOnlyTo(String name) {
    return 'Answer for $name only';
  }

  @override
  String get privateFriendsTitle => 'Your friends';

  @override
  String privateFriendsCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count friends',
      one: '1 friend',
      zero: 'No friends chosen',
    );
    return '$_temp0';
  }

  @override
  String get privateFriendsHeaderHint =>
      'Choose who reads the posts for friends';

  @override
  String get privateFriendsExplain =>
      'Posts \"for friends\" reach, encrypted, only the people in this list. Nobody sees the list, not even them, and nobody is told when you change it.';

  @override
  String get privateFriendsEmpty => 'Add somebody who follows you to start.';

  @override
  String get privateFriendsAdd => 'Add friends';

  @override
  String get privateFriendsRemove => 'Remove from friends';

  @override
  String privateFriendsUnreachable(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts not added: they cannot read encrypted posts',
      one: '1 account not added: it cannot read encrypted posts',
    );
    return '$_temp0';
  }

  @override
  String get privateFriendsNoPosts => 'No posts for friends yet';

  @override
  String get privateFriendsNoPostsHint =>
      'Here are the posts you write for your friends and those of the people who chose you as a friend.';

  @override
  String get privateFriendOf => 'They chose you as a friend';

  @override
  String get privateFriendOfHint =>
      'You receive their posts for friends. If you leave you no longer do.';

  @override
  String get privateFriendOfLeave => 'Leave';

  @override
  String get privatePickSearch => 'Search among your followers';

  @override
  String get privatePickHint =>
      'You can choose who follows you and uses Fedi3: only they can read encrypted posts.';

  @override
  String get privatePickEmpty => 'Nobody to add';

  @override
  String get privatePickEmptyHint =>
      'The people who follow you and use Fedi3 appear here.';

  @override
  String get privateCommunitiesEmpty => 'No communities';

  @override
  String get privateCommunitiesEmptyHint =>
      'A community is a private, encrypted space: only its members read and write the posts.';

  @override
  String get privateCommunityNew => 'New community';

  @override
  String get privateCommunityNewHint =>
      'Name the community, then choose who to invite.';

  @override
  String get privateCommunityName => 'Community name';

  @override
  String get privateCommunityCreate => 'Create';

  @override
  String get privateCommunityInvite => 'Invite people';

  @override
  String privateCommunityMembers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count members',
      one: '1 member',
    );
    return '$_temp0';
  }

  @override
  String get privateCommunityOwner => 'Created the community';

  @override
  String get privateCommunityRemove => 'Remove from the community';

  @override
  String get privateCommunityRename => 'Rename';

  @override
  String get privateCommunityLeave => 'Leave the community';

  @override
  String get privateCommunityLeaveHint =>
      'You will no longer receive its posts, and the ones you have will go away from this account.';

  @override
  String get privateCommunityDelete => 'Delete the community';

  @override
  String get privateCommunityDeleteHint =>
      'The community and its posts go away for all members.';

  @override
  String get privateCommunityNoPosts => 'No posts yet';

  @override
  String get privateCommunityNoPostsHint =>
      'Write the first one: only the members will read it.';

  @override
  String get composeFormat => 'Text formatting';

  @override
  String get composeMoveUp => 'Move up';

  @override
  String get composeMoveDown => 'Move down';

  @override
  String get composeRemoveMedia => 'Remove attachment';

  @override
  String get composeVisibilityDirectLabel => 'Direct recipient';

  @override
  String get composeVisibilityDirectHint => '@user@host or actor URL';

  @override
  String get composeVisibilityDirectMissing => 'Direct recipient is required';

  @override
  String get composeExpand => 'Write a post';

  @override
  String get composeExpandTitle => 'Composer';

  @override
  String get uiEmojiPaletteTitle => 'Emoji palette';

  @override
  String get uiEmojiPaletteHint => 'Edit quick emojis';

  @override
  String get emojiPaletteAddLabel => 'Add emoji';

  @override
  String get emojiPaletteAddHint => '😀 or :shortcode:';

  @override
  String get emojiPaletteAddButton => 'Add';

  @override
  String get emojiPaletteEmpty => 'No emojis yet.';

  @override
  String get emojiPickerTitle => 'Emoji';

  @override
  String get emojiPickerClose => 'Close';

  @override
  String get emojiPickerSearchLabel => 'Search';

  @override
  String get emojiPickerSearchHint => 'Emoji or :shortcode:';

  @override
  String get emojiPickerPalette => 'Palette';

  @override
  String get emojiPickerRecent => 'Recent';

  @override
  String get emojiPickerCommon => 'Common';

  @override
  String get emojiPickerCustom => 'Custom emojis';

  @override
  String get reactionPickerTitle => 'Reactions';

  @override
  String get reactionPickerClose => 'Close';

  @override
  String get reactionPickerSearchLabel => 'Search or custom';

  @override
  String get reactionPickerSearchHint => 'Emoji or :shortcode:';

  @override
  String get reactionPickerRecent => 'Recent';

  @override
  String get reactionPickerCommon => 'Common';

  @override
  String get reactionPickerNoteEmojis => 'This note emojis';

  @override
  String get reactionPickerGlobalEmojis => 'Global custom emojis';

  @override
  String get uiEmojiPickerTitle => 'Emoji picker';

  @override
  String get uiEmojiPickerSizeLabel => 'Size';

  @override
  String get uiEmojiPickerColumnsLabel => 'Columns';

  @override
  String get uiEmojiPickerStyleLabel => 'Custom emoji style';

  @override
  String get uiEmojiPickerStyleImage => 'Image';

  @override
  String get uiEmojiPickerStyleText => 'Text';

  @override
  String get uiEmojiPickerPresetLabel => 'Preset';

  @override
  String get uiEmojiPickerPresetCompact => 'Compact';

  @override
  String get uiEmojiPickerPresetComfort => 'Comfort';

  @override
  String get uiEmojiPickerPresetLarge => 'Large';

  @override
  String get uiEmojiPickerPreviewLabel => 'Preview';

  @override
  String get p2pRelayReserveLabel =>
      'P2P relay reserve (multiaddr, one per line)';

  @override
  String get postDeliveryModeLabel => 'Post delivery mode';

  @override
  String get postDeliveryP2pRelay => 'P2P + Relay (fallback after 5s)';

  @override
  String get postDeliveryP2pOnly => 'P2P only (never relay)';

  @override
  String get webrtcSectionTitle => 'WebRTC (ICE/TURN)';

  @override
  String get webrtcSectionHint => 'Use TURN/STUN as P2P fallback (recommended)';

  @override
  String get webrtcAutofill => 'Auto-fill ICE from relay';

  @override
  String get conferenceBadge =>
      'Media routed by the host · not end-to-end encrypted';

  @override
  String get conferenceSectionTitle => 'Scalable conferences (SFU)';

  @override
  String get conferenceSectionHint =>
      'Group calls route media through the host instead of a full mesh: lower upload, but media is not end-to-end encrypted';

  @override
  String get webrtcIceUrlsLabel => 'WebRTC ICE URLs (one per line)';

  @override
  String get webrtcIceUsernameLabel => 'WebRTC ICE username';

  @override
  String get webrtcIceCredentialLabel => 'WebRTC ICE credential';

  @override
  String get fileTypeJson => 'JSON';

  @override
  String get notificationsMarkAllRead => 'Mark all read';

  @override
  String get notificationsFilterAll => 'All';

  @override
  String get notificationsFilterMentions => 'Mentions';

  @override
  String get notificationsFilterReactions => 'Reactions';

  @override
  String get notificationsFilterFollows => 'Follows';

  @override
  String get notificationsFilterBoosts => 'Boosts';

  @override
  String get notificationsFilterLikes => 'Likes';

  @override
  String get notificationsFollowedBack => 'Followed back';

  @override
  String get notificationsFollowBack => 'Follow back';

  @override
  String notificationsFollowBackFailed(String error) {
    return 'Follow back failed: $error';
  }

  @override
  String get notificationsReply => 'Reply';

  @override
  String get timelineFiltersTooltip => 'Filters';

  @override
  String get timelineFiltersTitle => 'Filters';

  @override
  String get timelineFilterMedia => 'Media';

  @override
  String get timelineFilterReply => 'Reply';

  @override
  String get timelineFilterBoost => 'Boost';

  @override
  String get timelineFilterMention => 'Mentions of you';

  @override
  String get mediaDownload => 'Download';

  @override
  String get mediaShare => 'Share';

  @override
  String get uiAutoplayTitle => 'Play videos by themselves';

  @override
  String get uiAutoplayHint => 'In the feed, without sound and only on Wi-Fi';

  @override
  String get mediaAutoplayOn => 'Autoplay on';

  @override
  String get mediaAutoplayOff => 'Autoplay off';

  @override
  String get mediaMuted => 'Muted';

  @override
  String get mediaSoundOn => 'Sound on';

  @override
  String get mediaOpenInBrowser => 'Open in browser';

  @override
  String get mediaCannotPlay => 'This file cannot be played here.';

  @override
  String get mediaOnlyOnSite => 'This video can only be watched on its site.';

  @override
  String get mediaDownloaded => 'Downloaded';

  @override
  String mediaDownloadFailed(String error) {
    return 'Download failed: $error';
  }

  @override
  String get noteThreadMuted => 'Thread muted';

  @override
  String get noteUnmute => 'Unmute';

  @override
  String get activityNotificationTitle => 'New activity';

  @override
  String get activityNotificationBody => 'You have new activity on Fedi3.';

  @override
  String get noteMoreActions => 'More actions';

  @override
  String get noteBookmark => 'Bookmark';

  @override
  String get noteUnbookmark => 'Remove bookmark';

  @override
  String get notePin => 'Pin';

  @override
  String get noteUnpin => 'Unpin';

  @override
  String get noteMute => 'Mute thread';

  @override
  String get noteCopyLink => 'Copy link';

  @override
  String get noteLinkCopied => 'Link copied';

  @override
  String get semanticsAvatar => 'Avatar';

  @override
  String get semanticsMedia => 'Media attachment';

  @override
  String get onboardingErrUsername =>
      'Username must be 1-64 characters: letters, digits or underscore.';

  @override
  String get onboardingErrDomain => 'Enter a valid domain (e.g. example.com).';

  @override
  String get onboardingErrPublicUrl =>
      'Public URL must be an absolute http(s) URL.';

  @override
  String get onboardingErrRelayWs =>
      'Relay WebSocket URL must start with ws:// or wss://.';

  @override
  String get onboardingErrBind =>
      'Bind address must be host:port (e.g. 127.0.0.1:8788).';

  @override
  String get settingsFollowRequests => 'Follow requests';

  @override
  String get settingsFollowRequestsHint =>
      'Approve or reject people who want to follow this locked account.';

  @override
  String get followRequestsTitle => 'Follow requests';

  @override
  String get followRequestsEmpty => 'No pending requests.';

  @override
  String get followRequestsApprove => 'Approve';

  @override
  String get followRequestsReject => 'Reject';

  @override
  String followRequestsApproved(String handle) {
    return 'Approved $handle';
  }

  @override
  String followRequestsRejected(String handle) {
    return 'Rejected $handle';
  }

  @override
  String followRequestsLoadFailed(String error) {
    return 'Could not load follow requests: $error';
  }

  @override
  String get followRequestsCoreStopped =>
      'Start the core to see follow requests.';

  @override
  String get networkingDiscoveryTitle => 'Peer discovery';

  @override
  String get networkingPublicDiscovery =>
      'Use the public IPFS network for discovery';

  @override
  String get networkingPublicDiscoveryHint =>
      'Additional bootstrap and peer discovery. Fedi3 messages are not stored in IPFS.';

  @override
  String get networkingPeerExchange =>
      'Remember peers and exchange signed contacts';

  @override
  String get networkingPeerExchangeHint =>
      'Reconnect known peers and help the Fedi3 network grow. Public contact announcements expose network addresses.';

  @override
  String get networkingBootstrapLabel => 'Independent Fedi3 bootstrap nodes';

  @override
  String get networkingBootstrapHint =>
      'One libp2p multiaddress per line. Changes restart the local core.';

  @override
  String get profileImagesTitle => 'Profile images';

  @override
  String get profileImageDropHint =>
      'Drop an image here or click to choose one';

  @override
  String get profilePasteImage => 'Paste image';

  @override
  String get profileRemoveImage => 'Remove image';

  @override
  String get profileDetailsTitle => 'Profile details';

  @override
  String get backupScopeWarning =>
      'The file opens your account on another device: it holds your settings and the keys of your account, encrypted with a passphrase. Whoever has both the file and the passphrase can use your account, so keep them apart. Messages and media are not included: they arrive from your other devices.';

  @override
  String get backupPassphrase => 'Passphrase (at least 12 characters)';

  @override
  String get configRecoveryTitle => 'Configuration unavailable';

  @override
  String get credentialsUnavailableHint =>
      'The credential store of the system does not answer. Close and reopen Fedi3, then press Retry. Your existing configuration is preserved.';

  @override
  String get keyringUnavailableHint =>
      'Unlock your system keyring, then Retry. Linux requires libsecret and an active Secret Service (GNOME Keyring or KWallet). Your existing configuration is preserved.';

  @override
  String get corruptConfigHint =>
      'The configuration and its backup could not be read. Restore a valid copy of the file, then Retry. Existing data is preserved.';

  @override
  String get clientUpdatesTitle => 'Client updates';

  @override
  String get clientUpdatesHint =>
      'Check official releases. Downloads are verified before installation.';

  @override
  String get clientUpdatesCheck => 'Check for updates';

  @override
  String clientUpdatesAvailable(String version) {
    return 'Version $version is available';
  }

  @override
  String clientUpdatesVersion(String version) {
    return 'Installed version: $version';
  }

  @override
  String get clientUpdatesCurrent => 'No newer stable release is available.';

  @override
  String get clientUpdatesRelease => 'View release';

  @override
  String get clientUpdatesDownload => 'Download verified update';

  @override
  String get clientUpdatesVerified => 'Download complete. SHA256 verified.';

  @override
  String get clientUpdatesManual =>
      'Close Fedi3 before replacing the installed application with the new package. Keep your profile data. On mobile, use your installation source or store.';

  @override
  String get clientUpdatesInstall => 'Install AppImage update';

  @override
  String get clientUpdatesFolder => 'Open download folder';

  @override
  String get clientUpdatesRestart =>
      'Update installed. Close and reopen Fedi3 to use it. The previous AppImage is saved with the .previous suffix.';

  @override
  String get chatGroupCreated => 'Group created';

  @override
  String get chatGroupRenamed => 'Group renamed';

  @override
  String get chatMemberAdded => 'Member added';

  @override
  String get chatMemberRemoved => 'Member removed';

  @override
  String get chatMemberLeft => 'Member left';

  @override
  String get chatThreadDeleted => 'Chat deleted';

  @override
  String chatSendFailed(String error) {
    return 'Could not send: $error';
  }

  @override
  String get retry => 'Retry';

  @override
  String get audioSettingsTitle => 'Audio';

  @override
  String get audioSettingsHint =>
      'Choose the microphone and audio output used by calls on this PC, then test them.';

  @override
  String get audioInputTitle => 'Microphone';

  @override
  String get audioInputHint => 'Audio source for calls.';

  @override
  String get audioOutputTitle => 'Audio output';

  @override
  String get audioOutputHint => 'Headphones or speakers for calls.';

  @override
  String get audioSystemDefault => 'System default';

  @override
  String get audioDeviceMissing =>
      'Device unavailable (the default will be used)';

  @override
  String get audioNoDevices => 'No devices detected.';

  @override
  String get audioRefresh => 'Refresh list';

  @override
  String get audioTestMic => 'Test microphone';

  @override
  String get audioStopTest => 'Stop';

  @override
  String get audioTestMicHint =>
      'Records 5 seconds with the chosen microphone and plays it back on the chosen output.';

  @override
  String get audioDefaultMicHint =>
      'The recorder cannot reach the chosen device: using the default.';

  @override
  String get audioTestOutput => 'Play test tone';

  @override
  String get audioTestOutputHint =>
      'Plays a sound on the chosen output without changing the system audio.';

  @override
  String get audioAppliedHint =>
      'Changes apply to the next calls. When a device is unavailable, the call uses the default.';

  @override
  String get audioScreenShareHint =>
      'During screen sharing, system audio is captured from the default output. If no call output is chosen, the app moves the call to another device so the other side does not hear its own voice.';

  @override
  String get callSwitchCamera => 'Switch camera';

  @override
  String get callSwitchCameraFailed => 'Could not switch the camera.';

  @override
  String get onboardingLoginWithQr => 'Log in with QR';

  @override
  String get pairingTitle => 'Link another device';

  @override
  String get pairingIntro =>
      'On the other device open Log in → Log in with QR. A phone scans this code; for a computer, scan the code it shows. Do not create another account.';

  @override
  String get pairingRegenerate => 'New code';

  @override
  String get pairingWaiting =>
      'QR ready. Scan it with the device you want to link.';

  @override
  String get pairingPreparing => 'Preparing the QR code…';

  @override
  String get pairingLoginFirst => 'Log in on this device first.';

  @override
  String get pairingExpired => 'The pairing code expired. Generate a new one.';

  @override
  String get pairingInvalidUrl =>
      'This account has no relay configured, so QR login is unavailable.';

  @override
  String pairingError(String error) {
    return 'Could not prepare the QR code: $error';
  }

  @override
  String get syncTitle => 'Copying your account';

  @override
  String get syncIntro =>
      'Your profile, chats and notifications are coming to this device. Fedi3 opens by itself when everything is here.';

  @override
  String get syncStepAccount => 'Profile, contacts and notifications';

  @override
  String get syncStepChat => 'Chats and watched stories';

  @override
  String get syncStepHistory => 'Older chats from your other devices';

  @override
  String syncSecondsLeft(int count) {
    return 'About $count seconds left';
  }

  @override
  String syncMinutesLeft(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'About $count minutes left',
      one: 'About 1 minute left',
    );
    return '$_temp0';
  }

  @override
  String get syncRelayUnreachable =>
      'The relay is not answering. Trying again by itself.';

  @override
  String get syncOpenNow => 'Open Fedi3 now';

  @override
  String get syncOpenNowHint =>
      'The rest arrives while you use it, without alerts for what is old.';

  @override
  String get linkDeviceTitle => 'Log in with QR';

  @override
  String get linkDeviceIntro =>
      'Scan the QR code shown by the device that is already logged in to this account.';

  @override
  String get linkDeviceExpired =>
      'This code expired. Ask the logged-in device for a new one.';

  @override
  String get linkDeviceInvalidCode => 'This is not a Fedi3 pairing code.';

  @override
  String linkDeviceError(String error) {
    return 'Could not log in: $error';
  }

  @override
  String get loginOtherIdentity =>
      'This device already holds the data of another identity with the same username, for example from an old installation. Nothing was changed. You can set that data aside and try again: it is only renamed, never deleted.';

  @override
  String get loginSetAsideRetry => 'Set the old data aside and try again';

  @override
  String get settingsLinkDevice => 'Link a new device';

  @override
  String get settingsLinkDeviceHint =>
      'Add this account to another phone or computer.';

  @override
  String get networkingDeviceSync => 'Sync activity across devices';

  @override
  String get networkingDeviceSyncHint =>
      'Replicate chats, receipts and call signalling to every linked client of this account.';

  @override
  String get pairingAuthenticationRejected =>
      'The relay rejected this device’s account token. This screen creates a QR; to scan the QR shown on your PC, use Login → Log in with QR on the phone. Keep existing account data and use a device that is already connected to generate the code.';

  @override
  String get statsTitle => 'Stats for nerds';

  @override
  String get statsCodec => 'Codec';

  @override
  String get statsResolution => 'Resolution';

  @override
  String get statsFps => 'Frame rate';

  @override
  String get statsBitrate => 'Bitrate';

  @override
  String get statsBuffer => 'Buffer';

  @override
  String get statsLatency => 'Latency';

  @override
  String get statsJitter => 'Jitter';

  @override
  String get statsLoss => 'Packet loss';

  @override
  String get statsRoute => 'Route';

  @override
  String get statsRouteDirect => 'Direct P2P';

  @override
  String get statsRouteNat => 'P2P through NAT';

  @override
  String get statsRouteRelay => 'TURN relay';

  @override
  String get statsPeers => 'Peers';

  @override
  String get statsWaiting => 'Waiting for data…';

  @override
  String get liveNoViewers => 'Nobody is watching yet.';

  @override
  String get liveChatHint => 'Add a comment…';

  @override
  String liveViewersTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count viewers',
      one: '1 viewer',
    );
    return '$_temp0';
  }

  @override
  String get liveGoLive => 'Go live';

  @override
  String get liveBadge => 'LIVE';

  @override
  String get liveYourLive => 'Your live';

  @override
  String get liveOwnThisDevice =>
      'You\'re live from this device. Open Fedi3 on another device to watch it.';

  @override
  String callOnOtherDevice(String title) {
    return 'On a call on another device: $title';
  }

  @override
  String get liveTitleHint => 'Add a title (optional)';

  @override
  String get liveFollowersOnly => 'Only my followers can watch';

  @override
  String get liveStart => 'Start live';

  @override
  String get liveEnd => 'End';

  @override
  String get liveEndConfirm => 'End the live for everyone?';

  @override
  String get liveJoined => 'joined';

  @override
  String get liveConnecting => 'Connecting…';

  @override
  String get liveFull => 'This live is full.';

  @override
  String get liveForbidden => 'Only followers can watch this live.';

  @override
  String get liveHostLost => 'The connection with the broadcaster was lost.';

  @override
  String get liveCameraError => 'Camera or microphone not available.';

  @override
  String get liveSwitchCamera => 'Switch camera';

  @override
  String get liveSourceCamera => 'Camera';

  @override
  String get liveSourceScreen => 'Screen + camera';

  @override
  String get liveScreenError => 'Screen capture is not available.';

  @override
  String get livePipShowHide => 'Show or hide the camera';

  @override
  String get livePipRound => 'Round camera';

  @override
  String get livePipSquare => 'Square camera';

  @override
  String get livePipHint => 'Drag the camera anywhere';

  @override
  String liveStartFailed(String error) {
    return 'Could not start the live: $error';
  }

  @override
  String liveIsLive(String name) {
    return '$name is live';
  }

  @override
  String get liveSend => 'Send';

  @override
  String liveWatchFailed(String error) {
    return 'Could not open the live: $error';
  }

  @override
  String get navReels => 'Reels';

  @override
  String get reelsTitle => 'Reels';

  @override
  String get reelsEmpty => 'No reels yet';

  @override
  String get reelsEmptyHint =>
      'Reels from the people you follow and from the network show up here.';

  @override
  String get reelsCreate => 'Create a reel';

  @override
  String get reelsLike => 'Like';

  @override
  String get reelsComments => 'Comments';

  @override
  String get commentsEmpty => 'No comments yet';

  @override
  String get commentsHint => 'Add a comment…';

  @override
  String get reelsPosition => 'Position in the video';

  @override
  String get reelsShare => 'Share';

  @override
  String get reelsMore => 'More';

  @override
  String get reelsMute => 'Mute';

  @override
  String get reelsUnmute => 'Unmute';

  @override
  String get reelsFollow => 'Follow';

  @override
  String get reelsCopyLink => 'Copy link';

  @override
  String get reelsViewProfile => 'View profile';

  @override
  String get reelsShowSensitive => 'Show';

  @override
  String get createTitle => 'Create';

  @override
  String get createPost => 'Post';

  @override
  String get createPostHint => 'Text, photos and videos in the feed';

  @override
  String get createStory => 'Story';

  @override
  String get createStoryHint => 'Visible for 24 hours';

  @override
  String get createReel => 'Reel';

  @override
  String get createReelHint => 'Vertical video for the Reels feed';

  @override
  String get createLive => 'Live';

  @override
  String get createLiveHint => 'Broadcast now to your followers';

  @override
  String get createMobileOnly =>
      'Stories and reels are published from the phone app.';

  @override
  String get storyReplyHint => 'Send a message…';

  @override
  String get storyReplySent => 'Message sent';

  @override
  String get storyLike => 'Like';

  @override
  String storySeenBy(int count, String views) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Seen by $views',
      zero: 'No views yet',
    );
    return '$_temp0';
  }

  @override
  String get storyViewers => 'Viewers';

  @override
  String get storyViewersHint =>
      'The people who watch your story appear here. Only you can see them.';

  @override
  String get storyMessageViewer => 'Send a message';

  @override
  String reelsViews(int count, String views) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$views views',
      one: '1 view',
    );
    return '$_temp0';
  }

  @override
  String get liveReplayBadge => 'REPLAY';

  @override
  String get liveEndedTitle => 'Your live has ended';

  @override
  String get liveReplayShare => 'Share to story';

  @override
  String get liveReplayDiscard => 'Discard';

  @override
  String get liveReplayDone => 'Done';

  @override
  String get liveReplaySaved => 'The live is in your story';

  @override
  String get liveReplayNoRecording => 'This device could not record the live.';

  @override
  String storyReplyTo(String name) {
    return 'Reply to $name…';
  }

  @override
  String liveReplayInfo(int minutes, int megabytes) {
    return '$minutes min · $megabytes MB, with comments and reactions. It stays in your story for 24 hours.';
  }

  @override
  String liveReplayUploading(int done, int total) {
    return 'Saving to your story… $done/$total';
  }

  @override
  String liveReplayFailed(String error) {
    return 'Could not save the live: $error';
  }

  @override
  String liveReplayLimit(int minutes) {
    return 'Only the first $minutes minutes are kept.';
  }

  @override
  String liveReplayPart(int part, int parts) {
    return 'Live replay · part $part of $parts';
  }

  @override
  String get undo => 'Undo';

  @override
  String accountMute(String name) {
    return 'Mute $name';
  }

  @override
  String accountUnmute(String name) {
    return 'Unmute $name';
  }

  @override
  String accountBlock(String name) {
    return 'Block $name';
  }

  @override
  String accountUnblock(String name) {
    return 'Unblock $name';
  }

  @override
  String get accountReport => 'Report';

  @override
  String accountMutedDone(String name) {
    return '$name is muted. You will no longer see their posts.';
  }

  @override
  String accountUnmutedDone(String name) {
    return '$name is no longer muted.';
  }

  @override
  String accountBlockedDone(String name) {
    return '$name is blocked.';
  }

  @override
  String accountUnblockedDone(String name) {
    return '$name is no longer blocked.';
  }

  @override
  String accountBlockConfirm(String name) {
    return 'Block $name?';
  }

  @override
  String get accountBlockHint =>
      'They will not be able to follow you, write to you or call you, and you will not see their posts. If you follow each other, that ends. They are not told.';

  @override
  String get accountBlockAction => 'Block';

  @override
  String get accountUnblockAction => 'Unblock';

  @override
  String get accountUnmuteAction => 'Unmute';

  @override
  String get accountBlockedNotice => 'You blocked this account.';

  @override
  String get accountMutedNotice =>
      'You muted this account. Its posts are hidden from your feeds.';

  @override
  String reportTitle(String name) {
    return 'Report $name';
  }

  @override
  String get reportHint =>
      'The report goes to the administrators. The reported person is not told by the app.';

  @override
  String get reportReasonSpam => 'Spam or scam';

  @override
  String get reportReasonHarassment => 'Harassment or hate';

  @override
  String get reportReasonViolence => 'Violence or threats';

  @override
  String get reportReasonNudity => 'Nudity or sexual content';

  @override
  String get reportReasonFalse => 'False information or impersonation';

  @override
  String get reportReasonOther => 'Something else';

  @override
  String get reportDetailsHint => 'Add details (optional)';

  @override
  String get reportAlsoBlock => 'Also block this account';

  @override
  String get reportSend => 'Send report';

  @override
  String get reportSent => 'Report sent. Thank you.';

  @override
  String get moderationBlockedAccounts => 'Blocked accounts';

  @override
  String get moderationMutedAccounts => 'Muted accounts';

  @override
  String get moderationBlockedServers => 'Blocked servers';

  @override
  String get moderationNoBlockedAccounts =>
      'No blocked accounts. To block someone, open the menu of a post or profile.';

  @override
  String get moderationNoMutedAccounts => 'No muted accounts.';

  @override
  String get moderationNoBlockedServers => 'No blocked servers.';

  @override
  String get moderationAddServer => 'Block a server';

  @override
  String get moderationAddServerHint =>
      'Nothing from this server will reach you. Use *.example.com to include its subdomains.';

  @override
  String get moderationServerField => 'Server name, for example example.com';

  @override
  String get moderationIntro =>
      'Blocked accounts cannot contact you. Muted accounts can, but you do not see their posts or alerts.';

  @override
  String get moderationCoreStopped => 'Go online to manage blocks.';

  @override
  String get liveEndedViewer => 'Live ended';

  @override
  String liveEndedBy(String name) {
    return '$name\'s live has ended.';
  }

  @override
  String get liveEndedClose => 'Close';

  @override
  String get liveUnavailable => 'Live not available';

  @override
  String get resetAppTitle => 'Remove the account from this device?';

  @override
  String resetAppHint(String handle) {
    return 'You are signed out of $handle on this device. To sign in again you need the recovery key or another linked device: the settings backup alone is not enough.';
  }

  @override
  String get resetAppBackup => 'Show recovery key';

  @override
  String get resetAppAction => 'Remove account';

  @override
  String get settingsLogout => 'Remove account from this device';

  @override
  String get settingsLogoutHint => 'Save the recovery key first';

  @override
  String get settingsServerConfig => 'Server and connection';

  @override
  String get settingsDevicesSection => 'Devices and sync';

  @override
  String get pairingScanned => 'Code scanned';

  @override
  String get pairingScannedHint =>
      'The other device is signing in to your account and copying your chats. You can close this page.';

  @override
  String get relayAdminReports => 'Reports';

  @override
  String get relayAdminBlocks => 'Blocks';

  @override
  String get relayReportsNone => 'No reports to review.';

  @override
  String get relayReportsNoneClosed => 'No handled reports yet.';

  @override
  String get relayReportsOpen => 'To review';

  @override
  String get relayReportsClosed => 'Handled';

  @override
  String relayReportBy(String user, String time) {
    return 'Reported by $user, $time';
  }

  @override
  String get relayReportBlock => 'Block on this relay';

  @override
  String get relayReportClose => 'Mark as handled';

  @override
  String get relayBlocksNone => 'Nothing is blocked on this relay.';

  @override
  String get relayBlocksHint =>
      'Nobody on this relay receives anything from these accounts and servers.';

  @override
  String get relayBlocksField => 'Server name or profile address';

  @override
  String get feedSourceAll => 'Everything';

  @override
  String get feedSourceAllHint =>
      'Every post that reaches you, from any source';

  @override
  String get feedSourceFollowing => 'Following';

  @override
  String get feedSourceFollowingHint =>
      'Accounts you follow and your own posts';

  @override
  String get feedSourceDiscover => 'Discover';

  @override
  String get feedSourceDiscoverHint =>
      'Public posts from Fedi3 and the fediverse';

  @override
  String get feedSourceFedi3 => 'Fedi3 network';

  @override
  String get feedSourceFedi3Hint =>
      'Public posts of all Fedi3 users, also those you do not follow';

  @override
  String get feedSourceFediverse => 'Federated';

  @override
  String get feedSourceFediverseHint =>
      'Public posts from Mastodon, Misskey and other servers';

  @override
  String get feedFiltersSource => 'Source';

  @override
  String get feedFiltersContent => 'Show only';

  @override
  String get feedFiltersReset => 'Reset';

  @override
  String get feedFiltersRemove => 'Remove filter';

  @override
  String get feedBackToTop => 'Back to top';

  @override
  String get storiesYourStory => 'Your story';

  @override
  String get storiesAddStory => 'Add to your story';

  @override
  String get chatVerifiedBadge => 'End-to-end encrypted · Verified';

  @override
  String get verifyTitle => 'Verify security';

  @override
  String get verifyAction => 'Verify';

  @override
  String get verifyDismiss => 'Got it';

  @override
  String verifyExplain(String name) {
    return 'Compare this number with the one $name sees, in person or on a call, or scan their QR code. If they are the same, nobody can read your conversation.';
  }

  @override
  String get verifyScan => 'Scan their QR code';

  @override
  String verifyScanHint(String name) {
    return 'Point the camera at the code $name sees under Verify security.';
  }

  @override
  String get verifyMark => 'Mark as verified';

  @override
  String get verifyRemove => 'Remove verification';

  @override
  String verifyDone(String name) {
    return '$name is verified.';
  }

  @override
  String verifyMismatch(String name) {
    return 'The codes do not match. Do not share private information with $name until you have found out why, for example by asking in person.';
  }

  @override
  String verifyOtherContact(String name) {
    return 'This code belongs to another account, not to $name.';
  }

  @override
  String get verifyUnknownCode => 'This is not a Fedi3 verification code.';

  @override
  String verifyChanged(String name) {
    return 'The security key of $name changed. It usually means that they reinstalled Fedi3. To be sure that nobody is in between, verify it.';
  }

  @override
  String verifyChangedHeld(String name) {
    return 'The security key of $name, whom you had verified, changed. Your messages wait until you verify or accept it.';
  }

  @override
  String get verifyAccept => 'Accept without verifying';

  @override
  String get verifyAcceptTitle => 'Accept the new key?';

  @override
  String verifyAcceptBody(String name) {
    return 'Do it only if $name told you that they reinstalled Fedi3 or changed device. The waiting messages will be sent.';
  }

  @override
  String get verifyUnavailable =>
      'The security key of this contact is not available now. Check the connection and try again.';

  @override
  String get verifyFailed => 'Not saved. Try again.';

  @override
  String get appLockTitle => 'App lock';

  @override
  String get appLockHint => 'Ask for a PIN to open Fedi3 on this device.';

  @override
  String get appLockForgetWarning =>
      'If you forget the PIN you will have to reinstall Fedi3 and sign in with the recovery key or with another device. Save the recovery key first.';

  @override
  String get appLockBiometric => 'Unlock with fingerprint or face';

  @override
  String get appLockChange => 'Change PIN';

  @override
  String get appLockAfter => 'Lock after leaving the app';

  @override
  String get appLockNow => 'Immediately';

  @override
  String appLockMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'After $count minutes',
      one: 'After 1 minute',
    );
    return '$_temp0';
  }

  @override
  String get appLockEnter => 'Enter your PIN';

  @override
  String get appLockCurrent => 'Enter the current PIN';

  @override
  String get appLockChoose => 'Choose a PIN with at least 4 digits';

  @override
  String get appLockRepeat => 'Enter the PIN again';

  @override
  String get appLockDifferent => 'The PINs do not match. Start again.';

  @override
  String get appLockWrong => 'Wrong PIN';

  @override
  String appLockWait(int seconds) {
    return 'Too many attempts. Try again in $seconds s.';
  }

  @override
  String get appLockReason => 'Unlock Fedi3';

  @override
  String get appLockForgot => 'Forgot your PIN?';

  @override
  String get appLockForgotBody =>
      'For your safety the PIN cannot be reset. Reinstall Fedi3, then sign in with the recovery key or link this device from another one.';

  @override
  String get appLockDelete => 'Delete';

  @override
  String get appLockNext => 'Continue';

  @override
  String get feedOrder => 'Order';

  @override
  String get feedOrderHighlights => 'Highlights';

  @override
  String get feedOrderHighlightsHint =>
      'Recent posts, the popular ones first. The same rules for everyone, without studying what you do';

  @override
  String get feedOrderRecent => 'Most recent';

  @override
  String get feedOrderRecentHint => 'Only by time';

  @override
  String get rankWhy => 'Why am I seeing this';

  @override
  String get rankTime => 'It starts from the time it was published';

  @override
  String get rankFollowed => 'You follow who shares it';

  @override
  String get rankPopularity => 'Popular among the posts of these days';

  @override
  String get rankReply => 'It is a reply';

  @override
  String get rankBurst => 'The same account has newer posts';

  @override
  String get rankTrial =>
      'Drawn by lot among the reels that few people have seen';

  @override
  String rankHours(String hours) {
    return '$hours h';
  }

  @override
  String get rankPrivacy =>
      'What you watch, like or search never changes the order.';

  @override
  String get backupExportShare => 'Share backup file';

  @override
  String get backupPassphraseTitle => 'Backup passphrase';

  @override
  String get backupPassphraseNew =>
      'Choose a passphrase for this file. You will type it on the other device: without it the backup cannot be opened.';

  @override
  String get backupPassphraseOpen =>
      'Type the passphrase you chose when you made this backup.';

  @override
  String get backupPassphraseWrong =>
      'Wrong passphrase, or the file is damaged. Try again.';

  @override
  String get backupPassphraseShow => 'Show or hide';

  @override
  String get backupInvalidFile =>
      'This is not a Fedi3 backup, or it comes from a newer version of the app.';

  @override
  String get backupKeysUnavailable =>
      'The keys of your account cannot be read right now. Wait until the app is connected and try again.';

  @override
  String get backupNoKeysTitle => 'Backup without keys';

  @override
  String get backupNoKeysBody =>
      'This backup was made by an older version and does not hold the keys of your account. Update Fedi3 on the device where you are signed in and make a new backup. Go on only if the data folder of this account is already on this device.';

  @override
  String get backupNoKeysAnyway => 'Import anyway';

  @override
  String get pairingScanComputer => 'Scan the code of a computer';

  @override
  String get pairingScanComputerHint =>
      'On the computer open Fedi3 → Log in → Log in with QR, then point the camera at the code on its screen.';

  @override
  String get pairingScanWrongCode =>
      'This is not the code of a computer. It is shown by the computer that has yet to sign in, under Log in → Log in with QR.';

  @override
  String get linkDeviceWrongCode =>
      'This is not the code to sign in on this phone. On the device already signed in, open Settings → Link a new device and scan the code shown there.';

  @override
  String get pairingComputerConfirmTitle => 'Link this computer?';

  @override
  String get pairingComputerConfirmBody =>
      'It will have full access to your account, chats included. Go on only if the code is on the screen of your own computer, never if someone sent it to you.';

  @override
  String get pairingComputerConfirm => 'Link';

  @override
  String get pairingSending => 'Sending your account to the computer…';

  @override
  String get pairingWaitingComputer =>
      'Sent. The computer signs in within a few seconds.';

  @override
  String get pairingComputerRelay =>
      'If nothing happens, on the computer open \"Is your relay not in the list?\" and enter this address:';

  @override
  String get pairingCopyCode => 'Copy code';

  @override
  String get pairingCopyCodeHint =>
      'To paste on a computer. It gives full access to your account for 10 minutes: do not send it to anyone.';

  @override
  String get pairingCodeCopied => 'Code copied';

  @override
  String get linkDeviceScanTitle => 'Scan this code with your phone';

  @override
  String get linkDeviceScanSteps =>
      'On the phone where you are signed in, open Settings → Link a new device → Scan the code of a computer. This computer needs no camera.';

  @override
  String get linkDeviceOtherRelay => 'Is your relay not in the list?';

  @override
  String get linkDeviceOtherRelayHint =>
      'Needed only for a private relay. Your phone shows the address after the scan.';

  @override
  String linkDeviceRelayAdded(String relay) {
    return 'Also looking on $relay';
  }

  @override
  String get linkDevicePasteTitle => 'Or paste a code';

  @override
  String get linkDevicePasteHint =>
      'On the other device open Settings → Link a new device → Copy code.';

  @override
  String get linkDevicePasteField => 'Code (fedi3://pair…)';

  @override
  String get migrateTitle => 'Move to another relay';

  @override
  String get migrateSubtitle => 'Move your account and keep your followers';

  @override
  String get migrateAccountGroup => 'Your account';

  @override
  String migrateOnRelay(String relay) {
    return 'Now on $relay';
  }

  @override
  String get migrateChoose => 'Choose the new relay';

  @override
  String get migrateOther => 'Another relay…';

  @override
  String get migrateOtherField => 'Relay address';

  @override
  String get migrateVerify => 'Check';

  @override
  String get migrateChecking => 'Checking the relay…';

  @override
  String get migrateVerifyReady => 'This relay is ready for you. You can move.';

  @override
  String get migrateVerifyClosed =>
      'This relay is invite-only. Paste the token its operator gave you.';

  @override
  String get migrateVerifyTaken =>
      'Your username is already taken on this relay. Choose another one.';

  @override
  String migrateVerifyUnreachable(String reason) {
    return 'This relay does not answer right now ($reason). Choose another one or try later.';
  }

  @override
  String get migrateTokenField => 'Token from the relay operator';

  @override
  String get migrateWhatHappens => 'What happens';

  @override
  String get migrateStepFollowers =>
      'Your followers move with you, automatically.';

  @override
  String migrateStepFollowersCount(int count) {
    return 'Your $count followers move with you, automatically.';
  }

  @override
  String migrateStepHandle(String handle) {
    return 'Your address becomes $handle.';
  }

  @override
  String get migrateStepHandleUnknown =>
      'Your address takes the name of the new relay.';

  @override
  String migrateStepHandleKept(String handle) {
    return 'Your address stays $handle.';
  }

  @override
  String get migrateStepData =>
      'Posts, chats and contacts stay on this device.';

  @override
  String get migrateStepSafe =>
      'If the new relay does not work, you stay where you are.';

  @override
  String get migrateAction => 'Move account';

  @override
  String get migrateInProgress => 'Moving…';

  @override
  String get migrateErrInvalidRelay =>
      'Enter a valid relay address, like relay.example.com.';

  @override
  String get migrateErrSameRelay => 'That is already your relay.';

  @override
  String get migrateRefused =>
      'The relay did not accept your account, so nothing changed. Check the token or choose another relay.';

  @override
  String get migrateUnreachable =>
      'The relay did not answer, so nothing changed. Try again later or choose another relay.';

  @override
  String migrateFailed(String error) {
    return 'The move did not work and nothing changed: $error';
  }

  @override
  String migrateDone(String host) {
    return 'Done. Your account is now on $host.';
  }

  @override
  String get migrateConfirmTitle => 'Move your account?';

  @override
  String migrateConfirmBody(String from, String to) {
    return 'Your account moves from $from to $to. The app reconnects for a moment.';
  }

  @override
  String get migrateConfirmAction => 'Move';

  @override
  String get backupRelayTokenHint =>
      'An open relay accepts this automatically generated token. For a relay that is invite-only, paste the token its operator gave you.';

  @override
  String get resilTitle => 'If the relay disappears';

  @override
  String get resilHint =>
      'A relay can shut down without warning. A backup relay keeps your account alive when it does.';

  @override
  String resilOutageTitle(String host, String time) {
    return '$host has not answered for $time';
  }

  @override
  String resilOutageBackup(String host) {
    return 'Your backup relay $host is ready. If the relay does not come back, you can move there now.';
  }

  @override
  String resilOutageBackupDown(String host) {
    return 'Your backup relay $host is not answering either: it may be your connection.';
  }

  @override
  String get resilOutageNoBackup =>
      'You can keep reading and writing to people who are online. Set a backup relay to have a place ready next time.';

  @override
  String resilOutageSnack(String host) {
    return 'Your relay $host is not answering. The backup relay is ready.';
  }

  @override
  String get resilOutageOpen => 'Open';

  @override
  String resilOldRelayPending(String host) {
    return '$host was unreachable when you moved. Fedi3 will tell it where you went as soon as it is back, so that it can redirect who looks for you there.';
  }

  @override
  String resilMinutes(int n) {
    return '$n min';
  }

  @override
  String resilHours(int n) {
    return '$n h';
  }

  @override
  String resilDays(int n) {
    return '$n d';
  }

  @override
  String get backupRelayTitle => 'Backup relay';

  @override
  String get backupRelayNone => 'Not set';

  @override
  String get backupRelayExplain =>
      'Fedi3 keeps your name reserved on a second relay. If your relay stops answering, you move there with one tap and keep your account, your followers and your posts. Nothing moves by itself.';

  @override
  String get backupRelayCurrent => 'Your backup relay';

  @override
  String get backupRelayChoose => 'Choose a backup relay';

  @override
  String get backupRelayChange => 'Change backup relay';

  @override
  String get backupRelayOther => 'Another relay or an invitation token';

  @override
  String get backupRelaySave => 'Check and save';

  @override
  String get backupRelaySaved => 'Backup relay saved.';

  @override
  String get backupRelayRemoved => 'Backup relay removed.';

  @override
  String get backupRelayRemove => 'Remove backup relay';

  @override
  String get backupRelayStateReserved => 'Name reserved';

  @override
  String get backupRelayStateTaken =>
      'On that relay this name belongs to someone else. Choose another relay.';

  @override
  String get backupRelayStateClosed =>
      'That relay does not accept new accounts with this token. Ask who runs it for a token.';

  @override
  String get backupRelayStateUnreachable =>
      'Not reachable right now. Fedi3 tries again by itself.';

  @override
  String get backupRelayStateUnknown => 'Reserving your name…';

  @override
  String backupRelayLastCheck(String time) {
    return 'Checked $time';
  }

  @override
  String get backupRelaySwitchNow => 'Move to this relay now';

  @override
  String backupRelaySwitchTitle(String host) {
    return 'Move to $host?';
  }

  @override
  String backupRelaySwitchBody(String handle) {
    return 'Your address becomes $handle and your followers are asked to follow you there. Do it when your relay is gone for good: going back means moving again.';
  }

  @override
  String backupRelaySwitchBodyOwnDomain(String handle) {
    return 'Your address $handle does not change. Right after the move, update the account file on your domain so that it points to the new relay: until then other servers keep writing to the old one.';
  }

  @override
  String noteBoostedByMany(String name, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count others',
      one: '1 other',
    );
    return 'Boosted by $name and $_temp0';
  }

  @override
  String noteMuteHashtag(String word) {
    return 'Mute $word';
  }

  @override
  String noteUnmuteHashtag(String word) {
    return 'Unmute $word';
  }

  @override
  String get noteMuteWords => 'Mute a word…';

  @override
  String get muteWordsTitle => 'Muted words and hashtags';

  @override
  String get muteWordsHint =>
      'Posts with these words or hashtags disappear from your feeds, search and notifications. Nobody is told. A word matches whole words only: \"cat\" hides \"Cat!\" and #cat, not \"category\".';

  @override
  String get muteWordsInPost => 'In this post';

  @override
  String get muteWordsField => 'Word, phrase or #hashtag';

  @override
  String get muteWordsAdd => 'Mute';

  @override
  String muteWordsMuted(String word) {
    return '$word muted';
  }

  @override
  String muteWordsUnmuted(String word) {
    return '$word is no longer muted';
  }

  @override
  String get muteWordsInvalid => 'Write a word, a phrase or a #hashtag.';

  @override
  String get muteWordsNone => 'No muted words yet.';

  @override
  String muteWordsRemove(String word) {
    return 'Unmute $word';
  }

  @override
  String get catchUpTitle => 'What I missed';

  @override
  String catchUpQuietCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count posts from people who rarely post',
      one: '1 post from someone who rarely posts',
    );
    return '$_temp0';
  }

  @override
  String catchUpSharedCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count posts shared by several people',
      one: '1 post shared by several people',
    );
    return '$_temp0';
  }

  @override
  String get catchUpQuietSection => 'They rarely post';

  @override
  String get catchUpQuietHint =>
      'People you follow who published very little this month.';

  @override
  String get catchUpSharedSection => 'Shared by several people';

  @override
  String get catchUpSharedHint => 'Each post once, with who boosted it.';

  @override
  String get catchUpPrivacy =>
      'Chosen from who you follow and how much they publish. What you read, like or search is never used.';

  @override
  String get catchUpDismiss => 'Hide until next time';

  @override
  String get catchUpDone => 'I\'m caught up';

  @override
  String get catchUpEmpty => 'Nothing left to catch up on.';

  @override
  String get pollTitle => 'Poll';

  @override
  String get pollRemove => 'Remove the poll';

  @override
  String pollOptionLabel(int number) {
    return 'Option $number';
  }

  @override
  String get pollOptionRemove => 'Remove this option';

  @override
  String get pollAddOption => 'Add option';

  @override
  String get pollMultiple => 'Several answers';

  @override
  String get pollMultipleHint => 'You can choose more than one answer.';

  @override
  String get pollDurationTitle => 'How long the poll lasts';

  @override
  String pollLasts(String duration) {
    return 'Lasts $duration';
  }

  @override
  String pollDurationMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String pollDurationHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String pollDurationDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days',
      one: '1 day',
    );
    return '$_temp0';
  }

  @override
  String get pollNoMedia => 'A post has either media or a poll';

  @override
  String get pollVote => 'Vote';

  @override
  String get pollShowResults => 'See results';

  @override
  String get pollBackToVote => 'Back to vote';

  @override
  String get pollRefresh => 'Update the results';

  @override
  String get pollYourVote => 'your vote';

  @override
  String pollVotes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count votes',
      one: '1 vote',
      zero: 'No votes',
    );
    return '$_temp0';
  }

  @override
  String get pollEnded => 'Closed';

  @override
  String get pollOpen => 'Open';

  @override
  String pollEndsInMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes left',
      one: '1 minute left',
    );
    return '$_temp0';
  }

  @override
  String pollEndsInHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours left',
      one: '1 hour left',
    );
    return '$_temp0';
  }

  @override
  String pollEndsInDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count days left',
      one: '1 day left',
    );
    return '$_temp0';
  }

  @override
  String get pollVoteFailed => 'The vote was not sent. Try again.';

  @override
  String get pollRefreshFailed => 'The results could not be updated.';

  @override
  String get scheduleTitle => 'Schedule';

  @override
  String get scheduleAction => 'Schedule';

  @override
  String scheduleAt(String day, String time) {
    return '$day, $time';
  }

  @override
  String get scheduleRemove => 'Publish now instead';

  @override
  String get scheduleHint =>
      'A scheduled post stays on this device and goes out at its time if Fedi3 is running here. If the device is off, it goes out as soon as Fedi3 starts again.';

  @override
  String get schedulePast => 'Choose a time in the future.';

  @override
  String get scheduleDone => 'Post scheduled';

  @override
  String get scheduledTitle => 'Scheduled posts';

  @override
  String get scheduledEditTitle => 'Scheduled post';

  @override
  String get scheduledEmptyTitle => 'No scheduled posts';

  @override
  String get scheduledEmptyHint =>
      'While you write a post, choose Schedule to publish it later.';

  @override
  String get scheduledLoadFailed => 'The scheduled posts could not be read';

  @override
  String get scheduledActionFailed => 'It did not work. Try again.';

  @override
  String get scheduledActions => 'Actions';

  @override
  String get scheduledEdit => 'Edit';

  @override
  String get scheduledPublishNow => 'Publish now';

  @override
  String get scheduledDeleteTitle => 'Delete this scheduled post?';

  @override
  String get scheduledDeleteHint => 'It will not be published.';

  @override
  String get scheduledFailed =>
      'It was not published. Open it to check it, or publish it now.';

  @override
  String get scheduledLate => 'Its time has passed: it goes out in a moment.';

  @override
  String scheduledAttachments(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count attachments',
      one: '1 attachment',
    );
    return '$_temp0';
  }

  @override
  String scheduledPollOptions(int count) {
    return 'Poll, $count options';
  }

  @override
  String get quoteAction => 'Quote';

  @override
  String get quoteRemove => 'Remove the quote';

  @override
  String quoteMediaCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count attachments',
      one: '1 attachment',
    );
    return '$_temp0';
  }

  @override
  String get composeInteractions => 'Replies and quotes';

  @override
  String get interactionEveryone => 'Everyone';

  @override
  String get interactionFollowers => 'Followers only';

  @override
  String get interactionMentioned => 'Only people you mention';

  @override
  String get interactionNobody => 'Nobody';

  @override
  String get interactionReplyTitle => 'Who can reply';

  @override
  String get interactionQuoteTitle => 'Who can quote the post';

  @override
  String get interactionReplyEveryoneHint => 'Anyone who sees the post';

  @override
  String get interactionReplyFollowersHint =>
      'People who follow you, and those you mention';

  @override
  String get interactionReplyMentionedHint =>
      'Only the people named in the post';

  @override
  String get interactionQuoteEveryoneHint =>
      'Anyone can quote it in a post of their own';

  @override
  String get interactionQuoteFollowersHint => 'Only people who follow you';

  @override
  String get interactionQuoteNobodyHint => 'The post cannot be quoted';

  @override
  String get interactionLimitsNote =>
      'Fedi3, Mastodon and GoToSocial respect these choices. Other platforms may ignore them: Fedi3 then does not show you those replies and does not notify you of those quotes.';

  @override
  String interactionReplySummary(String who) {
    return 'Replies: $who';
  }

  @override
  String interactionQuoteSummary(String who) {
    return 'Quotes: $who';
  }

  @override
  String get interactionRefused =>
      'The author limited who can reply to this post or quote it.';

  @override
  String get noteRepliesFollowersOnly =>
      'Only followers of the author can reply';

  @override
  String get noteRepliesMentionedOnly => 'Only the people mentioned can reply';

  @override
  String get notificationsQuote => 'Quoted your post';

  @override
  String get privacyNewPostsTitle => 'New posts';

  @override
  String get privacyNewPostsHint =>
      'What a new post starts with. You can change it for each post while writing.';

  @override
  String get feedTabHome => 'Home';

  @override
  String get feedsTitle => 'Hashtags and lists';

  @override
  String get feedsIntro =>
      'Every hashtag you follow and every list has its own tab at the top of the Home. Posts are in order of time: nothing here is chosen from what you read.';

  @override
  String get feedsManage => 'Manage hashtags and lists';

  @override
  String get feedsTagsTitle => 'Followed hashtags';

  @override
  String get feedsTagsEmpty => 'You don\'t follow any hashtag yet.';

  @override
  String get feedsTagField => 'Follow a hashtag';

  @override
  String get feedsTagFollow => 'Follow';

  @override
  String get feedsTagFollowing => 'Following';

  @override
  String get feedsTagUnfollow => 'Unfollow';

  @override
  String get feedsTagInvalid =>
      'That is not a hashtag: use letters, numbers and _ without spaces.';

  @override
  String feedsTagTooMany(int max) {
    return 'You already follow $max hashtags. Stop following one to add another.';
  }

  @override
  String feedsTagFollowed(String tag) {
    return 'You follow #$tag: it has its own tab in the Home.';
  }

  @override
  String feedsTagUnfollowed(String tag) {
    return 'You no longer follow #$tag.';
  }

  @override
  String get feedsListsTitle => 'Lists';

  @override
  String get feedsListsEmpty =>
      'No list yet. Make one to read only the people you choose.';

  @override
  String get feedsListNew => 'New list';

  @override
  String get feedsListName => 'Name of the list';

  @override
  String get feedsListCreate => 'Create';

  @override
  String get feedsListRename => 'Rename';

  @override
  String get feedsListDelete => 'Delete list';

  @override
  String feedsListDeleteTitle(String name) {
    return 'Delete “$name”?';
  }

  @override
  String get feedsListDeleteBody =>
      'The list and its tab go away. Nothing changes about who you follow.';

  @override
  String feedsListMembers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count people',
      one: '1 person',
      zero: 'Nobody yet',
    );
    return '$_temp0';
  }

  @override
  String feedsListTooMany(int max) {
    return 'You already have $max lists.';
  }

  @override
  String feedsListFull(int max) {
    return 'This list is full: it holds $max people.';
  }

  @override
  String get feedsListPeople => 'People of the list';

  @override
  String get feedsListSearch => 'Add someone: name or address';

  @override
  String get feedsListNoMembers => 'Nobody here yet';

  @override
  String get feedsListNoMembersHint =>
      'Search for someone above, or choose “Add to a list” on a profile. You can also add people you don\'t follow: their public posts appear in this list, not in the Home.';

  @override
  String get feedsListNoResults => 'Nobody found with that name.';

  @override
  String get feedsListAdd => 'Add';

  @override
  String get feedsListRemove => 'Remove';

  @override
  String get feedsAddToList => 'Add to a list';

  @override
  String feedsAddToListTitle(String name) {
    return 'Lists with $name';
  }

  @override
  String feedsEmptyTagTitle(String tag) {
    return 'No posts with #$tag yet';
  }

  @override
  String get feedsEmptyTagHint =>
      'Public posts with this hashtag appear here as they reach your device or your relay.';

  @override
  String get feedsEmptyListTitle => 'No posts from this list yet';

  @override
  String get feedsEmptyListHint =>
      'Posts of its people appear here as they arrive.';

  @override
  String get accountsTitle => 'Accounts on this device';

  @override
  String get accountsHint =>
      'One account is open at a time: notifications and calls arrive only for the open one.';

  @override
  String get accountsAdd => 'Add an account';

  @override
  String get accountsAddHint =>
      'New or existing. The current one stays on this device.';

  @override
  String accountsSwitchTo(String handle) {
    return 'Switch to $handle';
  }

  @override
  String get accountsSwitching => 'Switching account…';

  @override
  String get accountsBusyCall => 'End the call before switching account.';

  @override
  String accountsSwitchFailed(String error) {
    return 'Could not switch account: $error';
  }

  @override
  String get accountsBackTitle => 'Back to one of your accounts';

  @override
  String get followImportTitle => 'Import who you follow';

  @override
  String get followImportTileHint =>
      'From Mastodon or another fediverse server.';

  @override
  String get followImportHint =>
      'Bring over the people you follow on Mastodon or another server, so your Home does not start empty. They receive an ordinary follow request.';

  @override
  String get followImportStepsTitle => 'How to do it';

  @override
  String get followImportSteps =>
      '1. On Mastodon open Preferences, then Import and export, then Data export.\n2. Download the CSV file of the accounts you follow.\n3. Choose that file below.';

  @override
  String get followImportPick => 'Choose the CSV file';

  @override
  String get followImportPasteLabel => 'Or paste the addresses';

  @override
  String get followImportPasteHint =>
      'One per line, for example name@mastodon.social';

  @override
  String followImportFound(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count accounts found',
      one: '1 account found',
      zero: 'No accounts found',
    );
    return '$_temp0';
  }

  @override
  String get followImportEmpty =>
      'There are no account addresses here. Use the CSV file of your follows, or one address per line.';

  @override
  String get followImportTooBig =>
      'This file is too large to be a list of follows.';

  @override
  String get followImportUnreadable => 'This file could not be read.';

  @override
  String followImportStart(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Follow $count accounts',
      one: 'Follow 1 account',
    );
    return '$_temp0';
  }

  @override
  String followImportRunning(int done, int total) {
    return 'Following: $done of $total';
  }

  @override
  String get followImportRunningHint =>
      'You can keep using Fedi3, the import goes on by itself.';

  @override
  String followImportPaused(int count) {
    return 'Paused: $count left';
  }

  @override
  String get followImportDone => 'Import finished';

  @override
  String get followImportFollowed => 'Followed now';

  @override
  String get followImportAlready => 'Already followed';

  @override
  String get followImportFailed => 'Not reached';

  @override
  String get followImportFailedHint =>
      'Their server did not answer or the account no longer exists.';

  @override
  String get followImportStop => 'Stop';

  @override
  String get followImportResume => 'Resume';

  @override
  String get followImportRetry => 'Retry the ones not reached';

  @override
  String get followImportAgain => 'Import another list';

  @override
  String get followImportCoreOff =>
      'Fedi3 is not connected right now. Try again in a moment.';

  @override
  String get newsCoreStopped =>
      'Fedi3 is not connected right now. The news come back as soon as it is online.';

  @override
  String get newsTitle => 'News';

  @override
  String get newsAllFeeds => 'All';

  @override
  String get newsFilterAll => 'All';

  @override
  String get newsFilterUnread => 'To read';

  @override
  String get newsFilterSaved => 'Saved';

  @override
  String get newsMarkAllRead => 'Mark all these as read';

  @override
  String get newsManage => 'Manage sources';

  @override
  String get newsRefresh => 'Look for new articles';

  @override
  String get newsYourFeeds => 'Your sources';

  @override
  String get newsAddFeed => 'Add a source';

  @override
  String get newsAdd => 'Add';

  @override
  String get newsAddField => 'Address of the site or of its feed';

  @override
  String get newsAddHint =>
      'Write the address of a site, for example ansa.it: Fedi3 finds its feed on its own. A feed address (RSS, Atom or JSON Feed) works too.';

  @override
  String get newsAddInvalid => 'That does not look like the address of a site.';

  @override
  String get newsAddNoFeed =>
      'No feed found at that address. Look on the site for a link called RSS or Feed and paste it here.';

  @override
  String get newsAddUnreachable =>
      'The site did not answer. Check the address or try again later.';

  @override
  String newsAddTooMany(int count) {
    return 'You already follow $count sources. Remove one to add another.';
  }

  @override
  String newsFeedAdded(String title) {
    return 'You now follow $title.';
  }

  @override
  String get newsNameInvalid =>
      'That name is not valid: use from 1 to 40 characters for a folder.';

  @override
  String get newsSourcesTitle => 'News sources';

  @override
  String get newsSourcesIntro =>
      'Follow sites, blogs and newspapers and read their articles in Fedi3, the latest first. Your sources, what you have read and what you saved are the same on all your devices. Each device downloads the articles straight from the sites: the relay does not know what you read.';

  @override
  String get newsFollowedTitle => 'Sources you follow';

  @override
  String get newsFollowedEmpty => 'You do not follow any source yet.';

  @override
  String newsToRead(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count to read',
      one: '1 to read',
    );
    return '$_temp0';
  }

  @override
  String get newsFeedRename => 'Rename';

  @override
  String get newsFeedName => 'Name of the source';

  @override
  String get newsFeedMove => 'Move to a folder';

  @override
  String get newsFeedRemove => 'Stop following';

  @override
  String newsFeedRemoveTitle(String title) {
    return 'Stop following $title?';
  }

  @override
  String get newsFeedRemoveBody =>
      'Its articles leave this reader on all your devices. The ones you saved stay.';

  @override
  String get newsFolderNone => 'No folder';

  @override
  String get newsFolderNew => 'New folder';

  @override
  String get newsFolderName => 'Name of the folder';

  @override
  String get newsFolderRename => 'Rename the folder';

  @override
  String get newsFeedProblemFormat => 'The site no longer answers with a feed.';

  @override
  String newsFeedProblemHttp(String code) {
    return 'The site refused the last request (error $code).';
  }

  @override
  String get newsFeedProblemUnreachable =>
      'The site did not answer the last time.';

  @override
  String get newsOtherReaders => 'Other readers';

  @override
  String get newsOtherReadersHint =>
      'OPML is the file that feed readers use to exchange the list of sources.';

  @override
  String get newsImport => 'Import from another reader';

  @override
  String get newsImportHint =>
      'Choose the OPML file exported by the other reader.';

  @override
  String get newsImportFileType => 'OPML files';

  @override
  String get newsImportInvalid => 'That file is not a list of sources (OPML).';

  @override
  String newsImportDone(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sources added',
      one: '1 source added',
      zero: 'No new source: you already follow them all',
    );
    return '$_temp0';
  }

  @override
  String newsImportSkipped(int count, int max) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count sources were left out',
      one: '1 source was left out',
    );
    return '$_temp0: you can follow up to $max.';
  }

  @override
  String get newsExport => 'Export your sources';

  @override
  String get newsExportDone => 'List of sources saved.';

  @override
  String get newsEmptyTitle => 'Your news, in one place';

  @override
  String get newsEmptyHint =>
      'Follow sites, blogs and newspapers: their articles arrive here, the latest first, on all your devices.';

  @override
  String get newsEmptySavedTitle => 'Nothing saved yet';

  @override
  String get newsEmptySavedHint =>
      'Touch the bookmark on an article to keep it here, on all your devices.';

  @override
  String get newsEmptyUnreadTitle => 'You have read everything';

  @override
  String get newsEmptyUnreadHint =>
      'New articles appear here as the sites publish them.';

  @override
  String get newsEmptyFeedTitle => 'No articles here';

  @override
  String get newsEmptyFeedHint => 'Pull down to look for new ones.';

  @override
  String get newsLoading => 'Looking for articles…';

  @override
  String newsReadingTime(int minutes) {
    return '$minutes min read';
  }

  @override
  String get newsUnreadMark => 'To read';

  @override
  String get newsSave => 'Save';

  @override
  String get newsUnsave => 'Remove from saved';

  @override
  String get newsShare => 'Share';

  @override
  String get newsShareOther => 'Share with another app';

  @override
  String get newsPublish => 'Post on Fedi3';

  @override
  String get newsPublishShort => 'Post';

  @override
  String get newsMarkRead => 'Mark as read';

  @override
  String get newsMarkUnread => 'Mark as to read';

  @override
  String get newsOpenOriginal => 'Open on the site';

  @override
  String get newsOpenFailed => 'The article could not be opened.';

  @override
  String get newsCopyLink => 'Copy the link';

  @override
  String get newsLinkCopied => 'Link copied.';

  @override
  String get newsSendToChat => 'Send in chat';

  @override
  String newsSentToChat(String name) {
    return 'Sent to $name.';
  }

  @override
  String get newsChatNone =>
      'You have no conversations yet. Start one from the Chat section.';

  @override
  String newsByAuthor(String author) {
    return 'By $author';
  }

  @override
  String get newsOnlyStart =>
      'This site puts only the beginning of its articles in the feed.';

  @override
  String get newsReadOnSite => 'Read it all';

  @override
  String newsMoreFrom(String title) {
    return 'More from $title';
  }

  @override
  String get newsReadingOptions => 'Reading';

  @override
  String get newsTextSize => 'Text size';

  @override
  String get newsLoadImages => 'Show pictures';

  @override
  String chatNoticeCreated(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You created the group',
        'other': '$who created the group',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRenamed(String self, String who, String title) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You renamed the group to “$title”',
        'other': '$who renamed the group to “$title”',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeAdded(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You added $names',
        'other': '$who added $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRemoved(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You removed $names',
        'other': '$who removed $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeLeft(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You left the group',
        'other': '$who left the group',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeAbout(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You changed the group description',
        'other': '$who changed the group description',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticePhoto(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You changed the group photo',
        'other': '$who changed the group photo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRules(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You changed the group permissions',
        'other': '$who changed the group permissions',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticePromoted(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You made $names an administrator',
        'other': '$who made $names an administrator',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeDemoted(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You took the administrator role from $names',
        'other': '$who took the administrator role from $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeTransferred(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'You handed the group over to $names',
        'other': '$who handed the group over to $names',
      },
    );
    return '$_temp0';
  }

  @override
  String get chatGroupAboutChanged => 'Group description changed';

  @override
  String get chatGroupPhotoChanged => 'Group photo changed';

  @override
  String get chatGroupRulesChanged => 'Group permissions changed';

  @override
  String get chatGroupPromoted => 'New administrator';

  @override
  String get chatGroupDemoted => 'Administrator removed';

  @override
  String get chatGroupTransferred => 'The group has a new owner';

  @override
  String get chatYou => 'you';

  @override
  String chatPreviewBy(String name, String text) {
    return '$name: $text';
  }

  @override
  String get chatPreviewYou => 'You';

  @override
  String chatDraft(String text) {
    return 'Draft: $text';
  }

  @override
  String get chatMute => 'Mute';

  @override
  String get chatUnmute => 'Unmute';

  @override
  String get chatMuted => 'Muted';

  @override
  String get chatMarkRead => 'Mark as read';

  @override
  String get chatMarkUnread => 'Mark as unread';

  @override
  String get chatClear => 'Clear history';

  @override
  String get chatClearHint =>
      'The messages disappear from your devices. The others keep them.';

  @override
  String get chatDeleteForMe => 'Delete for me';

  @override
  String get chatDeleteForAll => 'Delete for everyone';

  @override
  String get chatDeleteChoice =>
      'Deleted for everyone, the message disappears from the chat of all the members. Deleted for you, the others keep it.';

  @override
  String get chatDeleteForMeHint =>
      'The message disappears from your devices. The others keep it.';

  @override
  String get chatNotMember => 'You are no longer in this group.';

  @override
  String get chatOnlyAdmins => 'Only administrators can write here.';

  @override
  String get chatMessageNotFound => 'The message is no longer in this chat.';

  @override
  String get chatJoinConfirm => 'Do you want to ask to join this group?';

  @override
  String get chatJoinSent =>
      'Request sent. The group appears here as soon as a device of who invited you is online.';

  @override
  String get chatJoinOldLink =>
      'This link was made by an older version and no longer works. Ask for a new one.';

  @override
  String get groupInfo => 'Group info';

  @override
  String groupMembersCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count members',
      one: '1 member',
    );
    return '$_temp0';
  }

  @override
  String get groupEdit => 'Edit group';

  @override
  String get groupAbout => 'Description';

  @override
  String get groupAboutHint => 'What the group is about';

  @override
  String get groupPhotoChange => 'Change photo';

  @override
  String get groupPhotoRemove => 'Remove photo';

  @override
  String get groupPhotoNotImage => 'Choose an image.';

  @override
  String get groupAddPeople => 'Add people';

  @override
  String get groupAddSearch => 'Search by name or @user@server';

  @override
  String get groupAddNobody => 'Nobody found.';

  @override
  String get groupPermissions => 'What members can do';

  @override
  String get groupPermissionsHint =>
      'The owner and the administrators can always do everything.';

  @override
  String get groupCanSend => 'Write messages';

  @override
  String get groupCanAdd => 'Add people';

  @override
  String get groupCanEdit => 'Change name, photo and description';

  @override
  String get groupCanPin => 'Pin messages';

  @override
  String get groupInvite => 'Invite link';

  @override
  String get groupInviteHint =>
      'Whoever has the link can join the group. They enter when your device or the owner\'s is online.';

  @override
  String get groupInviteCopy => 'Copy invite link';

  @override
  String get groupInviteReset => 'Create a new link';

  @override
  String get groupInviteResetHint => 'The current link stops working.';

  @override
  String get groupPromote => 'Make administrator';

  @override
  String get groupDemote => 'Remove as administrator';

  @override
  String get groupTransfer => 'Hand the group over';

  @override
  String groupTransferHint(String name) {
    return '$name becomes the owner and you stay as an administrator. Only $name can give the group back.';
  }

  @override
  String get groupRemove => 'Remove from group';

  @override
  String groupRemoveHint(String name) {
    return '$name no longer gets the messages of the group.';
  }

  @override
  String get groupLeaveOwnerHint =>
      'You are the owner. The group goes to the first administrator, or to the first member.';

  @override
  String get groupOwnerUnknown =>
      'The owner of this group is not known yet. It appears once a member who knows it is online with the latest version.';

  @override
  String get chatCamera => 'Camera';

  @override
  String get chatGallery => 'Photos and videos';

  @override
  String get chatFile => 'File';

  @override
  String get chatCameraPhoto => 'Photo';

  @override
  String get chatCameraVideo => 'Video';

  @override
  String get chatCameraSend => 'Send';
}
