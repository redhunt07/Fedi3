import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';
import 'app_localizations_it.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'gen/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
      : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations? of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations);
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
    delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
  ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('it')
  ];

  /// No description provided for @mediaQualityTitle.
  ///
  /// In en, this message translates to:
  /// **'Quality of the photos and videos you send'**
  String get mediaQualityTitle;

  /// No description provided for @mediaQualityStandard.
  ///
  /// In en, this message translates to:
  /// **'Standard: lighter and faster'**
  String get mediaQualityStandard;

  /// No description provided for @mediaQualityHigh.
  ///
  /// In en, this message translates to:
  /// **'High: more detail, larger files'**
  String get mediaQualityHigh;

  /// No description provided for @mediaPreparingVideo.
  ///
  /// In en, this message translates to:
  /// **'Preparing the video… {percent}%'**
  String mediaPreparingVideo(int percent);

  /// No description provided for @fileErrUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This file cannot be used: its format is not supported, or it is damaged.'**
  String get fileErrUnsupported;

  /// No description provided for @fileErrUnreadable.
  ///
  /// In en, this message translates to:
  /// **'This file could not be read. If it is on a cloud drive, check the connection or download it to this device first.'**
  String get fileErrUnreadable;

  /// No description provided for @fileErrTooLarge.
  ///
  /// In en, this message translates to:
  /// **'This file is too large.'**
  String get fileErrTooLarge;

  /// No description provided for @fileReading.
  ///
  /// In en, this message translates to:
  /// **'Opening the file…'**
  String get fileReading;

  /// No description provided for @visualFileTooLarge.
  ///
  /// In en, this message translates to:
  /// **'The file exceeds the 20 MiB limit. Select a shorter or compressed video.'**
  String get visualFileTooLarge;

  /// No description provided for @visualTitle.
  ///
  /// In en, this message translates to:
  /// **'Stories & Reels'**
  String get visualTitle;

  /// No description provided for @visualStories.
  ///
  /// In en, this message translates to:
  /// **'Stories'**
  String get visualStories;

  /// No description provided for @visualReels.
  ///
  /// In en, this message translates to:
  /// **'Reels'**
  String get visualReels;

  /// No description provided for @visualEmpty.
  ///
  /// In en, this message translates to:
  /// **'No visual posts yet'**
  String get visualEmpty;

  /// No description provided for @visualMore.
  ///
  /// In en, this message translates to:
  /// **'Load more'**
  String get visualMore;

  /// No description provided for @visualDiscussion.
  ///
  /// In en, this message translates to:
  /// **'Open discussion'**
  String get visualDiscussion;

  /// No description provided for @visualExpired.
  ///
  /// In en, this message translates to:
  /// **'This story has expired'**
  String get visualExpired;

  /// No description provided for @visualNewReel.
  ///
  /// In en, this message translates to:
  /// **'New reel'**
  String get visualNewReel;

  /// No description provided for @visualStoryPublicHint.
  ///
  /// In en, this message translates to:
  /// **'Public photo or video. The story disappears from Fedi3 feeds after 24 hours.'**
  String get visualStoryPublicHint;

  /// No description provided for @visualReelPublicHint.
  ///
  /// In en, this message translates to:
  /// **'Public video. Reels stay available until deleted.'**
  String get visualReelPublicHint;

  /// No description provided for @visualPickGallery.
  ///
  /// In en, this message translates to:
  /// **'Gallery'**
  String get visualPickGallery;

  /// No description provided for @visualRecordVideo.
  ///
  /// In en, this message translates to:
  /// **'Record video'**
  String get visualRecordVideo;

  /// No description provided for @visualPickStoryHint.
  ///
  /// In en, this message translates to:
  /// **'Choose a photo or video'**
  String get visualPickStoryHint;

  /// No description provided for @visualPickReelHint.
  ///
  /// In en, this message translates to:
  /// **'Choose a video'**
  String get visualPickReelHint;

  /// No description provided for @visualCaption.
  ///
  /// In en, this message translates to:
  /// **'Caption (optional)'**
  String get visualCaption;

  /// No description provided for @visualCameraDenied.
  ///
  /// In en, this message translates to:
  /// **'Allow camera and microphone access in the system settings to shoot here.'**
  String get visualCameraDenied;

  /// No description provided for @visualCameraUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Camera not available. You can still pick from the gallery.'**
  String get visualCameraUnavailable;

  /// No description provided for @visualCameraRetry.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get visualCameraRetry;

  /// No description provided for @visualFlash.
  ///
  /// In en, this message translates to:
  /// **'Flash'**
  String get visualFlash;

  /// No description provided for @visualFlipCamera.
  ///
  /// In en, this message translates to:
  /// **'Switch camera'**
  String get visualFlipCamera;

  /// No description provided for @visualShutterHintStory.
  ///
  /// In en, this message translates to:
  /// **'Tap for a photo, hold for a video'**
  String get visualShutterHintStory;

  /// No description provided for @visualShutterHintReel.
  ///
  /// In en, this message translates to:
  /// **'Tap or hold to record'**
  String get visualShutterHintReel;

  /// No description provided for @visualRetake.
  ///
  /// In en, this message translates to:
  /// **'Retake'**
  String get visualRetake;

  /// No description provided for @visualShareStory.
  ///
  /// In en, this message translates to:
  /// **'Your story'**
  String get visualShareStory;

  /// No description provided for @visualShareReel.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get visualShareReel;

  /// No description provided for @visualStopRecording.
  ///
  /// In en, this message translates to:
  /// **'Stop recording'**
  String get visualStopRecording;

  /// No description provided for @visualTakePhoto.
  ///
  /// In en, this message translates to:
  /// **'Take photo'**
  String get visualTakePhoto;

  /// No description provided for @appTitle.
  ///
  /// In en, this message translates to:
  /// **'Fedi3'**
  String get appTitle;

  /// No description provided for @navTimeline.
  ///
  /// In en, this message translates to:
  /// **'Home'**
  String get navTimeline;

  /// No description provided for @navCompose.
  ///
  /// In en, this message translates to:
  /// **'Compose'**
  String get navCompose;

  /// No description provided for @navNotifications.
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get navNotifications;

  /// No description provided for @navSearch.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get navSearch;

  /// No description provided for @navChat.
  ///
  /// In en, this message translates to:
  /// **'Chat'**
  String get navChat;

  /// No description provided for @settingsRelaysHint.
  ///
  /// In en, this message translates to:
  /// **'Choose relays, discover peers, and check connectivity.'**
  String get settingsRelaysHint;

  /// No description provided for @navRelays.
  ///
  /// In en, this message translates to:
  /// **'Relays'**
  String get navRelays;

  /// No description provided for @navSettings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get navSettings;

  /// No description provided for @save.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @ok.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get ok;

  /// No description provided for @err.
  ///
  /// In en, this message translates to:
  /// **'Error: {error}'**
  String err(String error);

  /// No description provided for @copy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get copy;

  /// No description provided for @copied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get copied;

  /// No description provided for @enabled.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get enabled;

  /// No description provided for @disabled.
  ///
  /// In en, this message translates to:
  /// **'Disabled'**
  String get disabled;

  /// No description provided for @coreAuthErrorTitle.
  ///
  /// In en, this message translates to:
  /// **'Core authentication failed'**
  String get coreAuthErrorTitle;

  /// No description provided for @coreAuthErrorHint.
  ///
  /// In en, this message translates to:
  /// **'Check the internal token in Security settings. If a separate development core is running, use the same token or stop it and start the core from the app.'**
  String get coreAuthErrorHint;

  /// No description provided for @networkErrorTitle.
  ///
  /// In en, this message translates to:
  /// **'Network issue'**
  String get networkErrorTitle;

  /// No description provided for @networkErrorHint.
  ///
  /// In en, this message translates to:
  /// **'Check your connection and try again.'**
  String get networkErrorHint;

  /// No description provided for @networkErrorRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get networkErrorRetry;

  /// No description provided for @coreOnline.
  ///
  /// In en, this message translates to:
  /// **'Core online'**
  String get coreOnline;

  /// No description provided for @relayRefusedTitle.
  ///
  /// In en, this message translates to:
  /// **'The relay does not recognize this device'**
  String get relayRefusedTitle;

  /// No description provided for @relayRefusedShort.
  ///
  /// In en, this message translates to:
  /// **'Relay access refused'**
  String get relayRefusedShort;

  /// No description provided for @relayRefusedHint.
  ///
  /// In en, this message translates to:
  /// **'The account token saved here is not the one registered on the relay, so the relay does not accept files from this device or deliver messages to it. On a device where the account works, open Settings → Advanced → Server and connection and copy the Account token on the relay without saving. Paste it into the same page here and save. If no device works, ask the administrator of the relay for a new token. Do not remove the account from this device.'**
  String get relayRefusedHint;

  /// No description provided for @relayRefusedFix.
  ///
  /// In en, this message translates to:
  /// **'How to fix it'**
  String get relayRefusedFix;

  /// No description provided for @relayRefusedOpen.
  ///
  /// In en, this message translates to:
  /// **'Enter the token'**
  String get relayRefusedOpen;

  /// No description provided for @coreOffline.
  ///
  /// In en, this message translates to:
  /// **'Core offline'**
  String get coreOffline;

  /// No description provided for @searchTitle.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get searchTitle;

  /// No description provided for @searchHint.
  ///
  /// In en, this message translates to:
  /// **'Search posts, users, hashtags'**
  String get searchHint;

  /// No description provided for @searchTabPosts.
  ///
  /// In en, this message translates to:
  /// **'Posts'**
  String get searchTabPosts;

  /// No description provided for @searchTabUsers.
  ///
  /// In en, this message translates to:
  /// **'Users'**
  String get searchTabUsers;

  /// No description provided for @searchTabHashtags.
  ///
  /// In en, this message translates to:
  /// **'Hashtags'**
  String get searchTabHashtags;

  /// No description provided for @searchRecent.
  ///
  /// In en, this message translates to:
  /// **'Recent searches'**
  String get searchRecent;

  /// No description provided for @searchClearHistory.
  ///
  /// In en, this message translates to:
  /// **'Clear history'**
  String get searchClearHistory;

  /// No description provided for @searchNoResults.
  ///
  /// In en, this message translates to:
  /// **'No results'**
  String get searchNoResults;

  /// No description provided for @searchShowingFor.
  ///
  /// In en, this message translates to:
  /// **'Showing results for'**
  String get searchShowingFor;

  /// No description provided for @searchSourceTitle.
  ///
  /// In en, this message translates to:
  /// **'Where to search'**
  String get searchSourceTitle;

  /// No description provided for @searchScopeNetwork.
  ///
  /// In en, this message translates to:
  /// **'Whole Fedi3 network'**
  String get searchScopeNetwork;

  /// No description provided for @searchScopeNetworkHint.
  ///
  /// In en, this message translates to:
  /// **'This device and the relays, which share their public posts'**
  String get searchScopeNetworkHint;

  /// No description provided for @searchScopeDevice.
  ///
  /// In en, this message translates to:
  /// **'This device only'**
  String get searchScopeDevice;

  /// No description provided for @searchScopeDeviceHint.
  ///
  /// In en, this message translates to:
  /// **'The posts already here. What you type never leaves the device'**
  String get searchScopeDeviceHint;

  /// No description provided for @searchFromTitle.
  ///
  /// In en, this message translates to:
  /// **'Written by'**
  String get searchFromTitle;

  /// No description provided for @searchFromHint.
  ///
  /// In en, this message translates to:
  /// **'name or name@server'**
  String get searchFromHint;

  /// No description provided for @searchContentMedia.
  ///
  /// In en, this message translates to:
  /// **'With media'**
  String get searchContentMedia;

  /// No description provided for @searchContentLinks.
  ///
  /// In en, this message translates to:
  /// **'With links'**
  String get searchContentLinks;

  /// No description provided for @searchContentPolls.
  ///
  /// In en, this message translates to:
  /// **'With polls'**
  String get searchContentPolls;

  /// No description provided for @searchPeriodTitle.
  ///
  /// In en, this message translates to:
  /// **'When'**
  String get searchPeriodTitle;

  /// No description provided for @searchPeriodAny.
  ///
  /// In en, this message translates to:
  /// **'Any time'**
  String get searchPeriodAny;

  /// No description provided for @searchPeriodDay.
  ///
  /// In en, this message translates to:
  /// **'Last 24 hours'**
  String get searchPeriodDay;

  /// No description provided for @searchPeriodWeek.
  ///
  /// In en, this message translates to:
  /// **'Last week'**
  String get searchPeriodWeek;

  /// No description provided for @searchPeriodMonth.
  ///
  /// In en, this message translates to:
  /// **'Last month'**
  String get searchPeriodMonth;

  /// No description provided for @searchPeriodYear.
  ///
  /// In en, this message translates to:
  /// **'Last year'**
  String get searchPeriodYear;

  /// No description provided for @searchTips.
  ///
  /// In en, this message translates to:
  /// **'You can also type \"exact words\", -word to leave one out, #hashtag and from:name.'**
  String get searchTips;

  /// No description provided for @searchNetworkUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The relay is not answering: these are only the posts on this device.'**
  String get searchNetworkUnavailable;

  /// No description provided for @searchNoResultsHint.
  ///
  /// In en, this message translates to:
  /// **'Only public posts can be found. Try fewer words or remove a filter.'**
  String get searchNoResultsHint;

  /// No description provided for @searchClear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get searchClear;

  /// No description provided for @searchTagCount.
  ///
  /// In en, this message translates to:
  /// **'{count} posts'**
  String searchTagCount(int count);

  /// No description provided for @chatTitle.
  ///
  /// In en, this message translates to:
  /// **'Chat'**
  String get chatTitle;

  /// No description provided for @chatThreadTitle.
  ///
  /// In en, this message translates to:
  /// **'Conversation'**
  String get chatThreadTitle;

  /// No description provided for @chatNewTitle.
  ///
  /// In en, this message translates to:
  /// **'New chat'**
  String get chatNewTitle;

  /// No description provided for @chatNewTooltip.
  ///
  /// In en, this message translates to:
  /// **'Start a new chat'**
  String get chatNewTooltip;

  /// No description provided for @chatNewMissingFields.
  ///
  /// In en, this message translates to:
  /// **'Add recipients and a message.'**
  String get chatNewMissingFields;

  /// No description provided for @chatNewFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed to create chat.'**
  String get chatNewFailed;

  /// No description provided for @chatRecipients.
  ///
  /// In en, this message translates to:
  /// **'Recipients'**
  String get chatRecipients;

  /// No description provided for @chatRecipientsHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. @alice@example.com, https://server/users/bob'**
  String get chatRecipientsHint;

  /// No description provided for @chatMessage.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get chatMessage;

  /// No description provided for @chatMessageHint.
  ///
  /// In en, this message translates to:
  /// **'Write a message…'**
  String get chatMessageHint;

  /// No description provided for @chatCreate.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get chatCreate;

  /// No description provided for @chatSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get chatSend;

  /// No description provided for @chatRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get chatRefresh;

  /// No description provided for @chatThreadsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No chats yet'**
  String get chatThreadsEmpty;

  /// No description provided for @chatE2eBadge.
  ///
  /// In en, this message translates to:
  /// **'End-to-end encrypted'**
  String get chatE2eBadge;

  /// No description provided for @announcementsTitle.
  ///
  /// In en, this message translates to:
  /// **'Announcements'**
  String get announcementsTitle;

  /// No description provided for @announcementsSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Official updates from the maintainers'**
  String get announcementsSubtitle;

  /// No description provided for @announcementsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No announcements available.'**
  String get announcementsEmpty;

  /// No description provided for @announcementsRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get announcementsRefresh;

  /// No description provided for @announcementsNewAlert.
  ///
  /// In en, this message translates to:
  /// **'New announcements from the maintainers'**
  String get announcementsNewAlert;

  /// No description provided for @announcementsOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get announcementsOpen;

  /// No description provided for @announcementsOffline.
  ///
  /// In en, this message translates to:
  /// **'Cannot reach the repository: showing the last cached copy.'**
  String get announcementsOffline;

  /// No description provided for @announcementsSource.
  ///
  /// In en, this message translates to:
  /// **'Git source'**
  String get announcementsSource;

  /// No description provided for @announcementsLastSync.
  ///
  /// In en, this message translates to:
  /// **'Last check: {when}'**
  String announcementsLastSync(String when);

  /// No description provided for @announcementsMarkRead.
  ///
  /// In en, this message translates to:
  /// **'Mark as read'**
  String get announcementsMarkRead;

  /// No description provided for @chatSelectThreadHint.
  ///
  /// In en, this message translates to:
  /// **'Select a conversation to read it here.'**
  String get chatSelectThreadHint;

  /// No description provided for @chatEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'End-to-end encrypted conversations will appear here.'**
  String get chatEmptyHint;

  /// No description provided for @chatEmpty.
  ///
  /// In en, this message translates to:
  /// **'No messages yet'**
  String get chatEmpty;

  /// No description provided for @chatNoMessages.
  ///
  /// In en, this message translates to:
  /// **'No messages'**
  String get chatNoMessages;

  /// No description provided for @chatDirectMessage.
  ///
  /// In en, this message translates to:
  /// **'Direct message'**
  String get chatDirectMessage;

  /// No description provided for @chatGroup.
  ///
  /// In en, this message translates to:
  /// **'Group chat'**
  String get chatGroup;

  /// No description provided for @chatMessageDeleted.
  ///
  /// In en, this message translates to:
  /// **'Message deleted'**
  String get chatMessageDeleted;

  /// No description provided for @chatMessageEmpty.
  ///
  /// In en, this message translates to:
  /// **'Empty message'**
  String get chatMessageEmpty;

  /// No description provided for @chatEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get chatEdit;

  /// No description provided for @chatDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get chatDelete;

  /// No description provided for @chatEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit message'**
  String get chatEditTitle;

  /// No description provided for @chatDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete message'**
  String get chatDeleteTitle;

  /// No description provided for @chatSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get chatSave;

  /// No description provided for @chatNewDmTab.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get chatNewDmTab;

  /// No description provided for @chatNewGroupTab.
  ///
  /// In en, this message translates to:
  /// **'Group'**
  String get chatNewGroupTab;

  /// No description provided for @chatNewSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search mutual contacts'**
  String get chatNewSearchHint;

  /// No description provided for @chatNewMutualEmpty.
  ///
  /// In en, this message translates to:
  /// **'No mutual contacts'**
  String get chatNewMutualEmpty;

  /// No description provided for @chatNewMutualHint.
  ///
  /// In en, this message translates to:
  /// **'Follow someone and have them follow you back to start a chat.'**
  String get chatNewMutualHint;

  /// No description provided for @chatNewSortTitle.
  ///
  /// In en, this message translates to:
  /// **'Sort'**
  String get chatNewSortTitle;

  /// No description provided for @chatNewSortInteractions.
  ///
  /// In en, this message translates to:
  /// **'Interactions'**
  String get chatNewSortInteractions;

  /// No description provided for @chatNewSortAlpha.
  ///
  /// In en, this message translates to:
  /// **'A-Z'**
  String get chatNewSortAlpha;

  /// No description provided for @chatNewInteractions.
  ///
  /// In en, this message translates to:
  /// **'Interactions: {count}'**
  String chatNewInteractions(int count);

  /// No description provided for @chatNewGroupName.
  ///
  /// In en, this message translates to:
  /// **'Group name'**
  String get chatNewGroupName;

  /// No description provided for @chatNewGroupNameHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Project team'**
  String get chatNewGroupNameHint;

  /// No description provided for @chatNewCreateGroup.
  ///
  /// In en, this message translates to:
  /// **'Create group'**
  String get chatNewCreateGroup;

  /// No description provided for @chatNewSelectedCount.
  ///
  /// In en, this message translates to:
  /// **'{count} selected'**
  String chatNewSelectedCount(int count);

  /// No description provided for @chatNewGroupDefault.
  ///
  /// In en, this message translates to:
  /// **'Group'**
  String get chatNewGroupDefault;

  /// No description provided for @chatRoleOwner.
  ///
  /// In en, this message translates to:
  /// **'Owner'**
  String get chatRoleOwner;

  /// No description provided for @chatRoleAdmin.
  ///
  /// In en, this message translates to:
  /// **'Admin'**
  String get chatRoleAdmin;

  /// No description provided for @callAudio.
  ///
  /// In en, this message translates to:
  /// **'Audio call'**
  String get callAudio;

  /// No description provided for @callVideo.
  ///
  /// In en, this message translates to:
  /// **'Video call'**
  String get callVideo;

  /// No description provided for @callIncoming.
  ///
  /// In en, this message translates to:
  /// **'Incoming call'**
  String get callIncoming;

  /// No description provided for @callMissed.
  ///
  /// In en, this message translates to:
  /// **'Missed call'**
  String get callMissed;

  /// No description provided for @callMissedVideo.
  ///
  /// In en, this message translates to:
  /// **'Missed video call'**
  String get callMissedVideo;

  /// No description provided for @callIncomingVideo.
  ///
  /// In en, this message translates to:
  /// **'Video call'**
  String get callIncomingVideo;

  /// No description provided for @callIncomingAudio.
  ///
  /// In en, this message translates to:
  /// **'Audio call'**
  String get callIncomingAudio;

  /// No description provided for @callAccept.
  ///
  /// In en, this message translates to:
  /// **'Accept'**
  String get callAccept;

  /// No description provided for @callDecline.
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get callDecline;

  /// No description provided for @chatAudioNote.
  ///
  /// In en, this message translates to:
  /// **'Audio note'**
  String get chatAudioNote;

  /// No description provided for @chatVideoNote.
  ///
  /// In en, this message translates to:
  /// **'Video message'**
  String get chatVideoNote;

  /// No description provided for @chatSendNote.
  ///
  /// In en, this message translates to:
  /// **'Send note'**
  String get chatSendNote;

  /// No description provided for @voicePlay.
  ///
  /// In en, this message translates to:
  /// **'Play'**
  String get voicePlay;

  /// No description provided for @voicePause.
  ///
  /// In en, this message translates to:
  /// **'Pause'**
  String get voicePause;

  /// No description provided for @voiceResume.
  ///
  /// In en, this message translates to:
  /// **'Continue recording'**
  String get voiceResume;

  /// No description provided for @voiceListen.
  ///
  /// In en, this message translates to:
  /// **'Stop and listen'**
  String get voiceListen;

  /// No description provided for @voiceDiscard.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get voiceDiscard;

  /// No description provided for @voiceRecordFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not record. Check the microphone.'**
  String get voiceRecordFailed;

  /// No description provided for @videoRecordFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not record. Check the camera and the microphone.'**
  String get videoRecordFailed;

  /// No description provided for @callNoPermission.
  ///
  /// In en, this message translates to:
  /// **'Microphone permission denied'**
  String get callNoPermission;

  /// No description provided for @callMute.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get callMute;

  /// No description provided for @callUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get callUnmute;

  /// No description provided for @callCamera.
  ///
  /// In en, this message translates to:
  /// **'Camera'**
  String get callCamera;

  /// No description provided for @callScreenShare.
  ///
  /// In en, this message translates to:
  /// **'Share screen'**
  String get callScreenShare;

  /// No description provided for @callEnd.
  ///
  /// In en, this message translates to:
  /// **'End call'**
  String get callEnd;

  /// No description provided for @callConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get callConnecting;

  /// No description provided for @callWaiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting…'**
  String get callWaiting;

  /// No description provided for @callNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'No answer'**
  String get callNoAnswer;

  /// No description provided for @callReconnecting.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting…'**
  String get callReconnecting;

  /// No description provided for @callRinging.
  ///
  /// In en, this message translates to:
  /// **'Ringing…'**
  String get callRinging;

  /// No description provided for @callEnded.
  ///
  /// In en, this message translates to:
  /// **'Call ended'**
  String get callEnded;

  /// No description provided for @callEndedDeclined.
  ///
  /// In en, this message translates to:
  /// **'Call declined'**
  String get callEndedDeclined;

  /// No description provided for @callEndedBusy.
  ///
  /// In en, this message translates to:
  /// **'On another call'**
  String get callEndedBusy;

  /// No description provided for @callEndedLost.
  ///
  /// In en, this message translates to:
  /// **'Connection lost'**
  String get callEndedLost;

  /// No description provided for @callEndedFailed.
  ///
  /// In en, this message translates to:
  /// **'The call could not start'**
  String get callEndedFailed;

  /// No description provided for @callMicrophoneHint.
  ///
  /// In en, this message translates to:
  /// **'Check the microphone, its permission and the network, then call again.'**
  String get callMicrophoneHint;

  /// No description provided for @callReturn.
  ///
  /// In en, this message translates to:
  /// **'Return to the call'**
  String get callReturn;

  /// No description provided for @callWeakConnection.
  ///
  /// In en, this message translates to:
  /// **'Weak connection'**
  String get callWeakConnection;

  /// No description provided for @callSpeaker.
  ///
  /// In en, this message translates to:
  /// **'Speaker'**
  String get callSpeaker;

  /// No description provided for @callCameraFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not turn on the camera.'**
  String get callCameraFailed;

  /// No description provided for @callScreenShareFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not share the screen.'**
  String get callScreenShareFailed;

  /// No description provided for @chatSearchAllTitle.
  ///
  /// In en, this message translates to:
  /// **'Search chats'**
  String get chatSearchAllTitle;

  /// No description provided for @chatSearchAllHint.
  ///
  /// In en, this message translates to:
  /// **'Search all conversations'**
  String get chatSearchAllHint;

  /// No description provided for @chatSearchTooltip.
  ///
  /// In en, this message translates to:
  /// **'Search messages'**
  String get chatSearchTooltip;

  /// No description provided for @chatSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search in chat'**
  String get chatSearchHint;

  /// No description provided for @chatSearchNoResults.
  ///
  /// In en, this message translates to:
  /// **'No messages found'**
  String get chatSearchNoResults;

  /// No description provided for @chatForward.
  ///
  /// In en, this message translates to:
  /// **'Forward'**
  String get chatForward;

  /// No description provided for @chatForwardTitle.
  ///
  /// In en, this message translates to:
  /// **'Forward to…'**
  String get chatForwardTitle;

  /// No description provided for @chatForwarded.
  ///
  /// In en, this message translates to:
  /// **'Message forwarded'**
  String get chatForwarded;

  /// No description provided for @chatMediaFallback.
  ///
  /// In en, this message translates to:
  /// **'Attachment'**
  String get chatMediaFallback;

  /// No description provided for @chatPreviewPhoto.
  ///
  /// In en, this message translates to:
  /// **'Photo'**
  String get chatPreviewPhoto;

  /// No description provided for @chatPreviewVideo.
  ///
  /// In en, this message translates to:
  /// **'Video'**
  String get chatPreviewVideo;

  /// No description provided for @chatPreviewAudio.
  ///
  /// In en, this message translates to:
  /// **'Audio'**
  String get chatPreviewAudio;

  /// No description provided for @chatPreviewAttachments.
  ///
  /// In en, this message translates to:
  /// **'{count} attachments'**
  String chatPreviewAttachments(int count);

  /// No description provided for @chatNewMessage.
  ///
  /// In en, this message translates to:
  /// **'New message'**
  String get chatNewMessage;

  /// No description provided for @chatNewMessageBody.
  ///
  /// In en, this message translates to:
  /// **'You have a new message.'**
  String get chatNewMessageBody;

  /// No description provided for @chatOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get chatOpen;

  /// No description provided for @chatGif.
  ///
  /// In en, this message translates to:
  /// **'GIF'**
  String get chatGif;

  /// No description provided for @chatGifSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search GIFs…'**
  String get chatGifSearchHint;

  /// No description provided for @chatGifEmpty.
  ///
  /// In en, this message translates to:
  /// **'No GIFs found'**
  String get chatGifEmpty;

  /// No description provided for @chatGifMissingKey.
  ///
  /// In en, this message translates to:
  /// **'Add a GIF API key in Settings to enable search.'**
  String get chatGifMissingKey;

  /// No description provided for @chatEdited.
  ///
  /// In en, this message translates to:
  /// **'edited'**
  String get chatEdited;

  /// No description provided for @chatRecordingEmpty.
  ///
  /// In en, this message translates to:
  /// **'Nothing was recorded. Try again.'**
  String get chatRecordingEmpty;

  /// No description provided for @chatStatusPending.
  ///
  /// In en, this message translates to:
  /// **'Pending'**
  String get chatStatusPending;

  /// No description provided for @chatStatusQueued.
  ///
  /// In en, this message translates to:
  /// **'Queued'**
  String get chatStatusQueued;

  /// No description provided for @chatStatusSent.
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get chatStatusSent;

  /// No description provided for @chatStatusDelivered.
  ///
  /// In en, this message translates to:
  /// **'Delivered'**
  String get chatStatusDelivered;

  /// No description provided for @chatStatusSeenAll.
  ///
  /// In en, this message translates to:
  /// **'Read by everyone'**
  String get chatStatusSeenAll;

  /// No description provided for @chatStatusSeen.
  ///
  /// In en, this message translates to:
  /// **'Seen'**
  String get chatStatusSeen;

  /// No description provided for @chatReply.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get chatReply;

  /// No description provided for @chatReplyClear.
  ///
  /// In en, this message translates to:
  /// **'Cancel reply'**
  String get chatReplyClear;

  /// No description provided for @chatReplyUnknown.
  ///
  /// In en, this message translates to:
  /// **'Original message'**
  String get chatReplyUnknown;

  /// No description provided for @chatMembers.
  ///
  /// In en, this message translates to:
  /// **'Members'**
  String get chatMembers;

  /// No description provided for @chatReact.
  ///
  /// In en, this message translates to:
  /// **'React'**
  String get chatReact;

  /// No description provided for @chatDeleteThread.
  ///
  /// In en, this message translates to:
  /// **'Delete chat'**
  String get chatDeleteThread;

  /// No description provided for @chatDeleteThreadHint.
  ///
  /// In en, this message translates to:
  /// **'This chat will be removed from your device.'**
  String get chatDeleteThreadHint;

  /// No description provided for @chatDeleteGroup.
  ///
  /// In en, this message translates to:
  /// **'Delete group'**
  String get chatDeleteGroup;

  /// No description provided for @chatDeleteGroupHint.
  ///
  /// In en, this message translates to:
  /// **'The group will be deleted for every member.'**
  String get chatDeleteGroupHint;

  /// No description provided for @chatLeaveGroup.
  ///
  /// In en, this message translates to:
  /// **'Leave group'**
  String get chatLeaveGroup;

  /// No description provided for @chatLeaveGroupHint.
  ///
  /// In en, this message translates to:
  /// **'The group will remain available to the other members.'**
  String get chatLeaveGroupHint;

  /// No description provided for @chatLatest.
  ///
  /// In en, this message translates to:
  /// **'Go to the latest message'**
  String get chatLatest;

  /// No description provided for @chatMoreActions.
  ///
  /// In en, this message translates to:
  /// **'More actions'**
  String get chatMoreActions;

  /// No description provided for @chatPin.
  ///
  /// In en, this message translates to:
  /// **'Pin chat'**
  String get chatPin;

  /// No description provided for @chatUnpin.
  ///
  /// In en, this message translates to:
  /// **'Unpin chat'**
  String get chatUnpin;

  /// No description provided for @chatPinMessage.
  ///
  /// In en, this message translates to:
  /// **'Pin message'**
  String get chatPinMessage;

  /// No description provided for @chatUnpinMessage.
  ///
  /// In en, this message translates to:
  /// **'Unpin message'**
  String get chatUnpinMessage;

  /// No description provided for @chatPinned.
  ///
  /// In en, this message translates to:
  /// **'Message pinned'**
  String get chatPinned;

  /// No description provided for @chatPinnedMessage.
  ///
  /// In en, this message translates to:
  /// **'PINNED MESSAGE'**
  String get chatPinnedMessage;

  /// No description provided for @chatUnpinned.
  ///
  /// In en, this message translates to:
  /// **'Message unpinned'**
  String get chatUnpinned;

  /// No description provided for @chatInviteCopied.
  ///
  /// In en, this message translates to:
  /// **'Invite link copied'**
  String get chatInviteCopied;

  /// No description provided for @chatJoinTitle.
  ///
  /// In en, this message translates to:
  /// **'Join a group'**
  String get chatJoinTitle;

  /// No description provided for @chatJoinHint.
  ///
  /// In en, this message translates to:
  /// **'Paste the invite link (fedi3://chat/...)'**
  String get chatJoinHint;

  /// No description provided for @chatJoinAction.
  ///
  /// In en, this message translates to:
  /// **'Join'**
  String get chatJoinAction;

  /// No description provided for @chatJoinInvalid.
  ///
  /// In en, this message translates to:
  /// **'Invalid invite link'**
  String get chatJoinInvalid;

  /// No description provided for @chatTyping.
  ///
  /// In en, this message translates to:
  /// **'{name} is typing…'**
  String chatTyping(String name);

  /// No description provided for @chatTypingDirect.
  ///
  /// In en, this message translates to:
  /// **'typing…'**
  String get chatTypingDirect;

  /// No description provided for @chatTypingTwo.
  ///
  /// In en, this message translates to:
  /// **'{first} and {second} are typing…'**
  String chatTypingTwo(String first, String second);

  /// No description provided for @chatTypingMany.
  ///
  /// In en, this message translates to:
  /// **'Several people are typing…'**
  String get chatTypingMany;

  /// No description provided for @chatSeenBy.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Seen by 1 person} other{Seen by {count} people}}'**
  String chatSeenBy(int count);

  /// No description provided for @chatSeenNotYet.
  ///
  /// In en, this message translates to:
  /// **'Not seen yet'**
  String get chatSeenNotYet;

  /// No description provided for @chatSeenByNobody.
  ///
  /// In en, this message translates to:
  /// **'Nobody has seen it yet'**
  String get chatSeenByNobody;

  /// No description provided for @chatSeenAt.
  ///
  /// In en, this message translates to:
  /// **'Seen: {when}'**
  String chatSeenAt(String when);

  /// No description provided for @coreStart.
  ///
  /// In en, this message translates to:
  /// **'Start core'**
  String get coreStart;

  /// No description provided for @coreStop.
  ///
  /// In en, this message translates to:
  /// **'Stop core'**
  String get coreStop;

  /// No description provided for @timelineEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'Follow people or explore the Fediverse to fill this timeline.'**
  String get timelineEmptyHint;

  /// No description provided for @timelineEmptyFilterHint.
  ///
  /// In en, this message translates to:
  /// **'No post matches the filters in use.'**
  String get timelineEmptyFilterHint;

  /// No description provided for @listNoItems.
  ///
  /// In en, this message translates to:
  /// **'No items'**
  String get listNoItems;

  /// No description provided for @listEnd.
  ///
  /// In en, this message translates to:
  /// **'End'**
  String get listEnd;

  /// No description provided for @listLoadMore.
  ///
  /// In en, this message translates to:
  /// **'Load more'**
  String get listLoadMore;

  /// No description provided for @timelineNewPosts.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 new post}other{{count} new posts}}'**
  String timelineNewPosts(int count);

  /// No description provided for @timelineRefreshTitle.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get timelineRefreshTitle;

  /// No description provided for @timelineRefreshHint.
  ///
  /// In en, this message translates to:
  /// **'Fetch what was published while you were offline'**
  String get timelineRefreshHint;

  /// No description provided for @activityBoost.
  ///
  /// In en, this message translates to:
  /// **'Boost'**
  String get activityBoost;

  /// No description provided for @activityReply.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get activityReply;

  /// No description provided for @activityLike.
  ///
  /// In en, this message translates to:
  /// **'Like'**
  String get activityLike;

  /// No description provided for @activityReact.
  ///
  /// In en, this message translates to:
  /// **'React'**
  String get activityReact;

  /// No description provided for @activityReplyTitle.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get activityReplyTitle;

  /// No description provided for @activityReplyHint.
  ///
  /// In en, this message translates to:
  /// **'Write a reply.'**
  String get activityReplyHint;

  /// No description provided for @activityCancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get activityCancel;

  /// No description provided for @activitySend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get activitySend;

  /// No description provided for @activityUnsupported.
  ///
  /// In en, this message translates to:
  /// **'Unsupported item'**
  String get activityUnsupported;

  /// No description provided for @activityViewRaw.
  ///
  /// In en, this message translates to:
  /// **'View raw'**
  String get activityViewRaw;

  /// No description provided for @activityHideRaw.
  ///
  /// In en, this message translates to:
  /// **'Hide raw'**
  String get activityHideRaw;

  /// No description provided for @noteInReplyTo.
  ///
  /// In en, this message translates to:
  /// **'In reply to'**
  String get noteInReplyTo;

  /// No description provided for @noteBoostedBy.
  ///
  /// In en, this message translates to:
  /// **'Boosted by {name}'**
  String noteBoostedBy(String name);

  /// No description provided for @noteThreadTitle.
  ///
  /// In en, this message translates to:
  /// **'Conversation'**
  String get noteThreadTitle;

  /// No description provided for @noteLoadingThread.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get noteLoadingThread;

  /// No description provided for @noteShowReplies.
  ///
  /// In en, this message translates to:
  /// **'Show replies'**
  String get noteShowReplies;

  /// No description provided for @noteHideReplies.
  ///
  /// In en, this message translates to:
  /// **'Hide replies'**
  String get noteHideReplies;

  /// No description provided for @noteLoadingReplies.
  ///
  /// In en, this message translates to:
  /// **'Loading replies…'**
  String get noteLoadingReplies;

  /// No description provided for @noteRepliesShow.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Show 1 reply} other{Show {count} replies}}'**
  String noteRepliesShow(int count);

  /// No description provided for @noteRepliesNone.
  ///
  /// In en, this message translates to:
  /// **'No replies to show'**
  String get noteRepliesNone;

  /// No description provided for @noteInteractionsShow.
  ///
  /// In en, this message translates to:
  /// **'Show who'**
  String get noteInteractionsShow;

  /// No description provided for @noteInteractionsLocal.
  ///
  /// In en, this message translates to:
  /// **'Those known to this device'**
  String get noteInteractionsLocal;

  /// No description provided for @noteLikedBy.
  ///
  /// In en, this message translates to:
  /// **'Liked by'**
  String get noteLikedBy;

  /// No description provided for @noteBoostsOf.
  ///
  /// In en, this message translates to:
  /// **'Boosted by'**
  String get noteBoostsOf;

  /// No description provided for @noteQuotedBy.
  ///
  /// In en, this message translates to:
  /// **'Quoted by'**
  String get noteQuotedBy;

  /// No description provided for @noteOpenConversation.
  ///
  /// In en, this message translates to:
  /// **'Open the conversation'**
  String get noteOpenConversation;

  /// No description provided for @threadReplies.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =0{No replies yet} =1{1 reply} other{{count} replies}}'**
  String threadReplies(int count);

  /// No description provided for @threadOrderTooltip.
  ///
  /// In en, this message translates to:
  /// **'Order of the replies'**
  String get threadOrderTooltip;

  /// No description provided for @threadOrderOldest.
  ///
  /// In en, this message translates to:
  /// **'Oldest first'**
  String get threadOrderOldest;

  /// No description provided for @threadOrderNewest.
  ///
  /// In en, this message translates to:
  /// **'Newest first'**
  String get threadOrderNewest;

  /// No description provided for @threadLookingForReplies.
  ///
  /// In en, this message translates to:
  /// **'Looking for other replies…'**
  String get threadLookingForReplies;

  /// No description provided for @threadLookingForEarlier.
  ///
  /// In en, this message translates to:
  /// **'Looking for the earlier posts…'**
  String get threadLookingForEarlier;

  /// No description provided for @threadEarlierMissing.
  ///
  /// In en, this message translates to:
  /// **'The server of the earlier posts of this conversation is not answering now.'**
  String get threadEarlierMissing;

  /// No description provided for @threadEarlierHidden.
  ///
  /// In en, this message translates to:
  /// **'This answers a post that was deleted or is not public, so you cannot see it.'**
  String get threadEarlierHidden;

  /// No description provided for @noteInteractionsMore.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{and 1 other person, whom the server of the post does not name} other{and {count} other people, whom the server of the post does not name}}'**
  String noteInteractionsMore(int count);

  /// No description provided for @noteMoreReactions.
  ///
  /// In en, this message translates to:
  /// **'Show all the reactions'**
  String get noteMoreReactions;

  /// No description provided for @noteAuthorTag.
  ///
  /// In en, this message translates to:
  /// **'Author'**
  String get noteAuthorTag;

  /// No description provided for @threadReplyMissing.
  ///
  /// In en, this message translates to:
  /// **'This reply cannot be shown here'**
  String get threadReplyMissing;

  /// No description provided for @threadReplyMissingFrom.
  ///
  /// In en, this message translates to:
  /// **'The reply of {author} cannot be shown here'**
  String threadReplyMissingFrom(String author);

  /// No description provided for @threadOpenInBrowser.
  ///
  /// In en, this message translates to:
  /// **'Open in the browser'**
  String get threadOpenInBrowser;

  /// No description provided for @threadShowAll.
  ///
  /// In en, this message translates to:
  /// **'Show the whole conversation ({count})'**
  String threadShowAll(int count);

  /// No description provided for @noteReactionAdd.
  ///
  /// In en, this message translates to:
  /// **'Add reaction'**
  String get noteReactionAdd;

  /// No description provided for @noteContentWarning.
  ///
  /// In en, this message translates to:
  /// **'Content warning'**
  String get noteContentWarning;

  /// No description provided for @noteShowContent.
  ///
  /// In en, this message translates to:
  /// **'Show'**
  String get noteShowContent;

  /// No description provided for @noteHideContent.
  ///
  /// In en, this message translates to:
  /// **'Hide'**
  String get noteHideContent;

  /// No description provided for @noteActions.
  ///
  /// In en, this message translates to:
  /// **'Actions'**
  String get noteActions;

  /// No description provided for @noteEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get noteEdit;

  /// No description provided for @noteDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get noteDelete;

  /// No description provided for @noteDeleted.
  ///
  /// In en, this message translates to:
  /// **'Note deleted'**
  String get noteDeleted;

  /// No description provided for @noteEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit post'**
  String get noteEditTitle;

  /// No description provided for @noteEditSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get noteEditSave;

  /// No description provided for @noteEditMissingAudience.
  ///
  /// In en, this message translates to:
  /// **'Missing audience'**
  String get noteEditMissingAudience;

  /// No description provided for @noteDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete note'**
  String get noteDeleteTitle;

  /// No description provided for @noteDeleteHint.
  ///
  /// In en, this message translates to:
  /// **'Are you sure you want to delete this note?'**
  String get noteDeleteHint;

  /// No description provided for @noteDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get noteDeleteConfirm;

  /// No description provided for @noteDeleteMissingAudience.
  ///
  /// In en, this message translates to:
  /// **'Missing audience'**
  String get noteDeleteMissingAudience;

  /// No description provided for @timeAgoJustNow.
  ///
  /// In en, this message translates to:
  /// **'just now'**
  String get timeAgoJustNow;

  /// No description provided for @timeAgoMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 minute ago}other{{count} minutes ago}}'**
  String timeAgoMinutes(int count);

  /// No description provided for @timeAgoHours.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 hour ago}other{{count} hours ago}}'**
  String timeAgoHours(int count);

  /// No description provided for @timeAgoDays.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 day ago}other{{count} days ago}}'**
  String timeAgoDays(int count);

  /// No description provided for @timeAgoMonths.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 month ago}other{{count} months ago}}'**
  String timeAgoMonths(int count);

  /// No description provided for @timeAgoYears.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 year ago}other{{count} years ago}}'**
  String timeAgoYears(int count);

  /// No description provided for @timeShortMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count} min'**
  String timeShortMinutes(int count);

  /// No description provided for @timeShortHours.
  ///
  /// In en, this message translates to:
  /// **'{count} h'**
  String timeShortHours(int count);

  /// No description provided for @timeShortDays.
  ///
  /// In en, this message translates to:
  /// **'{count} d'**
  String timeShortDays(int count);

  /// No description provided for @firstRunTitle.
  ///
  /// In en, this message translates to:
  /// **'Welcome'**
  String get firstRunTitle;

  /// No description provided for @firstRunIntro.
  ///
  /// In en, this message translates to:
  /// **'Your social network, on your device. Federated, private, yours.'**
  String get firstRunIntro;

  /// No description provided for @firstRunLoginTitle.
  ///
  /// In en, this message translates to:
  /// **'I already have an account'**
  String get firstRunLoginTitle;

  /// No description provided for @firstRunLoginHint.
  ///
  /// In en, this message translates to:
  /// **'Sign in with a Fedi3 account you already set up.'**
  String get firstRunLoginHint;

  /// No description provided for @firstRunCreateTitle.
  ///
  /// In en, this message translates to:
  /// **'Create new account'**
  String get firstRunCreateTitle;

  /// No description provided for @firstRunCreateHint.
  ///
  /// In en, this message translates to:
  /// **'Set up your identity in a few seconds, we\'ll guide you step by step.'**
  String get firstRunCreateHint;

  /// No description provided for @inviteTitle.
  ///
  /// In en, this message translates to:
  /// **'Invite someone'**
  String get inviteTitle;

  /// No description provided for @inviteTileHint.
  ///
  /// In en, this message translates to:
  /// **'A link and a QR code to bring friends to Fedi3.'**
  String get inviteTileHint;

  /// No description provided for @inviteHint.
  ///
  /// In en, this message translates to:
  /// **'Whoever opens this link can install Fedi3, create an account on your relay and follow you.'**
  String get inviteHint;

  /// No description provided for @inviteUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Your account has no public relay address, so there is no link to share.'**
  String get inviteUnavailable;

  /// No description provided for @inviteRelayOutdated.
  ///
  /// In en, this message translates to:
  /// **'Your relay does not have the invitation page yet: it must be updated before you share the link.'**
  String get inviteRelayOutdated;

  /// No description provided for @inviteShare.
  ///
  /// In en, this message translates to:
  /// **'Share the invitation'**
  String get inviteShare;

  /// No description provided for @inviteShareText.
  ///
  /// In en, this message translates to:
  /// **'Join me on Fedi3: {url}'**
  String inviteShareText(String url);

  /// No description provided for @inviteHaveOne.
  ///
  /// In en, this message translates to:
  /// **'I have an invitation'**
  String get inviteHaveOne;

  /// No description provided for @inviteLinkLabel.
  ///
  /// In en, this message translates to:
  /// **'Invitation link'**
  String get inviteLinkLabel;

  /// No description provided for @inviteInvalid.
  ///
  /// In en, this message translates to:
  /// **'This is not a Fedi3 invitation.'**
  String get inviteInvalid;

  /// No description provided for @inviteContinue.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get inviteContinue;

  /// No description provided for @inviteReceived.
  ///
  /// In en, this message translates to:
  /// **'{handle} invited you'**
  String inviteReceived(String handle);

  /// No description provided for @inviteReceivedHint.
  ///
  /// In en, this message translates to:
  /// **'Create an account and find them already among the people to follow. You will use their relay, or choose another one.'**
  String get inviteReceivedHint;

  /// No description provided for @starterTitle.
  ///
  /// In en, this message translates to:
  /// **'Who to follow'**
  String get starterTitle;

  /// No description provided for @starterHint.
  ///
  /// In en, this message translates to:
  /// **'Pick a few accounts to fill your home feed. You can stop following them at any time.'**
  String get starterHint;

  /// No description provided for @starterTileHint.
  ///
  /// In en, this message translates to:
  /// **'People on your relay and lists by topic.'**
  String get starterTileHint;

  /// No description provided for @starterInvitedBy.
  ///
  /// In en, this message translates to:
  /// **'Who invited you'**
  String get starterInvitedBy;

  /// No description provided for @starterRelayPeople.
  ///
  /// In en, this message translates to:
  /// **'On your relay'**
  String get starterRelayPeople;

  /// No description provided for @starterRelayPeopleHint.
  ///
  /// In en, this message translates to:
  /// **'People who use Fedi3 near you on the network.'**
  String get starterRelayPeopleHint;

  /// No description provided for @starterSelectAll.
  ///
  /// In en, this message translates to:
  /// **'Select all'**
  String get starterSelectAll;

  /// No description provided for @starterSelectNone.
  ///
  /// In en, this message translates to:
  /// **'Select none'**
  String get starterSelectNone;

  /// No description provided for @starterFollow.
  ///
  /// In en, this message translates to:
  /// **'Follow {count}'**
  String starterFollow(int count);

  /// No description provided for @starterSkip.
  ///
  /// In en, this message translates to:
  /// **'Not now'**
  String get starterSkip;

  /// No description provided for @starterFollowed.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{You now follow 1 account} other{You now follow {count} accounts}}'**
  String starterFollowed(int count);

  /// No description provided for @starterFollowFailed.
  ///
  /// In en, this message translates to:
  /// **'Not reachable right now: {accounts}'**
  String starterFollowFailed(String accounts);

  /// No description provided for @onboardingErrClosedRelay.
  ///
  /// In en, this message translates to:
  /// **'This relay is invite-only. Choose another one, or paste the code its operator gave you above.'**
  String get onboardingErrClosedRelay;

  /// No description provided for @onboardingErrUserTaken.
  ///
  /// In en, this message translates to:
  /// **'This username is already in use on this relay. Choose another one.'**
  String get onboardingErrUserTaken;

  /// No description provided for @firstRunRelayPreviewTitle.
  ///
  /// In en, this message translates to:
  /// **'Relay network preview'**
  String get firstRunRelayPreviewTitle;

  /// No description provided for @firstRunRelayPreviewRelays.
  ///
  /// In en, this message translates to:
  /// **'Relays'**
  String get firstRunRelayPreviewRelays;

  /// No description provided for @firstRunRelayPreviewPeers.
  ///
  /// In en, this message translates to:
  /// **'Peers'**
  String get firstRunRelayPreviewPeers;

  /// No description provided for @firstRunRelayPreviewEmpty.
  ///
  /// In en, this message translates to:
  /// **'No data yet'**
  String get firstRunRelayPreviewEmpty;

  /// No description provided for @firstRunRelayPreviewError.
  ///
  /// In en, this message translates to:
  /// **'Failed to load relay preview.'**
  String get firstRunRelayPreviewError;

  /// No description provided for @relayDirectoryTitle.
  ///
  /// In en, this message translates to:
  /// **'Relay directory'**
  String get relayDirectoryTitle;

  /// No description provided for @relayDirectoryHint.
  ///
  /// In en, this message translates to:
  /// **'Relays published in relays/relays.json, ranked by the latency measured from this device.'**
  String get relayDirectoryHint;

  /// No description provided for @relayDirectoryRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get relayDirectoryRefresh;

  /// No description provided for @relayDirectoryMeasuring.
  ///
  /// In en, this message translates to:
  /// **'Measuring relay latency…'**
  String get relayDirectoryMeasuring;

  /// No description provided for @relayDirectoryEmpty.
  ///
  /// In en, this message translates to:
  /// **'No relays available'**
  String get relayDirectoryEmpty;

  /// No description provided for @relayDirectoryError.
  ///
  /// In en, this message translates to:
  /// **'Directory unavailable: {error}'**
  String relayDirectoryError(String error);

  /// No description provided for @relayDirectoryAddYours.
  ///
  /// In en, this message translates to:
  /// **'Add your relay'**
  String get relayDirectoryAddYours;

  /// No description provided for @relayDirectoryUse.
  ///
  /// In en, this message translates to:
  /// **'Use'**
  String get relayDirectoryUse;

  /// No description provided for @relayDirectoryRank.
  ///
  /// In en, this message translates to:
  /// **'#{rank}'**
  String relayDirectoryRank(int rank);

  /// No description provided for @relayDirectoryTapHint.
  ///
  /// In en, this message translates to:
  /// **'Tap a relay to use it.'**
  String get relayDirectoryTapHint;

  /// No description provided for @relayLatencyMs.
  ///
  /// In en, this message translates to:
  /// **'{ms} ms'**
  String relayLatencyMs(int ms);

  /// No description provided for @relayLatencyOffline.
  ///
  /// In en, this message translates to:
  /// **'unreachable'**
  String get relayLatencyOffline;

  /// No description provided for @relayLatencyTlsMismatch.
  ///
  /// In en, this message translates to:
  /// **'TLS host mismatch'**
  String get relayLatencyTlsMismatch;

  /// No description provided for @relayLatencyTlsCertificate.
  ///
  /// In en, this message translates to:
  /// **'invalid TLS certificate'**
  String get relayLatencyTlsCertificate;

  /// No description provided for @relayLatencyTimeout.
  ///
  /// In en, this message translates to:
  /// **'timeout'**
  String get relayLatencyTimeout;

  /// No description provided for @relayLatencyHttpError.
  ///
  /// In en, this message translates to:
  /// **'HTTP error'**
  String get relayLatencyHttpError;

  /// No description provided for @relayLatencyNetworkError.
  ///
  /// In en, this message translates to:
  /// **'network error'**
  String get relayLatencyNetworkError;

  /// No description provided for @relayLatencyMeasuredAt.
  ///
  /// In en, this message translates to:
  /// **'Measured at {time}'**
  String relayLatencyMeasuredAt(String time);

  /// No description provided for @onboardingCreateTitle.
  ///
  /// In en, this message translates to:
  /// **'Create account'**
  String get onboardingCreateTitle;

  /// No description provided for @onboardingCreateIntro.
  ///
  /// In en, this message translates to:
  /// **'Fill the required fields to create a new setup. The core will start automatically after saving.'**
  String get onboardingCreateIntro;

  /// No description provided for @onboardingLoginTitle.
  ///
  /// In en, this message translates to:
  /// **'Log in'**
  String get onboardingLoginTitle;

  /// No description provided for @onboardingLoginIntro.
  ///
  /// In en, this message translates to:
  /// **'Use a device where you are already signed in: with a QR code, or with a backup file. No keys to type.'**
  String get onboardingLoginIntro;

  /// No description provided for @onboardingImportBackup.
  ///
  /// In en, this message translates to:
  /// **'Import a backup file'**
  String get onboardingImportBackup;

  /// No description provided for @onboardingRelaySelect.
  ///
  /// In en, this message translates to:
  /// **'Relay selection'**
  String get onboardingRelaySelect;

  /// No description provided for @onboardingRelayDiscover.
  ///
  /// In en, this message translates to:
  /// **'Discover'**
  String get onboardingRelayDiscover;

  /// No description provided for @onboardingRelayDiscovering.
  ///
  /// In en, this message translates to:
  /// **'Discovering…'**
  String get onboardingRelayDiscovering;

  /// No description provided for @onboardingRelayListHint.
  ///
  /// In en, this message translates to:
  /// **'Pick a relay from the shared list or enter one manually.'**
  String get onboardingRelayListHint;

  /// No description provided for @onboardingRelayPick.
  ///
  /// In en, this message translates to:
  /// **'Select a relay'**
  String get onboardingRelayPick;

  /// No description provided for @onboardingRelayCustom.
  ///
  /// In en, this message translates to:
  /// **'Use custom relay settings'**
  String get onboardingRelayCustom;

  /// No description provided for @onboardingAdvanced.
  ///
  /// In en, this message translates to:
  /// **'Advanced settings'**
  String get onboardingAdvanced;

  /// No description provided for @onboardingRecoveryTitle.
  ///
  /// In en, this message translates to:
  /// **'Recovery key'**
  String get onboardingRecoveryTitle;

  /// No description provided for @onboardingInstanceUrl.
  ///
  /// In en, this message translates to:
  /// **'Instance URL (https://...)'**
  String get onboardingInstanceUrl;

  /// No description provided for @onboardingRecoveryCode.
  ///
  /// In en, this message translates to:
  /// **'Second code (relay token)'**
  String get onboardingRecoveryCode;

  /// No description provided for @onboardingRecoveryCodeField.
  ///
  /// In en, this message translates to:
  /// **'Recovery key'**
  String get onboardingRecoveryCodeField;

  /// No description provided for @onboardingTwoCodes.
  ///
  /// In en, this message translates to:
  /// **'I have two separate codes'**
  String get onboardingTwoCodes;

  /// No description provided for @onboardingErrSecondCode.
  ///
  /// In en, this message translates to:
  /// **'This key was created by an earlier version: also enter the second code (relay token) you saved with it.'**
  String get onboardingErrSecondCode;

  /// No description provided for @onboardingInviteCode.
  ///
  /// In en, this message translates to:
  /// **'Relay invite code'**
  String get onboardingInviteCode;

  /// No description provided for @onboardingErrInviteShort.
  ///
  /// In en, this message translates to:
  /// **'The invite code is too short (at least 16 characters).'**
  String get onboardingErrInviteShort;

  /// No description provided for @editAccountRelayToken.
  ///
  /// In en, this message translates to:
  /// **'Account token on the relay'**
  String get editAccountRelayToken;

  /// No description provided for @editAccountRelayTokenHint.
  ///
  /// In en, this message translates to:
  /// **'Created by the app. Change it only to reconnect a device the relay does not recognise.'**
  String get editAccountRelayTokenHint;

  /// No description provided for @securityInternalTokenDev.
  ///
  /// In en, this message translates to:
  /// **'For developers only. You do not need to know or save it.'**
  String get securityInternalTokenDev;

  /// No description provided for @securityShowRecoveryKey.
  ///
  /// In en, this message translates to:
  /// **'Show recovery key'**
  String get securityShowRecoveryKey;

  /// No description provided for @onboardingConnect.
  ///
  /// In en, this message translates to:
  /// **'Connect'**
  String get onboardingConnect;

  /// No description provided for @onboardingManualConfig.
  ///
  /// In en, this message translates to:
  /// **'Configure manually'**
  String get onboardingManualConfig;

  /// No description provided for @onboardingRecoveryHint.
  ///
  /// In en, this message translates to:
  /// **'Keep this key somewhere safe: you need it to get into your account from another device or after a restore. Anyone who knows it can get in as you.'**
  String get onboardingRecoveryHint;

  /// No description provided for @onboardingCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get onboardingCopy;

  /// No description provided for @composeTitle.
  ///
  /// In en, this message translates to:
  /// **'Compose'**
  String get composeTitle;

  /// No description provided for @composeCharCount.
  ///
  /// In en, this message translates to:
  /// **'{used}/{max}'**
  String composeCharCount(int used, int max);

  /// No description provided for @composeCoreNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Core not running: go to {settings} and press {start}.'**
  String composeCoreNotRunning(String settings, String start);

  /// No description provided for @composeWhatsHappening.
  ///
  /// In en, this message translates to:
  /// **'Write what you think.'**
  String get composeWhatsHappening;

  /// No description provided for @composePublic.
  ///
  /// In en, this message translates to:
  /// **'Public'**
  String get composePublic;

  /// No description provided for @composePublicHint.
  ///
  /// In en, this message translates to:
  /// **'If off: followers-only'**
  String get composePublicHint;

  /// No description provided for @backgroundServiceTitle.
  ///
  /// In en, this message translates to:
  /// **'Background notifications'**
  String get backgroundServiceTitle;

  /// No description provided for @backgroundServiceHint.
  ///
  /// In en, this message translates to:
  /// **'Messages, calls and notifications arrive while the app is closed.'**
  String get backgroundServiceHint;

  /// No description provided for @backgroundServiceRunning.
  ///
  /// In en, this message translates to:
  /// **'Service active'**
  String get backgroundServiceRunning;

  /// No description provided for @backgroundServiceIdle.
  ///
  /// In en, this message translates to:
  /// **'Service paused (app in foreground)'**
  String get backgroundServiceIdle;

  /// No description provided for @backgroundSetupTitle.
  ///
  /// In en, this message translates to:
  /// **'Don\'t miss calls and messages'**
  String get backgroundSetupTitle;

  /// No description provided for @backgroundSetupBody.
  ///
  /// In en, this message translates to:
  /// **'Android needs your permission to let Fedi3 receive calls and messages while it is closed.'**
  String get backgroundSetupBody;

  /// No description provided for @backgroundSetupNotifications.
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get backgroundSetupNotifications;

  /// No description provided for @backgroundSetupNotificationsHint.
  ///
  /// In en, this message translates to:
  /// **'Shows new messages and who is calling.'**
  String get backgroundSetupNotificationsHint;

  /// No description provided for @backgroundSetupServiceHint.
  ///
  /// In en, this message translates to:
  /// **'Waits for news while the app is closed.'**
  String get backgroundSetupServiceHint;

  /// No description provided for @backgroundSetupBattery.
  ///
  /// In en, this message translates to:
  /// **'No battery limits'**
  String get backgroundSetupBattery;

  /// No description provided for @backgroundSetupBatteryHint.
  ///
  /// In en, this message translates to:
  /// **'Calls and messages arrive at once, also with the screen off.'**
  String get backgroundSetupBatteryHint;

  /// No description provided for @backgroundSetupFullScreen.
  ///
  /// In en, this message translates to:
  /// **'Calls on the locked screen'**
  String get backgroundSetupFullScreen;

  /// No description provided for @backgroundSetupFullScreenHint.
  ///
  /// In en, this message translates to:
  /// **'A call turns the screen on and you answer without unlocking.'**
  String get backgroundSetupFullScreenHint;

  /// No description provided for @backgroundSetupAllow.
  ///
  /// In en, this message translates to:
  /// **'Allow'**
  String get backgroundSetupAllow;

  /// No description provided for @backgroundSetupDone.
  ///
  /// In en, this message translates to:
  /// **'Allowed'**
  String get backgroundSetupDone;

  /// No description provided for @backgroundNotificationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Allow notifications'**
  String get backgroundNotificationsTitle;

  /// No description provided for @backgroundNotificationsHint.
  ///
  /// In en, this message translates to:
  /// **'Android does not let Fedi3 show notifications, so you see neither messages nor calls. Tap to allow them.'**
  String get backgroundNotificationsHint;

  /// No description provided for @backgroundBatteryTitle.
  ///
  /// In en, this message translates to:
  /// **'Allow calls with the screen off'**
  String get backgroundBatteryTitle;

  /// No description provided for @backgroundBatteryHint.
  ///
  /// In en, this message translates to:
  /// **'Android limits Fedi3 to save battery, so calls and messages can arrive late. Tap to lift the limit.'**
  String get backgroundBatteryHint;

  /// No description provided for @backgroundFullScreenTitle.
  ///
  /// In en, this message translates to:
  /// **'Show calls on the locked screen'**
  String get backgroundFullScreenTitle;

  /// No description provided for @backgroundFullScreenHint.
  ///
  /// In en, this message translates to:
  /// **'Android does not let an incoming call turn the screen on. Tap to allow it.'**
  String get backgroundFullScreenHint;

  /// No description provided for @backgroundServiceNotificationBody.
  ///
  /// In en, this message translates to:
  /// **'Checking for new activity'**
  String get backgroundServiceNotificationBody;

  /// No description provided for @pushSourceTitle.
  ///
  /// In en, this message translates to:
  /// **'How news arrives'**
  String get pushSourceTitle;

  /// No description provided for @pushSourceGoogle.
  ///
  /// In en, this message translates to:
  /// **'Google'**
  String get pushSourceGoogle;

  /// No description provided for @pushSourceApp.
  ///
  /// In en, this message translates to:
  /// **'{app} (UnifiedPush)'**
  String pushSourceApp(String app);

  /// No description provided for @pushSourceDirect.
  ///
  /// In en, this message translates to:
  /// **'Direct connection'**
  String get pushSourceDirect;

  /// No description provided for @pushWorks.
  ///
  /// In en, this message translates to:
  /// **'Your phone is woken up only when something arrives. The signal does not say who wrote or what.'**
  String get pushWorks;

  /// No description provided for @pushStarting.
  ///
  /// In en, this message translates to:
  /// **'Connecting. Until then Fedi3 checks by itself.'**
  String get pushStarting;

  /// No description provided for @pushDirect.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 stays on and checks by itself. It uses more battery.'**
  String get pushDirect;

  /// No description provided for @pushNoGoogle.
  ///
  /// In en, this message translates to:
  /// **'This phone has no Google services, so Fedi3 stays on and checks by itself.'**
  String get pushNoGoogle;

  /// No description provided for @pushNoApp.
  ///
  /// In en, this message translates to:
  /// **'The app you chose is no longer installed, so Fedi3 stays on and checks by itself.'**
  String get pushNoApp;

  /// No description provided for @pushNoRelay.
  ///
  /// In en, this message translates to:
  /// **'Your relay cannot wake up the phone yet, so Fedi3 stays on and checks by itself.'**
  String get pushNoRelay;

  /// No description provided for @pushNoAccountRelay.
  ///
  /// In en, this message translates to:
  /// **'Your account uses no relay, so nothing can wake up the phone: Fedi3 stays on by itself. It uses more battery.'**
  String get pushNoAccountRelay;

  /// No description provided for @pushRefused.
  ///
  /// In en, this message translates to:
  /// **'The push service does not answer, so Fedi3 stays on and checks by itself. It tries again when you open the app.'**
  String get pushRefused;

  /// No description provided for @pushNeedsApp.
  ///
  /// In en, this message translates to:
  /// **'To use UnifiedPush, install an app such as ntfy and come back here.'**
  String get pushNeedsApp;

  /// No description provided for @composeAddMediaTitle.
  ///
  /// In en, this message translates to:
  /// **'Add media'**
  String get composeAddMediaTitle;

  /// No description provided for @composeAddMediaHint.
  ///
  /// In en, this message translates to:
  /// **'Images, videos or audio'**
  String get composeAddMediaHint;

  /// No description provided for @composeDropMediaTitle.
  ///
  /// In en, this message translates to:
  /// **'Drop your media here'**
  String get composeDropMediaTitle;

  /// No description provided for @composeDropMediaHint.
  ///
  /// In en, this message translates to:
  /// **'Images, videos or audio — or choose files'**
  String get composeDropMediaHint;

  /// No description provided for @composeChooseFiles.
  ///
  /// In en, this message translates to:
  /// **'Choose files'**
  String get composeChooseFiles;

  /// No description provided for @composeAddMediaPath.
  ///
  /// In en, this message translates to:
  /// **'Add media (path)'**
  String get composeAddMediaPath;

  /// No description provided for @replyRemoveAttachment.
  ///
  /// In en, this message translates to:
  /// **'Remove attachment'**
  String get replyRemoveAttachment;

  /// No description provided for @composeAddMedia.
  ///
  /// In en, this message translates to:
  /// **'Attach media'**
  String get composeAddMedia;

  /// No description provided for @composeDropHere.
  ///
  /// In en, this message translates to:
  /// **'Drop files to attach'**
  String get composeDropHere;

  /// No description provided for @composeClearDraft.
  ///
  /// In en, this message translates to:
  /// **'Clear draft'**
  String get composeClearDraft;

  /// No description provided for @composeDraftSaved.
  ///
  /// In en, this message translates to:
  /// **'Draft saved'**
  String get composeDraftSaved;

  /// No description provided for @composeDraftRestored.
  ///
  /// In en, this message translates to:
  /// **'Draft restored'**
  String get composeDraftRestored;

  /// No description provided for @composeDraftCleared.
  ///
  /// In en, this message translates to:
  /// **'Draft cleared'**
  String get composeDraftCleared;

  /// No description provided for @composeDraftResumeTooltip.
  ///
  /// In en, this message translates to:
  /// **'Resume draft'**
  String get composeDraftResumeTooltip;

  /// No description provided for @composeDraftDeleteTooltip.
  ///
  /// In en, this message translates to:
  /// **'Delete draft'**
  String get composeDraftDeleteTooltip;

  /// No description provided for @composeQuickHint.
  ///
  /// In en, this message translates to:
  /// **'What\'s happening in the Fediverse?'**
  String get composeQuickHint;

  /// No description provided for @translationTitle.
  ///
  /// In en, this message translates to:
  /// **'Translation'**
  String get translationTitle;

  /// No description provided for @translationHint.
  ///
  /// In en, this message translates to:
  /// **'DeepL or DeepLX settings'**
  String get translationHint;

  /// No description provided for @translationProviderLabel.
  ///
  /// In en, this message translates to:
  /// **'Provider'**
  String get translationProviderLabel;

  /// No description provided for @translationProviderDeepL.
  ///
  /// In en, this message translates to:
  /// **'DeepL'**
  String get translationProviderDeepL;

  /// No description provided for @translationProviderDeepLX.
  ///
  /// In en, this message translates to:
  /// **'DeepLX'**
  String get translationProviderDeepLX;

  /// No description provided for @translationAuthKeyLabel.
  ///
  /// In en, this message translates to:
  /// **'Auth key'**
  String get translationAuthKeyLabel;

  /// No description provided for @translationAuthKeyHint.
  ///
  /// In en, this message translates to:
  /// **'DeepL API key'**
  String get translationAuthKeyHint;

  /// No description provided for @translationUseProLabel.
  ///
  /// In en, this message translates to:
  /// **'Pro account'**
  String get translationUseProLabel;

  /// No description provided for @translationUseProHint.
  ///
  /// In en, this message translates to:
  /// **'Use api.deepl.com instead of api-free.deepl.com'**
  String get translationUseProHint;

  /// No description provided for @translationDeepLXUrlLabel.
  ///
  /// In en, this message translates to:
  /// **'DeepLX endpoint'**
  String get translationDeepLXUrlLabel;

  /// No description provided for @translationDeepLXUrlHint.
  ///
  /// In en, this message translates to:
  /// **'https://…/translate'**
  String get translationDeepLXUrlHint;

  /// No description provided for @translationDeepLHint.
  ///
  /// In en, this message translates to:
  /// **'A DeepL API key is needed. The free one is created on deepl.com, in the page of your account.'**
  String get translationDeepLHint;

  /// No description provided for @translationDeepLXHint.
  ///
  /// In en, this message translates to:
  /// **'Write the full address of your DeepLX service. The public one now asks for a personal key inside the address.'**
  String get translationDeepLXHint;

  /// No description provided for @noteTranslateSetup.
  ///
  /// In en, this message translates to:
  /// **'Translation is not set up: it needs a DeepL key or the address of a DeepLX service.'**
  String get noteTranslateSetup;

  /// No description provided for @noteTranslateRefused.
  ///
  /// In en, this message translates to:
  /// **'The translation service answered without translating. Check the key or the address in the settings.'**
  String get noteTranslateRefused;

  /// No description provided for @noteTranslateOpenSettings.
  ///
  /// In en, this message translates to:
  /// **'Translation settings'**
  String get noteTranslateOpenSettings;

  /// No description provided for @scanCameraUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The camera is not available'**
  String get scanCameraUnavailable;

  /// No description provided for @scanCameraUnavailableHint.
  ///
  /// In en, this message translates to:
  /// **'Allow Fedi3 to use the camera in the system settings, then try again.'**
  String get scanCameraUnavailableHint;

  /// No description provided for @translationTimeoutLabel.
  ///
  /// In en, this message translates to:
  /// **'Timeout'**
  String get translationTimeoutLabel;

  /// No description provided for @translationTimeoutValue.
  ///
  /// In en, this message translates to:
  /// **'{seconds, plural, one {{seconds} second} other {{seconds} seconds}}'**
  String translationTimeoutValue(int seconds);

  /// No description provided for @translationTargetLabel.
  ///
  /// In en, this message translates to:
  /// **'Target language: {lang}'**
  String translationTargetLabel(String lang);

  /// No description provided for @noteTranslate.
  ///
  /// In en, this message translates to:
  /// **'Translate'**
  String get noteTranslate;

  /// No description provided for @noteShowTranslation.
  ///
  /// In en, this message translates to:
  /// **'Show translation'**
  String get noteShowTranslation;

  /// No description provided for @noteShowOriginal.
  ///
  /// In en, this message translates to:
  /// **'Show original'**
  String get noteShowOriginal;

  /// No description provided for @noteTranslatedFrom.
  ///
  /// In en, this message translates to:
  /// **'Translated from {lang}'**
  String noteTranslatedFrom(String lang);

  /// No description provided for @noteTranslateFailed.
  ///
  /// In en, this message translates to:
  /// **'Translation failed: {error}'**
  String noteTranslateFailed(String error);

  /// No description provided for @composePost.
  ///
  /// In en, this message translates to:
  /// **'Post'**
  String get composePost;

  /// No description provided for @composeAttachments.
  ///
  /// In en, this message translates to:
  /// **'Attachments'**
  String get composeAttachments;

  /// No description provided for @composeMediaId.
  ///
  /// In en, this message translates to:
  /// **'mediaId={id}'**
  String composeMediaId(String id);

  /// No description provided for @composeFileFallback.
  ///
  /// In en, this message translates to:
  /// **'file'**
  String get composeFileFallback;

  /// No description provided for @composeMediaFilePathLabel.
  ///
  /// In en, this message translates to:
  /// **'Media file path (desktop/dev)'**
  String get composeMediaFilePathLabel;

  /// No description provided for @composeMediaFilePathHint.
  ///
  /// In en, this message translates to:
  /// **'C:\\\\path\\\\img.png or /home/user/img.png'**
  String get composeMediaFilePathHint;

  /// No description provided for @composeNotUploaded.
  ///
  /// In en, this message translates to:
  /// **'Not uploaded'**
  String get composeNotUploaded;

  /// No description provided for @composeQueuedOk.
  ///
  /// In en, this message translates to:
  /// **'OK: queued for delivery'**
  String get composeQueuedOk;

  /// No description provided for @composeErrEmptyContent.
  ///
  /// In en, this message translates to:
  /// **'ERR: empty content'**
  String get composeErrEmptyContent;

  /// No description provided for @composeErrUnableReadFile.
  ///
  /// In en, this message translates to:
  /// **'ERR: unable to read file: {error}'**
  String composeErrUnableReadFile(String error);

  /// No description provided for @composeErrUnablePickFile.
  ///
  /// In en, this message translates to:
  /// **'ERR: file picker failed: {error}'**
  String composeErrUnablePickFile(String error);

  /// No description provided for @composeErrInvalidMediaType.
  ///
  /// In en, this message translates to:
  /// **'ERR: invalid media type: {type}'**
  String composeErrInvalidMediaType(String type);

  /// No description provided for @composeErrGeneric.
  ///
  /// In en, this message translates to:
  /// **'Error: {error}'**
  String composeErrGeneric(String error);

  /// No description provided for @settingsSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search settings'**
  String get settingsSearchHint;

  /// No description provided for @settingsNothingFound.
  ///
  /// In en, this message translates to:
  /// **'No setting found'**
  String get settingsNothingFound;

  /// No description provided for @settingsPrivacySection.
  ///
  /// In en, this message translates to:
  /// **'Privacy and security'**
  String get settingsPrivacySection;

  /// No description provided for @settingsLookSection.
  ///
  /// In en, this message translates to:
  /// **'App'**
  String get settingsLookSection;

  /// No description provided for @settingsAdvanced.
  ///
  /// In en, this message translates to:
  /// **'Advanced'**
  String get settingsAdvanced;

  /// No description provided for @settingsAdvancedPageHint.
  ///
  /// In en, this message translates to:
  /// **'Server, relays, network and diagnostics'**
  String get settingsAdvancedPageHint;

  /// No description provided for @settingsAccentName.
  ///
  /// In en, this message translates to:
  /// **'Color'**
  String get settingsAccentName;

  /// No description provided for @uiEmojiPickerHint.
  ///
  /// In en, this message translates to:
  /// **'Size, columns and style'**
  String get uiEmojiPickerHint;

  /// No description provided for @settingsSaved.
  ///
  /// In en, this message translates to:
  /// **'Settings saved'**
  String get settingsSaved;

  /// No description provided for @settingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get settingsTitle;

  /// No description provided for @settingsCore.
  ///
  /// In en, this message translates to:
  /// **'Core'**
  String get settingsCore;

  /// No description provided for @settingsCoreRunning.
  ///
  /// In en, this message translates to:
  /// **'Running (handle={handle})'**
  String settingsCoreRunning(int handle);

  /// No description provided for @settingsCoreStopped.
  ///
  /// In en, this message translates to:
  /// **'Stopped'**
  String get settingsCoreStopped;

  /// No description provided for @savedTitle.
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get savedTitle;

  /// No description provided for @savedHint.
  ///
  /// In en, this message translates to:
  /// **'Available offline'**
  String get savedHint;

  /// No description provided for @savedEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'No saved posts'**
  String get savedEmptyTitle;

  /// No description provided for @savedEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'Tap the bookmark on a post to find it here.'**
  String get savedEmptyHint;

  /// No description provided for @savedRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh saved'**
  String get savedRefresh;

  /// No description provided for @settingsAccount.
  ///
  /// In en, this message translates to:
  /// **'Account'**
  String get settingsAccount;

  /// No description provided for @settingsFollowSection.
  ///
  /// In en, this message translates to:
  /// **'Follow / Unfollow'**
  String get settingsFollowSection;

  /// No description provided for @settingsActorUrlLabel.
  ///
  /// In en, this message translates to:
  /// **'Actor URL (https://...)'**
  String get settingsActorUrlLabel;

  /// No description provided for @settingsFollow.
  ///
  /// In en, this message translates to:
  /// **'Follow'**
  String get settingsFollow;

  /// No description provided for @settingsUnfollow.
  ///
  /// In en, this message translates to:
  /// **'Unfollow'**
  String get settingsUnfollow;

  /// No description provided for @settingsAdvancedDev.
  ///
  /// In en, this message translates to:
  /// **'Advanced (dev)'**
  String get settingsAdvancedDev;

  /// No description provided for @settingsAdvancedDevHint.
  ///
  /// In en, this message translates to:
  /// **'Start/Stop + migration status'**
  String get settingsAdvancedDevHint;

  /// No description provided for @profileEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Profile'**
  String get profileEditTitle;

  /// No description provided for @profileEditAction.
  ///
  /// In en, this message translates to:
  /// **'Edit profile'**
  String get profileEditAction;

  /// No description provided for @profileLoadMore.
  ///
  /// In en, this message translates to:
  /// **'Load more'**
  String get profileLoadMore;

  /// No description provided for @profileEditHint.
  ///
  /// In en, this message translates to:
  /// **'Public profile, avatar, banner, fields'**
  String get profileEditHint;

  /// No description provided for @profileDisplayName.
  ///
  /// In en, this message translates to:
  /// **'Display name'**
  String get profileDisplayName;

  /// No description provided for @profileBio.
  ///
  /// In en, this message translates to:
  /// **'Bio'**
  String get profileBio;

  /// No description provided for @profileFollowers.
  ///
  /// In en, this message translates to:
  /// **'Followers'**
  String get profileFollowers;

  /// No description provided for @profileFollowing.
  ///
  /// In en, this message translates to:
  /// **'Following'**
  String get profileFollowing;

  /// No description provided for @profileTabReplies.
  ///
  /// In en, this message translates to:
  /// **'Replies'**
  String get profileTabReplies;

  /// No description provided for @profileFollowed.
  ///
  /// In en, this message translates to:
  /// **'Following'**
  String get profileFollowed;

  /// No description provided for @profileRequested.
  ///
  /// In en, this message translates to:
  /// **'Requested'**
  String get profileRequested;

  /// No description provided for @profileMessage.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get profileMessage;

  /// No description provided for @profileUnfollowTitle.
  ///
  /// In en, this message translates to:
  /// **'Stop following {name}?'**
  String profileUnfollowTitle(String name);

  /// No description provided for @profileCopyHandle.
  ///
  /// In en, this message translates to:
  /// **'Copy address'**
  String get profileCopyHandle;

  /// No description provided for @profileHandleCopied.
  ///
  /// In en, this message translates to:
  /// **'Address copied'**
  String get profileHandleCopied;

  /// No description provided for @profileDiscardTitle.
  ///
  /// In en, this message translates to:
  /// **'Discard the changes?'**
  String get profileDiscardTitle;

  /// No description provided for @profileDiscard.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get profileDiscard;

  /// No description provided for @profileKeepEditing.
  ///
  /// In en, this message translates to:
  /// **'Keep editing'**
  String get profileKeepEditing;

  /// No description provided for @profileFieldRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove field'**
  String get profileFieldRemove;

  /// No description provided for @profileChoosePhoto.
  ///
  /// In en, this message translates to:
  /// **'Choose a photo'**
  String get profileChoosePhoto;

  /// No description provided for @profileAvatar.
  ///
  /// In en, this message translates to:
  /// **'Avatar'**
  String get profileAvatar;

  /// No description provided for @profileBanner.
  ///
  /// In en, this message translates to:
  /// **'Banner'**
  String get profileBanner;

  /// No description provided for @profileFilePathHint.
  ///
  /// In en, this message translates to:
  /// **'File path (desktop)'**
  String get profileFilePathHint;

  /// No description provided for @profileUpload.
  ///
  /// In en, this message translates to:
  /// **'Upload'**
  String get profileUpload;

  /// No description provided for @profileSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get profileSave;

  /// No description provided for @profileSavedOk.
  ///
  /// In en, this message translates to:
  /// **'Profile saved'**
  String get profileSavedOk;

  /// No description provided for @profileErrSave.
  ///
  /// In en, this message translates to:
  /// **'Save failed: {error}'**
  String profileErrSave(String error);

  /// No description provided for @profileErrUpload.
  ///
  /// In en, this message translates to:
  /// **'Upload failed: {error}'**
  String profileErrUpload(String error);

  /// No description provided for @profileErrCoreNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Core not running.'**
  String get profileErrCoreNotRunning;

  /// No description provided for @profileFieldsTitle.
  ///
  /// In en, this message translates to:
  /// **'Profile fields'**
  String get profileFieldsTitle;

  /// No description provided for @profileFieldAdd.
  ///
  /// In en, this message translates to:
  /// **'Add field'**
  String get profileFieldAdd;

  /// No description provided for @profileFieldEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit field'**
  String get profileFieldEdit;

  /// No description provided for @profileFieldName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get profileFieldName;

  /// No description provided for @profileFieldValue.
  ///
  /// In en, this message translates to:
  /// **'Value'**
  String get profileFieldValue;

  /// No description provided for @profileFieldNameEmpty.
  ///
  /// In en, this message translates to:
  /// **'(empty)'**
  String get profileFieldNameEmpty;

  /// No description provided for @privacyTitle.
  ///
  /// In en, this message translates to:
  /// **'Privacy'**
  String get privacyTitle;

  /// No description provided for @privacyHint.
  ///
  /// In en, this message translates to:
  /// **'Who can follow you, reply to you and quote you'**
  String get privacyHint;

  /// No description provided for @privacyLockedAccount.
  ///
  /// In en, this message translates to:
  /// **'Locked account (manual follow approval)'**
  String get privacyLockedAccount;

  /// No description provided for @privacyLockedAccountHint.
  ///
  /// In en, this message translates to:
  /// **'When enabled, incoming follow requests require approval.'**
  String get privacyLockedAccountHint;

  /// No description provided for @telemetrySectionTitle.
  ///
  /// In en, this message translates to:
  /// **'Diagnostics'**
  String get telemetrySectionTitle;

  /// No description provided for @telemetryEnabled.
  ///
  /// In en, this message translates to:
  /// **'Local diagnostics'**
  String get telemetryEnabled;

  /// No description provided for @telemetryEnabledHint.
  ///
  /// In en, this message translates to:
  /// **'Save diagnostic errors and performance information on this device. Nothing is uploaded automatically; you can export the log manually.'**
  String get telemetryEnabledHint;

  /// No description provided for @telemetryMonitoringEnabled.
  ///
  /// In en, this message translates to:
  /// **'Client monitoring (debug/staging)'**
  String get telemetryMonitoringEnabled;

  /// No description provided for @telemetryMonitoringHint.
  ///
  /// In en, this message translates to:
  /// **'Keep a local diagnostics log for troubleshooting.'**
  String get telemetryMonitoringHint;

  /// No description provided for @telemetryOpen.
  ///
  /// In en, this message translates to:
  /// **'Open diagnostics'**
  String get telemetryOpen;

  /// No description provided for @telemetryTitle.
  ///
  /// In en, this message translates to:
  /// **'Diagnostics'**
  String get telemetryTitle;

  /// No description provided for @telemetryRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get telemetryRefresh;

  /// No description provided for @telemetryExport.
  ///
  /// In en, this message translates to:
  /// **'Export'**
  String get telemetryExport;

  /// No description provided for @telemetryExportEmpty.
  ///
  /// In en, this message translates to:
  /// **'No diagnostics to export'**
  String get telemetryExportEmpty;

  /// No description provided for @telemetryClear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get telemetryClear;

  /// No description provided for @telemetryEmpty.
  ///
  /// In en, this message translates to:
  /// **'No diagnostics yet'**
  String get telemetryEmpty;

  /// No description provided for @securityTitle.
  ///
  /// In en, this message translates to:
  /// **'Security'**
  String get securityTitle;

  /// No description provided for @securityHint.
  ///
  /// In en, this message translates to:
  /// **'Notifications, app lock and recovery key'**
  String get securityHint;

  /// No description provided for @securityInternalToken.
  ///
  /// In en, this message translates to:
  /// **'Internal token'**
  String get securityInternalToken;

  /// No description provided for @securityInternalTokenHint.
  ///
  /// In en, this message translates to:
  /// **'Protects the link between the app and its internal engine'**
  String get securityInternalTokenHint;

  /// No description provided for @securityRegenerate.
  ///
  /// In en, this message translates to:
  /// **'Regenerate'**
  String get securityRegenerate;

  /// No description provided for @securityHintInternalEndpoints.
  ///
  /// In en, this message translates to:
  /// **'Keep this token private. If exposed, others on your network could call internal endpoints.'**
  String get securityHintInternalEndpoints;

  /// No description provided for @moderationTitle.
  ///
  /// In en, this message translates to:
  /// **'Moderation'**
  String get moderationTitle;

  /// No description provided for @moderationHintTitle.
  ///
  /// In en, this message translates to:
  /// **'Blocked and muted accounts, muted words, blocked servers'**
  String get moderationHintTitle;

  /// No description provided for @networkingTitle.
  ///
  /// In en, this message translates to:
  /// **'Networking'**
  String get networkingTitle;

  /// No description provided for @networkingHintTitle.
  ///
  /// In en, this message translates to:
  /// **'Relay, P2P, and AP relays'**
  String get networkingHintTitle;

  /// No description provided for @networkingRelay.
  ///
  /// In en, this message translates to:
  /// **'Relay public base URL'**
  String get networkingRelay;

  /// No description provided for @networkingRelayWs.
  ///
  /// In en, this message translates to:
  /// **'Relay WebSocket'**
  String get networkingRelayWs;

  /// No description provided for @networkingBind.
  ///
  /// In en, this message translates to:
  /// **'Local bind'**
  String get networkingBind;

  /// No description provided for @networkingP2p.
  ///
  /// In en, this message translates to:
  /// **'P2P'**
  String get networkingP2p;

  /// No description provided for @networkingRelaysTitle.
  ///
  /// In en, this message translates to:
  /// **'Relay discovery'**
  String get networkingRelaysTitle;

  /// No description provided for @networkingRelaysCount.
  ///
  /// In en, this message translates to:
  /// **'{count} relays known'**
  String networkingRelaysCount(int count);

  /// No description provided for @networkingRelaysEmpty.
  ///
  /// In en, this message translates to:
  /// **'No relays yet'**
  String get networkingRelaysEmpty;

  /// No description provided for @networkingRelayDirectoryTitle.
  ///
  /// In en, this message translates to:
  /// **'Shared relay directory'**
  String get networkingRelayDirectoryTitle;

  /// No description provided for @networkingRelayDirectoryHint.
  ///
  /// In en, this message translates to:
  /// **'Ranked by latency measured from this device. Refresh to probe again.'**
  String get networkingRelayDirectoryHint;

  /// No description provided for @relayAdminTitle.
  ///
  /// In en, this message translates to:
  /// **'Relay admin'**
  String get relayAdminTitle;

  /// No description provided for @relayAdminHint.
  ///
  /// In en, this message translates to:
  /// **'Manage relay users and audit'**
  String get relayAdminHint;

  /// No description provided for @relayAdminRelayWsLabel.
  ///
  /// In en, this message translates to:
  /// **'Relay WS'**
  String get relayAdminRelayWsLabel;

  /// No description provided for @relayAdminTokenLabel.
  ///
  /// In en, this message translates to:
  /// **'Admin token'**
  String get relayAdminTokenLabel;

  /// No description provided for @relayAdminTokenHint.
  ///
  /// In en, this message translates to:
  /// **'Paste admin token'**
  String get relayAdminTokenHint;

  /// No description provided for @relayAdminTokenMissing.
  ///
  /// In en, this message translates to:
  /// **'Add an admin token to use relay admin.'**
  String get relayAdminTokenMissing;

  /// No description provided for @relayAdminUsers.
  ///
  /// In en, this message translates to:
  /// **'Users'**
  String get relayAdminUsers;

  /// No description provided for @relayAdminAudit.
  ///
  /// In en, this message translates to:
  /// **'Audit'**
  String get relayAdminAudit;

  /// No description provided for @relayAdminRegister.
  ///
  /// In en, this message translates to:
  /// **'Register'**
  String get relayAdminRegister;

  /// No description provided for @relayAdminRegisterHint.
  ///
  /// In en, this message translates to:
  /// **'username (e.g. alice)'**
  String get relayAdminRegisterHint;

  /// No description provided for @relayAdminUsername.
  ///
  /// In en, this message translates to:
  /// **'Username'**
  String get relayAdminUsername;

  /// No description provided for @relayAdminGenerateToken.
  ///
  /// In en, this message translates to:
  /// **'Generate token'**
  String get relayAdminGenerateToken;

  /// No description provided for @relayAdminRotate.
  ///
  /// In en, this message translates to:
  /// **'Rotate token'**
  String get relayAdminRotate;

  /// No description provided for @relayAdminEnable.
  ///
  /// In en, this message translates to:
  /// **'Enable'**
  String get relayAdminEnable;

  /// No description provided for @relayAdminDisable.
  ///
  /// In en, this message translates to:
  /// **'Disable'**
  String get relayAdminDisable;

  /// No description provided for @relayAdminDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get relayAdminDelete;

  /// No description provided for @relayAdminAuditFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get relayAdminAuditFailed;

  /// No description provided for @relayAdminUserEnabled.
  ///
  /// In en, this message translates to:
  /// **'Enabled'**
  String get relayAdminUserEnabled;

  /// No description provided for @relayAdminUserDisabled.
  ///
  /// In en, this message translates to:
  /// **'Disabled'**
  String get relayAdminUserDisabled;

  /// No description provided for @relayAdminUserSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search users…'**
  String get relayAdminUserSearchHint;

  /// No description provided for @relayAdminDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete user {username}?'**
  String relayAdminDeleteConfirm(String username);

  /// No description provided for @relayAdminAuditExport.
  ///
  /// In en, this message translates to:
  /// **'Export audit'**
  String get relayAdminAuditExport;

  /// No description provided for @relayAdminAuditExported.
  ///
  /// In en, this message translates to:
  /// **'Audit exported: {path}'**
  String relayAdminAuditExported(String path);

  /// No description provided for @relayAdminAuditSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search audit…'**
  String get relayAdminAuditSearchHint;

  /// No description provided for @relayAdminAuditFailedOnly.
  ///
  /// In en, this message translates to:
  /// **'Failed only'**
  String get relayAdminAuditFailedOnly;

  /// No description provided for @relayAdminAuditReverse.
  ///
  /// In en, this message translates to:
  /// **'Reverse order'**
  String get relayAdminAuditReverse;

  /// No description provided for @relayAdminUsersCount.
  ///
  /// In en, this message translates to:
  /// **'Users: {count}'**
  String relayAdminUsersCount(int count);

  /// No description provided for @relayAdminUsersDisabledCount.
  ///
  /// In en, this message translates to:
  /// **'Disabled: {count}'**
  String relayAdminUsersDisabledCount(int count);

  /// No description provided for @relayAdminAuditLast.
  ///
  /// In en, this message translates to:
  /// **'Last audit'**
  String get relayAdminAuditLast;

  /// No description provided for @networkingRelaysError.
  ///
  /// In en, this message translates to:
  /// **'Relay sync failed'**
  String get networkingRelaysError;

  /// No description provided for @networkingApRelays.
  ///
  /// In en, this message translates to:
  /// **'ActivityPub relays'**
  String get networkingApRelays;

  /// No description provided for @networkingApRelaysEmpty.
  ///
  /// In en, this message translates to:
  /// **'No AP relays configured'**
  String get networkingApRelaysEmpty;

  /// No description provided for @networkingEditAccount.
  ///
  /// In en, this message translates to:
  /// **'Edit account/networking'**
  String get networkingEditAccount;

  /// No description provided for @networkingHint.
  ///
  /// In en, this message translates to:
  /// **'Some changes require restarting the core.'**
  String get networkingHint;

  /// No description provided for @backupTitle.
  ///
  /// In en, this message translates to:
  /// **'Backup'**
  String get backupTitle;

  /// No description provided for @backupHint.
  ///
  /// In en, this message translates to:
  /// **'Move your account to another device with a file'**
  String get backupHint;

  /// No description provided for @backupExportTitle.
  ///
  /// In en, this message translates to:
  /// **'Export'**
  String get backupExportTitle;

  /// No description provided for @backupExportSave.
  ///
  /// In en, this message translates to:
  /// **'Save backup file'**
  String get backupExportSave;

  /// No description provided for @backupExportCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy backup JSON'**
  String get backupExportCopy;

  /// No description provided for @backupExportOk.
  ///
  /// In en, this message translates to:
  /// **'OK: copied to clipboard'**
  String get backupExportOk;

  /// No description provided for @backupExportSaved.
  ///
  /// In en, this message translates to:
  /// **'OK: saved backup file'**
  String get backupExportSaved;

  /// No description provided for @backupImportTitle.
  ///
  /// In en, this message translates to:
  /// **'Import'**
  String get backupImportTitle;

  /// No description provided for @backupImportHint.
  ///
  /// In en, this message translates to:
  /// **'Paste a previously copied backup here.'**
  String get backupImportHint;

  /// No description provided for @backupImportApply.
  ///
  /// In en, this message translates to:
  /// **'Import now'**
  String get backupImportApply;

  /// No description provided for @backupImportFile.
  ///
  /// In en, this message translates to:
  /// **'Import from file'**
  String get backupImportFile;

  /// No description provided for @backupImportOk.
  ///
  /// In en, this message translates to:
  /// **'OK: imported (core restarted)'**
  String get backupImportOk;

  /// No description provided for @backupErr.
  ///
  /// In en, this message translates to:
  /// **'Backup error: {error}'**
  String backupErr(String error);

  /// No description provided for @statusRelay.
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get statusRelay;

  /// No description provided for @statusP2p.
  ///
  /// In en, this message translates to:
  /// **'P2P'**
  String get statusP2p;

  /// No description provided for @statusMailbox.
  ///
  /// In en, this message translates to:
  /// **'Mailbox'**
  String get statusMailbox;

  /// No description provided for @statusWebrtc.
  ///
  /// In en, this message translates to:
  /// **'WebRTC'**
  String get statusWebrtc;

  /// No description provided for @statusRelayRtt.
  ///
  /// In en, this message translates to:
  /// **'R'**
  String get statusRelayRtt;

  /// No description provided for @statusP2pRtt.
  ///
  /// In en, this message translates to:
  /// **'P'**
  String get statusP2pRtt;

  /// No description provided for @statusMailboxRtt.
  ///
  /// In en, this message translates to:
  /// **'M'**
  String get statusMailboxRtt;

  /// No description provided for @statusRelayTraffic.
  ///
  /// In en, this message translates to:
  /// **'R ↑/↓'**
  String get statusRelayTraffic;

  /// No description provided for @statusP2pTraffic.
  ///
  /// In en, this message translates to:
  /// **'P ↑/↓'**
  String get statusP2pTraffic;

  /// No description provided for @statusMailboxTraffic.
  ///
  /// In en, this message translates to:
  /// **'M ↑/↓'**
  String get statusMailboxTraffic;

  /// No description provided for @statusWebrtcTraffic.
  ///
  /// In en, this message translates to:
  /// **'W ↑/↓'**
  String get statusWebrtcTraffic;

  /// No description provided for @statusCoreStoppedShort.
  ///
  /// In en, this message translates to:
  /// **'core off'**
  String get statusCoreStoppedShort;

  /// No description provided for @statusUnknownShort.
  ///
  /// In en, this message translates to:
  /// **'?'**
  String get statusUnknownShort;

  /// No description provided for @presenceChangeTooltip.
  ///
  /// In en, this message translates to:
  /// **'Change status'**
  String get presenceChangeTooltip;

  /// No description provided for @suggestedTitle.
  ///
  /// In en, this message translates to:
  /// **'Suggested accounts'**
  String get suggestedTitle;

  /// No description provided for @suggestedHint.
  ///
  /// In en, this message translates to:
  /// **'Active people across the Fediverse you might follow'**
  String get suggestedHint;

  /// No description provided for @trendingTitle.
  ///
  /// In en, this message translates to:
  /// **'Discover'**
  String get trendingTitle;

  /// No description provided for @trendingHint.
  ///
  /// In en, this message translates to:
  /// **'Trending hashtags across the Fediverse'**
  String get trendingHint;

  /// No description provided for @presenceTitle.
  ///
  /// In en, this message translates to:
  /// **'Status'**
  String get presenceTitle;

  /// No description provided for @presenceHint.
  ///
  /// In en, this message translates to:
  /// **'Choose how you appear to others.'**
  String get presenceHint;

  /// No description provided for @presenceOnline.
  ///
  /// In en, this message translates to:
  /// **'Online'**
  String get presenceOnline;

  /// No description provided for @presenceBusy.
  ///
  /// In en, this message translates to:
  /// **'Busy'**
  String get presenceBusy;

  /// No description provided for @presenceAfk.
  ///
  /// In en, this message translates to:
  /// **'AFK'**
  String get presenceAfk;

  /// No description provided for @presenceOffline.
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get presenceOffline;

  /// No description provided for @statusConnectedShort.
  ///
  /// In en, this message translates to:
  /// **'on'**
  String get statusConnectedShort;

  /// No description provided for @statusDisconnectedShort.
  ///
  /// In en, this message translates to:
  /// **'off'**
  String get statusDisconnectedShort;

  /// No description provided for @statusNoPeersShort.
  ///
  /// In en, this message translates to:
  /// **'0/0'**
  String get statusNoPeersShort;

  /// No description provided for @settingsOk.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get settingsOk;

  /// No description provided for @settingsErr.
  ///
  /// In en, this message translates to:
  /// **'Error: {error}'**
  String settingsErr(String error);

  /// No description provided for @relaysTitle.
  ///
  /// In en, this message translates to:
  /// **'Relays'**
  String get relaysTitle;

  /// No description provided for @relaysCurrent.
  ///
  /// In en, this message translates to:
  /// **'Current relay'**
  String get relaysCurrent;

  /// No description provided for @relaysOnlineUsers.
  ///
  /// In en, this message translates to:
  /// **'Online users'**
  String get relaysOnlineUsers;

  /// No description provided for @relaysOnlinePeers.
  ///
  /// In en, this message translates to:
  /// **'Online peers'**
  String get relaysOnlinePeers;

  /// No description provided for @relaysTotalUsers.
  ///
  /// In en, this message translates to:
  /// **'Known users'**
  String get relaysTotalUsers;

  /// No description provided for @relaysPeersSeen.
  ///
  /// In en, this message translates to:
  /// **'Peers seen'**
  String get relaysPeersSeen;

  /// No description provided for @relaysRelayCount.
  ///
  /// In en, this message translates to:
  /// **'Relays in mesh'**
  String get relaysRelayCount;

  /// No description provided for @relaysViewRaw.
  ///
  /// In en, this message translates to:
  /// **'View raw telemetry'**
  String get relaysViewRaw;

  /// No description provided for @relaysTelemetry.
  ///
  /// In en, this message translates to:
  /// **'Telemetry'**
  String get relaysTelemetry;

  /// No description provided for @relaysKnown.
  ///
  /// In en, this message translates to:
  /// **'Known relays'**
  String get relaysKnown;

  /// Relative time of the last contact with a relay
  ///
  /// In en, this message translates to:
  /// **'Last seen {time}'**
  String relaysLastSeenLabel(String time);

  /// No description provided for @relaysLastSeen.
  ///
  /// In en, this message translates to:
  /// **'last_seen={ms}'**
  String relaysLastSeen(String ms);

  /// No description provided for @relaysPeersTitle.
  ///
  /// In en, this message translates to:
  /// **'Known peers'**
  String get relaysPeersTitle;

  /// No description provided for @relaysPeersSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Search peers'**
  String get relaysPeersSearchHint;

  /// No description provided for @relaysPeersEmpty.
  ///
  /// In en, this message translates to:
  /// **'No peers found'**
  String get relaysPeersEmpty;

  /// No description provided for @relaysDevices.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 device} other{{count} devices}}'**
  String relaysDevices(int count);

  /// No description provided for @relaysRecommended.
  ///
  /// In en, this message translates to:
  /// **'Recommended'**
  String get relaysRecommended;

  /// No description provided for @relaysLatency.
  ///
  /// In en, this message translates to:
  /// **'Latency: {ms} ms'**
  String relaysLatency(int ms);

  /// No description provided for @relaysCoverageTitle.
  ///
  /// In en, this message translates to:
  /// **'Search coverage'**
  String get relaysCoverageTitle;

  /// No description provided for @relaysCoverageUsers.
  ///
  /// In en, this message translates to:
  /// **'{indexed}/{total} users indexed'**
  String relaysCoverageUsers(int indexed, int total);

  /// No description provided for @relaysCoverageLast.
  ///
  /// In en, this message translates to:
  /// **'Last index: {ms}'**
  String relaysCoverageLast(String ms);

  /// No description provided for @onboardingTitle.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 setup'**
  String get onboardingTitle;

  /// No description provided for @onboardingIntro.
  ///
  /// In en, this message translates to:
  /// **'Create your local instance and connect it to a relay (for legacy compatibility).'**
  String get onboardingIntro;

  /// No description provided for @onboardingUsername.
  ///
  /// In en, this message translates to:
  /// **'Username'**
  String get onboardingUsername;

  /// No description provided for @onboardingDomain.
  ///
  /// In en, this message translates to:
  /// **'Domain (handle: user@domain)'**
  String get onboardingDomain;

  /// No description provided for @onboardingRelayPublicUrl.
  ///
  /// In en, this message translates to:
  /// **'Relay public URL (https://relay... or http://127.0.0.1:8787)'**
  String get onboardingRelayPublicUrl;

  /// No description provided for @onboardingRelayWs.
  ///
  /// In en, this message translates to:
  /// **'Relay WS (wss://... or ws://127.0.0.1:8787)'**
  String get onboardingRelayWs;

  /// No description provided for @onboardingRelayToken.
  ///
  /// In en, this message translates to:
  /// **'Relay token'**
  String get onboardingRelayToken;

  /// No description provided for @onboardingBind.
  ///
  /// In en, this message translates to:
  /// **'Local bind (host:port)'**
  String get onboardingBind;

  /// No description provided for @onboardingEnableP2p.
  ///
  /// In en, this message translates to:
  /// **'Enable P2P'**
  String get onboardingEnableP2p;

  /// No description provided for @onboardingSave.
  ///
  /// In en, this message translates to:
  /// **'Save & open app'**
  String get onboardingSave;

  /// No description provided for @onboardingRelayTokenTooShort.
  ///
  /// In en, this message translates to:
  /// **'Relay token too short (min 16 characters).'**
  String get onboardingRelayTokenTooShort;

  /// No description provided for @editAccountTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit account'**
  String get editAccountTitle;

  /// No description provided for @editAccountSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get editAccountSave;

  /// No description provided for @editAccountCoreRunningWarning.
  ///
  /// In en, this message translates to:
  /// **'Core is running: it will be stopped automatically before saving to avoid inconsistencies.'**
  String get editAccountCoreRunningWarning;

  /// No description provided for @editAccountRelayPublicUrl.
  ///
  /// In en, this message translates to:
  /// **'Relay public URL (https://relay.example.com)'**
  String get editAccountRelayPublicUrl;

  /// No description provided for @editAccountRelayWs.
  ///
  /// In en, this message translates to:
  /// **'Relay WS (wss://relay.example.com)'**
  String get editAccountRelayWs;

  /// No description provided for @devCoreTitle.
  ///
  /// In en, this message translates to:
  /// **'Dev core controls'**
  String get devCoreTitle;

  /// No description provided for @devCoreConfigSaved.
  ///
  /// In en, this message translates to:
  /// **'Config (saved)'**
  String get devCoreConfigSaved;

  /// No description provided for @devCoreStart.
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get devCoreStart;

  /// No description provided for @devCoreStop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get devCoreStop;

  /// No description provided for @devCoreFetchMigration.
  ///
  /// In en, this message translates to:
  /// **'Fetch migration status'**
  String get devCoreFetchMigration;

  /// No description provided for @devCoreVersion.
  ///
  /// In en, this message translates to:
  /// **'Core version: {version}'**
  String devCoreVersion(String version);

  /// No description provided for @devCoreNotLoaded.
  ///
  /// In en, this message translates to:
  /// **'Core not loaded: {error}'**
  String devCoreNotLoaded(String error);

  /// No description provided for @notificationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get notificationsTitle;

  /// No description provided for @notificationsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No notifications'**
  String get notificationsEmpty;

  /// No description provided for @notificationsToday.
  ///
  /// In en, this message translates to:
  /// **'Today'**
  String get notificationsToday;

  /// No description provided for @notificationsYesterday.
  ///
  /// In en, this message translates to:
  /// **'Yesterday'**
  String get notificationsYesterday;

  /// No description provided for @notificationsThisWeek.
  ///
  /// In en, this message translates to:
  /// **'This week'**
  String get notificationsThisWeek;

  /// No description provided for @notificationsEarlier.
  ///
  /// In en, this message translates to:
  /// **'Earlier'**
  String get notificationsEarlier;

  /// No description provided for @notificationsCoreNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Core not running.'**
  String get notificationsCoreNotRunning;

  /// No description provided for @notificationsGeneric.
  ///
  /// In en, this message translates to:
  /// **'Notification'**
  String get notificationsGeneric;

  /// No description provided for @notificationsFollow.
  ///
  /// In en, this message translates to:
  /// **'New follower'**
  String get notificationsFollow;

  /// No description provided for @notificationsFollowAccepted.
  ///
  /// In en, this message translates to:
  /// **'Follow accepted'**
  String get notificationsFollowAccepted;

  /// No description provided for @notificationsFollowRejected.
  ///
  /// In en, this message translates to:
  /// **'Follow rejected'**
  String get notificationsFollowRejected;

  /// No description provided for @notificationsLike.
  ///
  /// In en, this message translates to:
  /// **'Liked your post'**
  String get notificationsLike;

  /// No description provided for @notificationsReact.
  ///
  /// In en, this message translates to:
  /// **'Reacted to your post'**
  String get notificationsReact;

  /// No description provided for @notificationsBoost.
  ///
  /// In en, this message translates to:
  /// **'Boosted your post'**
  String get notificationsBoost;

  /// No description provided for @notificationsMentionOrReply.
  ///
  /// In en, this message translates to:
  /// **'Mention / reply'**
  String get notificationsMentionOrReply;

  /// No description provided for @notificationsPostNoText.
  ///
  /// In en, this message translates to:
  /// **'Post without text'**
  String get notificationsPostNoText;

  /// No description provided for @notificationsPostUnavailable.
  ///
  /// In en, this message translates to:
  /// **'This post is no longer available'**
  String get notificationsPostUnavailable;

  /// No description provided for @uiSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Appearance & language'**
  String get uiSettingsTitle;

  /// No description provided for @uiSettingsHint.
  ///
  /// In en, this message translates to:
  /// **'Theme, language, density, font size'**
  String get uiSettingsHint;

  /// No description provided for @uiLanguage.
  ///
  /// In en, this message translates to:
  /// **'Language'**
  String get uiLanguage;

  /// No description provided for @uiLanguageSystem.
  ///
  /// In en, this message translates to:
  /// **'System default'**
  String get uiLanguageSystem;

  /// No description provided for @uiTheme.
  ///
  /// In en, this message translates to:
  /// **'Theme'**
  String get uiTheme;

  /// No description provided for @uiThemeSystem.
  ///
  /// In en, this message translates to:
  /// **'System'**
  String get uiThemeSystem;

  /// No description provided for @uiThemeLight.
  ///
  /// In en, this message translates to:
  /// **'Light'**
  String get uiThemeLight;

  /// No description provided for @uiThemeDark.
  ///
  /// In en, this message translates to:
  /// **'Dark'**
  String get uiThemeDark;

  /// No description provided for @uiDensity.
  ///
  /// In en, this message translates to:
  /// **'Density'**
  String get uiDensity;

  /// No description provided for @uiDensityNormal.
  ///
  /// In en, this message translates to:
  /// **'Normal'**
  String get uiDensityNormal;

  /// No description provided for @uiDensityCompact.
  ///
  /// In en, this message translates to:
  /// **'Compact'**
  String get uiDensityCompact;

  /// No description provided for @uiAccent.
  ///
  /// In en, this message translates to:
  /// **'Accent color'**
  String get uiAccent;

  /// No description provided for @uiFontSize.
  ///
  /// In en, this message translates to:
  /// **'Font size'**
  String get uiFontSize;

  /// No description provided for @uiFontSizeHint.
  ///
  /// In en, this message translates to:
  /// **'Affects the whole app'**
  String get uiFontSizeHint;

  /// No description provided for @gifSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'GIFs'**
  String get gifSettingsTitle;

  /// No description provided for @gifSettingsHint.
  ///
  /// In en, this message translates to:
  /// **'Giphy API key'**
  String get gifSettingsHint;

  /// No description provided for @gifProviderLabel.
  ///
  /// In en, this message translates to:
  /// **'Provider'**
  String get gifProviderLabel;

  /// No description provided for @gifProviderHint.
  ///
  /// In en, this message translates to:
  /// **'Use your own API key to enable GIF search.'**
  String get gifProviderHint;

  /// No description provided for @gifProviderTenor.
  ///
  /// In en, this message translates to:
  /// **'Tenor'**
  String get gifProviderTenor;

  /// No description provided for @gifProviderGiphy.
  ///
  /// In en, this message translates to:
  /// **'Giphy'**
  String get gifProviderGiphy;

  /// No description provided for @gifApiKeyLabel.
  ///
  /// In en, this message translates to:
  /// **'API key'**
  String get gifApiKeyLabel;

  /// No description provided for @gifApiKeyHint.
  ///
  /// In en, this message translates to:
  /// **'Paste your Giphy API key'**
  String get gifApiKeyHint;

  /// No description provided for @gifSettingsDefaultHint.
  ///
  /// In en, this message translates to:
  /// **'You can use the default Giphy key for now.'**
  String get gifSettingsDefaultHint;

  /// No description provided for @gifSettingsUseDefault.
  ///
  /// In en, this message translates to:
  /// **'Use default key'**
  String get gifSettingsUseDefault;

  /// No description provided for @composeContentWarningTitle.
  ///
  /// In en, this message translates to:
  /// **'Content warning'**
  String get composeContentWarningTitle;

  /// No description provided for @composeContentWarningHint.
  ///
  /// In en, this message translates to:
  /// **'Hide content behind a warning'**
  String get composeContentWarningHint;

  /// No description provided for @composeContentWarningTextLabel.
  ///
  /// In en, this message translates to:
  /// **'Warning text'**
  String get composeContentWarningTextLabel;

  /// No description provided for @composeSensitiveMediaTitle.
  ///
  /// In en, this message translates to:
  /// **'Sensitive media'**
  String get composeSensitiveMediaTitle;

  /// No description provided for @composeSensitiveMediaHint.
  ///
  /// In en, this message translates to:
  /// **'Mark media as sensitive'**
  String get composeSensitiveMediaHint;

  /// No description provided for @composeEmojiButton.
  ///
  /// In en, this message translates to:
  /// **'Emoji'**
  String get composeEmojiButton;

  /// No description provided for @composeMfmCheatsheet.
  ///
  /// In en, this message translates to:
  /// **'MFM cheatsheet'**
  String get composeMfmCheatsheet;

  /// No description provided for @composerBlockStyle.
  ///
  /// In en, this message translates to:
  /// **'Block style'**
  String get composerBlockStyle;

  /// No description provided for @composerParagraph.
  ///
  /// In en, this message translates to:
  /// **'Paragraph'**
  String get composerParagraph;

  /// No description provided for @composerH1.
  ///
  /// In en, this message translates to:
  /// **'Heading 1'**
  String get composerH1;

  /// No description provided for @composerH2.
  ///
  /// In en, this message translates to:
  /// **'Heading 2'**
  String get composerH2;

  /// No description provided for @composerH3.
  ///
  /// In en, this message translates to:
  /// **'Heading 3'**
  String get composerH3;

  /// No description provided for @composerQuote.
  ///
  /// In en, this message translates to:
  /// **'Quote'**
  String get composerQuote;

  /// No description provided for @composerFont.
  ///
  /// In en, this message translates to:
  /// **'Font'**
  String get composerFont;

  /// No description provided for @composerSans.
  ///
  /// In en, this message translates to:
  /// **'Sans serif'**
  String get composerSans;

  /// No description provided for @composerSerif.
  ///
  /// In en, this message translates to:
  /// **'Serif'**
  String get composerSerif;

  /// No description provided for @composerMono.
  ///
  /// In en, this message translates to:
  /// **'Monospace'**
  String get composerMono;

  /// No description provided for @composerSize.
  ///
  /// In en, this message translates to:
  /// **'Size'**
  String get composerSize;

  /// No description provided for @composerSizeS.
  ///
  /// In en, this message translates to:
  /// **'Small'**
  String get composerSizeS;

  /// No description provided for @composerSizeL.
  ///
  /// In en, this message translates to:
  /// **'Large'**
  String get composerSizeL;

  /// No description provided for @composerSizeXL.
  ///
  /// In en, this message translates to:
  /// **'Extra large'**
  String get composerSizeXL;

  /// No description provided for @composerAlignLeft.
  ///
  /// In en, this message translates to:
  /// **'Align left'**
  String get composerAlignLeft;

  /// No description provided for @composerAlignCenter.
  ///
  /// In en, this message translates to:
  /// **'Center'**
  String get composerAlignCenter;

  /// No description provided for @composerAlignRight.
  ///
  /// In en, this message translates to:
  /// **'Align right'**
  String get composerAlignRight;

  /// No description provided for @composerUndo.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get composerUndo;

  /// No description provided for @composerRedo.
  ///
  /// In en, this message translates to:
  /// **'Redo'**
  String get composerRedo;

  /// No description provided for @composerEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get composerEdit;

  /// No description provided for @composerPreview.
  ///
  /// In en, this message translates to:
  /// **'Preview'**
  String get composerPreview;

  /// No description provided for @composerBold.
  ///
  /// In en, this message translates to:
  /// **'Bold'**
  String get composerBold;

  /// No description provided for @composerItalic.
  ///
  /// In en, this message translates to:
  /// **'Italic'**
  String get composerItalic;

  /// No description provided for @composerStrike.
  ///
  /// In en, this message translates to:
  /// **'Strikethrough'**
  String get composerStrike;

  /// No description provided for @composerCode.
  ///
  /// In en, this message translates to:
  /// **'Code'**
  String get composerCode;

  /// No description provided for @composerLink.
  ///
  /// In en, this message translates to:
  /// **'Link'**
  String get composerLink;

  /// No description provided for @composerBulletList.
  ///
  /// In en, this message translates to:
  /// **'Bullet list'**
  String get composerBulletList;

  /// No description provided for @composerNumberedList.
  ///
  /// In en, this message translates to:
  /// **'Numbered list'**
  String get composerNumberedList;

  /// No description provided for @composerDivider.
  ///
  /// In en, this message translates to:
  /// **'Divider'**
  String get composerDivider;

  /// No description provided for @composerEmoji.
  ///
  /// In en, this message translates to:
  /// **'Emoji'**
  String get composerEmoji;

  /// No description provided for @composerStats.
  ///
  /// In en, this message translates to:
  /// **'{words} words · {chars} characters · {minutes} min read'**
  String composerStats(int words, int chars, int minutes);

  /// No description provided for @composerPreviewMode.
  ///
  /// In en, this message translates to:
  /// **'Live preview'**
  String get composerPreviewMode;

  /// No description provided for @composerPreviewEmpty.
  ///
  /// In en, this message translates to:
  /// **'Type something to see the preview.'**
  String get composerPreviewEmpty;

  /// No description provided for @composerInsertLink.
  ///
  /// In en, this message translates to:
  /// **'Insert link'**
  String get composerInsertLink;

  /// No description provided for @composerLinkUrl.
  ///
  /// In en, this message translates to:
  /// **'URL'**
  String get composerLinkUrl;

  /// No description provided for @composerInsert.
  ///
  /// In en, this message translates to:
  /// **'Insert'**
  String get composerInsert;

  /// No description provided for @composeMfmCheatsheetTitle.
  ///
  /// In en, this message translates to:
  /// **'MFM cheatsheet'**
  String get composeMfmCheatsheetTitle;

  /// No description provided for @composeMfmCheatsheetBody.
  ///
  /// In en, this message translates to:
  /// **'**bold** -> bold\n*italic* -> italic\n~~strike~~ -> strike\n`code` -> inline code\n#tag -> hashtag\n:emoji: -> custom emoji\nLine breaks: new line'**
  String get composeMfmCheatsheetBody;

  /// No description provided for @close.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get close;

  /// No description provided for @trayShow.
  ///
  /// In en, this message translates to:
  /// **'Open Fedi3'**
  String get trayShow;

  /// No description provided for @trayQuit.
  ///
  /// In en, this message translates to:
  /// **'Quit Fedi3'**
  String get trayQuit;

  /// No description provided for @trayTooltip.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 keeps running in the background'**
  String get trayTooltip;

  /// No description provided for @trayUnread.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Fedi3: 1 unread notification} other{Fedi3: {count} unread notifications}}'**
  String trayUnread(int count);

  /// No description provided for @composeVisibilityTitle.
  ///
  /// In en, this message translates to:
  /// **'Visibility'**
  String get composeVisibilityTitle;

  /// No description provided for @composeVisibilityHint.
  ///
  /// In en, this message translates to:
  /// **'Who can see this post'**
  String get composeVisibilityHint;

  /// No description provided for @composeVisibilityPublic.
  ///
  /// In en, this message translates to:
  /// **'Public'**
  String get composeVisibilityPublic;

  /// No description provided for @composeVisibilityHome.
  ///
  /// In en, this message translates to:
  /// **'Home'**
  String get composeVisibilityHome;

  /// No description provided for @composeVisibilityFollowers.
  ///
  /// In en, this message translates to:
  /// **'Followers only'**
  String get composeVisibilityFollowers;

  /// No description provided for @composeVisibilityDirect.
  ///
  /// In en, this message translates to:
  /// **'Direct'**
  String get composeVisibilityDirect;

  /// No description provided for @composeVisibilityPublicHint.
  ///
  /// In en, this message translates to:
  /// **'Anyone, also in the public timelines'**
  String get composeVisibilityPublicHint;

  /// No description provided for @composeVisibilityHomeHint.
  ///
  /// In en, this message translates to:
  /// **'Anyone, but not in the public timelines'**
  String get composeVisibilityHomeHint;

  /// No description provided for @composeVisibilityFollowersHint.
  ///
  /// In en, this message translates to:
  /// **'Only the people who follow you'**
  String get composeVisibilityFollowersHint;

  /// No description provided for @composeVisibilityDirectOnly.
  ///
  /// In en, this message translates to:
  /// **'Only the person you name'**
  String get composeVisibilityDirectOnly;

  /// No description provided for @composeVisibilityPrivate.
  ///
  /// In en, this message translates to:
  /// **'Private, encrypted'**
  String get composeVisibilityPrivate;

  /// No description provided for @composeVisibilityFriendsHint.
  ///
  /// In en, this message translates to:
  /// **'Only the friends you chose. Encrypted, it cannot be shared'**
  String get composeVisibilityFriendsHint;

  /// No description provided for @composeVisibilityCommunityHint.
  ///
  /// In en, this message translates to:
  /// **'Only the members of this community. Encrypted'**
  String get composeVisibilityCommunityHint;

  /// No description provided for @privateTitle.
  ///
  /// In en, this message translates to:
  /// **'Private'**
  String get privateTitle;

  /// No description provided for @privateTooltip.
  ///
  /// In en, this message translates to:
  /// **'Private: friends and communities'**
  String get privateTooltip;

  /// No description provided for @privateFriends.
  ///
  /// In en, this message translates to:
  /// **'Friends'**
  String get privateFriends;

  /// No description provided for @privateCommunities.
  ///
  /// In en, this message translates to:
  /// **'Communities'**
  String get privateCommunities;

  /// No description provided for @privateCommunity.
  ///
  /// In en, this message translates to:
  /// **'Community'**
  String get privateCommunity;

  /// No description provided for @privateWrite.
  ///
  /// In en, this message translates to:
  /// **'Write'**
  String get privateWrite;

  /// No description provided for @privateWriteFriends.
  ///
  /// In en, this message translates to:
  /// **'Write to friends'**
  String get privateWriteFriends;

  /// No description provided for @privateDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get privateDelete;

  /// No description provided for @privateDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete the post?'**
  String get privateDeleteTitle;

  /// No description provided for @privateDeleteHint.
  ///
  /// In en, this message translates to:
  /// **'It also goes away for those who received it.'**
  String get privateDeleteHint;

  /// No description provided for @privateAnswerHint.
  ///
  /// In en, this message translates to:
  /// **'Write an answer'**
  String get privateAnswerHint;

  /// No description provided for @privateAnswerAuthorOnly.
  ///
  /// In en, this message translates to:
  /// **'Only the author reads your answer'**
  String get privateAnswerAuthorOnly;

  /// No description provided for @privateAnswerAllFriends.
  ///
  /// In en, this message translates to:
  /// **'All your friends read it'**
  String get privateAnswerAllFriends;

  /// No description provided for @privateAnswerCommunity.
  ///
  /// In en, this message translates to:
  /// **'The members of the community read it'**
  String get privateAnswerCommunity;

  /// No description provided for @privateAnswerOnlyTo.
  ///
  /// In en, this message translates to:
  /// **'Answer for {name} only'**
  String privateAnswerOnlyTo(String name);

  /// No description provided for @privateFriendsTitle.
  ///
  /// In en, this message translates to:
  /// **'Your friends'**
  String get privateFriendsTitle;

  /// No description provided for @privateFriendsCount.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=0{No friends chosen}=1{1 friend}other{{count} friends}}'**
  String privateFriendsCount(int count);

  /// No description provided for @privateFriendsHeaderHint.
  ///
  /// In en, this message translates to:
  /// **'Choose who reads the posts for friends'**
  String get privateFriendsHeaderHint;

  /// No description provided for @privateFriendsExplain.
  ///
  /// In en, this message translates to:
  /// **'Posts \"for friends\" reach, encrypted, only the people in this list. Nobody sees the list, not even them, and nobody is told when you change it.'**
  String get privateFriendsExplain;

  /// No description provided for @privateFriendsEmpty.
  ///
  /// In en, this message translates to:
  /// **'Add somebody who follows you to start.'**
  String get privateFriendsEmpty;

  /// No description provided for @privateFriendsAdd.
  ///
  /// In en, this message translates to:
  /// **'Add friends'**
  String get privateFriendsAdd;

  /// No description provided for @privateFriendsRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove from friends'**
  String get privateFriendsRemove;

  /// No description provided for @privateFriendsUnreachable.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 account not added: it cannot read encrypted posts}other{{count} accounts not added: they cannot read encrypted posts}}'**
  String privateFriendsUnreachable(int count);

  /// No description provided for @privateFriendsNoPosts.
  ///
  /// In en, this message translates to:
  /// **'No posts for friends yet'**
  String get privateFriendsNoPosts;

  /// No description provided for @privateFriendsNoPostsHint.
  ///
  /// In en, this message translates to:
  /// **'Here are the posts you write for your friends and those of the people who chose you as a friend.'**
  String get privateFriendsNoPostsHint;

  /// No description provided for @privateFriendOf.
  ///
  /// In en, this message translates to:
  /// **'They chose you as a friend'**
  String get privateFriendOf;

  /// No description provided for @privateFriendOfHint.
  ///
  /// In en, this message translates to:
  /// **'You receive their posts for friends. If you leave you no longer do.'**
  String get privateFriendOfHint;

  /// No description provided for @privateFriendOfLeave.
  ///
  /// In en, this message translates to:
  /// **'Leave'**
  String get privateFriendOfLeave;

  /// No description provided for @privatePickSearch.
  ///
  /// In en, this message translates to:
  /// **'Search among your followers'**
  String get privatePickSearch;

  /// No description provided for @privatePickHint.
  ///
  /// In en, this message translates to:
  /// **'You can choose who follows you and uses Fedi3: only they can read encrypted posts.'**
  String get privatePickHint;

  /// No description provided for @privatePickEmpty.
  ///
  /// In en, this message translates to:
  /// **'Nobody to add'**
  String get privatePickEmpty;

  /// No description provided for @privatePickEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'The people who follow you and use Fedi3 appear here.'**
  String get privatePickEmptyHint;

  /// No description provided for @privateCommunitiesEmpty.
  ///
  /// In en, this message translates to:
  /// **'No communities'**
  String get privateCommunitiesEmpty;

  /// No description provided for @privateCommunitiesEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'A community is a private, encrypted space: only its members read and write the posts.'**
  String get privateCommunitiesEmptyHint;

  /// No description provided for @privateCommunityNew.
  ///
  /// In en, this message translates to:
  /// **'New community'**
  String get privateCommunityNew;

  /// No description provided for @privateCommunityNewHint.
  ///
  /// In en, this message translates to:
  /// **'Name the community, then choose who to invite.'**
  String get privateCommunityNewHint;

  /// No description provided for @privateCommunityName.
  ///
  /// In en, this message translates to:
  /// **'Community name'**
  String get privateCommunityName;

  /// No description provided for @privateCommunityCreate.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get privateCommunityCreate;

  /// No description provided for @privateCommunityInvite.
  ///
  /// In en, this message translates to:
  /// **'Invite people'**
  String get privateCommunityInvite;

  /// No description provided for @privateCommunityMembers.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 member}other{{count} members}}'**
  String privateCommunityMembers(int count);

  /// No description provided for @privateCommunityOwner.
  ///
  /// In en, this message translates to:
  /// **'Created the community'**
  String get privateCommunityOwner;

  /// No description provided for @privateCommunityRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove from the community'**
  String get privateCommunityRemove;

  /// No description provided for @privateCommunityRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get privateCommunityRename;

  /// No description provided for @privateCommunityLeave.
  ///
  /// In en, this message translates to:
  /// **'Leave the community'**
  String get privateCommunityLeave;

  /// No description provided for @privateCommunityLeaveHint.
  ///
  /// In en, this message translates to:
  /// **'You will no longer receive its posts, and the ones you have will go away from this account.'**
  String get privateCommunityLeaveHint;

  /// No description provided for @privateCommunityDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete the community'**
  String get privateCommunityDelete;

  /// No description provided for @privateCommunityDeleteHint.
  ///
  /// In en, this message translates to:
  /// **'The community and its posts go away for all members.'**
  String get privateCommunityDeleteHint;

  /// No description provided for @privateCommunityNoPosts.
  ///
  /// In en, this message translates to:
  /// **'No posts yet'**
  String get privateCommunityNoPosts;

  /// No description provided for @privateCommunityNoPostsHint.
  ///
  /// In en, this message translates to:
  /// **'Write the first one: only the members will read it.'**
  String get privateCommunityNoPostsHint;

  /// No description provided for @composeFormat.
  ///
  /// In en, this message translates to:
  /// **'Text formatting'**
  String get composeFormat;

  /// No description provided for @composeMoveUp.
  ///
  /// In en, this message translates to:
  /// **'Move up'**
  String get composeMoveUp;

  /// No description provided for @composeMoveDown.
  ///
  /// In en, this message translates to:
  /// **'Move down'**
  String get composeMoveDown;

  /// No description provided for @composeRemoveMedia.
  ///
  /// In en, this message translates to:
  /// **'Remove attachment'**
  String get composeRemoveMedia;

  /// No description provided for @composeVisibilityDirectLabel.
  ///
  /// In en, this message translates to:
  /// **'Direct recipient'**
  String get composeVisibilityDirectLabel;

  /// No description provided for @composeVisibilityDirectHint.
  ///
  /// In en, this message translates to:
  /// **'@user@host or actor URL'**
  String get composeVisibilityDirectHint;

  /// No description provided for @composeVisibilityDirectMissing.
  ///
  /// In en, this message translates to:
  /// **'Direct recipient is required'**
  String get composeVisibilityDirectMissing;

  /// No description provided for @composeExpand.
  ///
  /// In en, this message translates to:
  /// **'Write a post'**
  String get composeExpand;

  /// No description provided for @composeExpandTitle.
  ///
  /// In en, this message translates to:
  /// **'Composer'**
  String get composeExpandTitle;

  /// No description provided for @uiEmojiPaletteTitle.
  ///
  /// In en, this message translates to:
  /// **'Emoji palette'**
  String get uiEmojiPaletteTitle;

  /// No description provided for @uiEmojiPaletteHint.
  ///
  /// In en, this message translates to:
  /// **'Edit quick emojis'**
  String get uiEmojiPaletteHint;

  /// No description provided for @emojiPaletteAddLabel.
  ///
  /// In en, this message translates to:
  /// **'Add emoji'**
  String get emojiPaletteAddLabel;

  /// No description provided for @emojiPaletteAddHint.
  ///
  /// In en, this message translates to:
  /// **'😀 or :shortcode:'**
  String get emojiPaletteAddHint;

  /// No description provided for @emojiPaletteAddButton.
  ///
  /// In en, this message translates to:
  /// **'Add'**
  String get emojiPaletteAddButton;

  /// No description provided for @emojiPaletteEmpty.
  ///
  /// In en, this message translates to:
  /// **'No emojis yet.'**
  String get emojiPaletteEmpty;

  /// No description provided for @emojiPickerTitle.
  ///
  /// In en, this message translates to:
  /// **'Emoji'**
  String get emojiPickerTitle;

  /// No description provided for @emojiPickerClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get emojiPickerClose;

  /// No description provided for @emojiPickerSearchLabel.
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get emojiPickerSearchLabel;

  /// No description provided for @emojiPickerSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Emoji or :shortcode:'**
  String get emojiPickerSearchHint;

  /// No description provided for @emojiPickerPalette.
  ///
  /// In en, this message translates to:
  /// **'Palette'**
  String get emojiPickerPalette;

  /// No description provided for @emojiPickerRecent.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get emojiPickerRecent;

  /// No description provided for @emojiPickerCommon.
  ///
  /// In en, this message translates to:
  /// **'Common'**
  String get emojiPickerCommon;

  /// No description provided for @emojiPickerCustom.
  ///
  /// In en, this message translates to:
  /// **'Custom emojis'**
  String get emojiPickerCustom;

  /// No description provided for @reactionPickerTitle.
  ///
  /// In en, this message translates to:
  /// **'Reactions'**
  String get reactionPickerTitle;

  /// No description provided for @reactionPickerClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get reactionPickerClose;

  /// No description provided for @reactionPickerSearchLabel.
  ///
  /// In en, this message translates to:
  /// **'Search or custom'**
  String get reactionPickerSearchLabel;

  /// No description provided for @reactionPickerSearchHint.
  ///
  /// In en, this message translates to:
  /// **'Emoji or :shortcode:'**
  String get reactionPickerSearchHint;

  /// No description provided for @reactionPickerRecent.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get reactionPickerRecent;

  /// No description provided for @reactionPickerCommon.
  ///
  /// In en, this message translates to:
  /// **'Common'**
  String get reactionPickerCommon;

  /// No description provided for @reactionPickerNoteEmojis.
  ///
  /// In en, this message translates to:
  /// **'This note emojis'**
  String get reactionPickerNoteEmojis;

  /// No description provided for @reactionPickerGlobalEmojis.
  ///
  /// In en, this message translates to:
  /// **'Global custom emojis'**
  String get reactionPickerGlobalEmojis;

  /// No description provided for @uiEmojiPickerTitle.
  ///
  /// In en, this message translates to:
  /// **'Emoji picker'**
  String get uiEmojiPickerTitle;

  /// No description provided for @uiEmojiPickerSizeLabel.
  ///
  /// In en, this message translates to:
  /// **'Size'**
  String get uiEmojiPickerSizeLabel;

  /// No description provided for @uiEmojiPickerColumnsLabel.
  ///
  /// In en, this message translates to:
  /// **'Columns'**
  String get uiEmojiPickerColumnsLabel;

  /// No description provided for @uiEmojiPickerStyleLabel.
  ///
  /// In en, this message translates to:
  /// **'Custom emoji style'**
  String get uiEmojiPickerStyleLabel;

  /// No description provided for @uiEmojiPickerStyleImage.
  ///
  /// In en, this message translates to:
  /// **'Image'**
  String get uiEmojiPickerStyleImage;

  /// No description provided for @uiEmojiPickerStyleText.
  ///
  /// In en, this message translates to:
  /// **'Text'**
  String get uiEmojiPickerStyleText;

  /// No description provided for @uiEmojiPickerPresetLabel.
  ///
  /// In en, this message translates to:
  /// **'Preset'**
  String get uiEmojiPickerPresetLabel;

  /// No description provided for @uiEmojiPickerPresetCompact.
  ///
  /// In en, this message translates to:
  /// **'Compact'**
  String get uiEmojiPickerPresetCompact;

  /// No description provided for @uiEmojiPickerPresetComfort.
  ///
  /// In en, this message translates to:
  /// **'Comfort'**
  String get uiEmojiPickerPresetComfort;

  /// No description provided for @uiEmojiPickerPresetLarge.
  ///
  /// In en, this message translates to:
  /// **'Large'**
  String get uiEmojiPickerPresetLarge;

  /// No description provided for @uiEmojiPickerPreviewLabel.
  ///
  /// In en, this message translates to:
  /// **'Preview'**
  String get uiEmojiPickerPreviewLabel;

  /// No description provided for @p2pRelayReserveLabel.
  ///
  /// In en, this message translates to:
  /// **'P2P relay reserve (multiaddr, one per line)'**
  String get p2pRelayReserveLabel;

  /// No description provided for @postDeliveryModeLabel.
  ///
  /// In en, this message translates to:
  /// **'Post delivery mode'**
  String get postDeliveryModeLabel;

  /// No description provided for @postDeliveryP2pRelay.
  ///
  /// In en, this message translates to:
  /// **'P2P + Relay (fallback after 5s)'**
  String get postDeliveryP2pRelay;

  /// No description provided for @postDeliveryP2pOnly.
  ///
  /// In en, this message translates to:
  /// **'P2P only (never relay)'**
  String get postDeliveryP2pOnly;

  /// No description provided for @webrtcSectionTitle.
  ///
  /// In en, this message translates to:
  /// **'WebRTC (ICE/TURN)'**
  String get webrtcSectionTitle;

  /// No description provided for @webrtcSectionHint.
  ///
  /// In en, this message translates to:
  /// **'Use TURN/STUN as P2P fallback (recommended)'**
  String get webrtcSectionHint;

  /// No description provided for @webrtcAutofill.
  ///
  /// In en, this message translates to:
  /// **'Auto-fill ICE from relay'**
  String get webrtcAutofill;

  /// No description provided for @conferenceBadge.
  ///
  /// In en, this message translates to:
  /// **'Media routed by the host · not end-to-end encrypted'**
  String get conferenceBadge;

  /// No description provided for @conferenceSectionTitle.
  ///
  /// In en, this message translates to:
  /// **'Scalable conferences (SFU)'**
  String get conferenceSectionTitle;

  /// No description provided for @conferenceSectionHint.
  ///
  /// In en, this message translates to:
  /// **'Group calls route media through the host instead of a full mesh: lower upload, but media is not end-to-end encrypted'**
  String get conferenceSectionHint;

  /// No description provided for @webrtcIceUrlsLabel.
  ///
  /// In en, this message translates to:
  /// **'WebRTC ICE URLs (one per line)'**
  String get webrtcIceUrlsLabel;

  /// No description provided for @webrtcIceUsernameLabel.
  ///
  /// In en, this message translates to:
  /// **'WebRTC ICE username'**
  String get webrtcIceUsernameLabel;

  /// No description provided for @webrtcIceCredentialLabel.
  ///
  /// In en, this message translates to:
  /// **'WebRTC ICE credential'**
  String get webrtcIceCredentialLabel;

  /// No description provided for @fileTypeJson.
  ///
  /// In en, this message translates to:
  /// **'JSON'**
  String get fileTypeJson;

  /// No description provided for @notificationsMarkAllRead.
  ///
  /// In en, this message translates to:
  /// **'Mark all read'**
  String get notificationsMarkAllRead;

  /// No description provided for @notificationsFilterAll.
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get notificationsFilterAll;

  /// No description provided for @notificationsFilterMentions.
  ///
  /// In en, this message translates to:
  /// **'Mentions'**
  String get notificationsFilterMentions;

  /// No description provided for @notificationsFilterReactions.
  ///
  /// In en, this message translates to:
  /// **'Reactions'**
  String get notificationsFilterReactions;

  /// No description provided for @notificationsFilterFollows.
  ///
  /// In en, this message translates to:
  /// **'Follows'**
  String get notificationsFilterFollows;

  /// No description provided for @notificationsFilterBoosts.
  ///
  /// In en, this message translates to:
  /// **'Boosts'**
  String get notificationsFilterBoosts;

  /// No description provided for @notificationsFilterLikes.
  ///
  /// In en, this message translates to:
  /// **'Likes'**
  String get notificationsFilterLikes;

  /// No description provided for @notificationsFollowedBack.
  ///
  /// In en, this message translates to:
  /// **'Followed back'**
  String get notificationsFollowedBack;

  /// No description provided for @notificationsFollowBack.
  ///
  /// In en, this message translates to:
  /// **'Follow back'**
  String get notificationsFollowBack;

  /// No description provided for @notificationsFollowBackFailed.
  ///
  /// In en, this message translates to:
  /// **'Follow back failed: {error}'**
  String notificationsFollowBackFailed(String error);

  /// No description provided for @notificationsReply.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get notificationsReply;

  /// No description provided for @timelineFiltersTooltip.
  ///
  /// In en, this message translates to:
  /// **'Filters'**
  String get timelineFiltersTooltip;

  /// No description provided for @timelineFiltersTitle.
  ///
  /// In en, this message translates to:
  /// **'Filters'**
  String get timelineFiltersTitle;

  /// No description provided for @timelineFilterMedia.
  ///
  /// In en, this message translates to:
  /// **'Media'**
  String get timelineFilterMedia;

  /// No description provided for @timelineFilterReply.
  ///
  /// In en, this message translates to:
  /// **'Reply'**
  String get timelineFilterReply;

  /// No description provided for @timelineFilterBoost.
  ///
  /// In en, this message translates to:
  /// **'Boost'**
  String get timelineFilterBoost;

  /// No description provided for @timelineFilterMention.
  ///
  /// In en, this message translates to:
  /// **'Mentions of you'**
  String get timelineFilterMention;

  /// No description provided for @mediaDownload.
  ///
  /// In en, this message translates to:
  /// **'Download'**
  String get mediaDownload;

  /// No description provided for @mediaShare.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get mediaShare;

  /// No description provided for @uiAutoplayTitle.
  ///
  /// In en, this message translates to:
  /// **'Play videos by themselves'**
  String get uiAutoplayTitle;

  /// No description provided for @uiAutoplayHint.
  ///
  /// In en, this message translates to:
  /// **'In the feed, without sound and only on Wi-Fi'**
  String get uiAutoplayHint;

  /// No description provided for @mediaAutoplayOn.
  ///
  /// In en, this message translates to:
  /// **'Autoplay on'**
  String get mediaAutoplayOn;

  /// No description provided for @mediaAutoplayOff.
  ///
  /// In en, this message translates to:
  /// **'Autoplay off'**
  String get mediaAutoplayOff;

  /// No description provided for @mediaMuted.
  ///
  /// In en, this message translates to:
  /// **'Muted'**
  String get mediaMuted;

  /// No description provided for @mediaSoundOn.
  ///
  /// In en, this message translates to:
  /// **'Sound on'**
  String get mediaSoundOn;

  /// No description provided for @mediaOpenInBrowser.
  ///
  /// In en, this message translates to:
  /// **'Open in browser'**
  String get mediaOpenInBrowser;

  /// No description provided for @mediaCannotPlay.
  ///
  /// In en, this message translates to:
  /// **'This file cannot be played here.'**
  String get mediaCannotPlay;

  /// No description provided for @mediaOnlyOnSite.
  ///
  /// In en, this message translates to:
  /// **'This video can only be watched on its site.'**
  String get mediaOnlyOnSite;

  /// No description provided for @mediaDownloaded.
  ///
  /// In en, this message translates to:
  /// **'Downloaded'**
  String get mediaDownloaded;

  /// No description provided for @mediaDownloadFailed.
  ///
  /// In en, this message translates to:
  /// **'Download failed: {error}'**
  String mediaDownloadFailed(String error);

  /// No description provided for @noteThreadMuted.
  ///
  /// In en, this message translates to:
  /// **'Thread muted'**
  String get noteThreadMuted;

  /// No description provided for @noteUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get noteUnmute;

  /// No description provided for @activityNotificationTitle.
  ///
  /// In en, this message translates to:
  /// **'New activity'**
  String get activityNotificationTitle;

  /// No description provided for @activityNotificationBody.
  ///
  /// In en, this message translates to:
  /// **'You have new activity on Fedi3.'**
  String get activityNotificationBody;

  /// No description provided for @noteMoreActions.
  ///
  /// In en, this message translates to:
  /// **'More actions'**
  String get noteMoreActions;

  /// No description provided for @noteBookmark.
  ///
  /// In en, this message translates to:
  /// **'Bookmark'**
  String get noteBookmark;

  /// No description provided for @noteUnbookmark.
  ///
  /// In en, this message translates to:
  /// **'Remove bookmark'**
  String get noteUnbookmark;

  /// No description provided for @notePin.
  ///
  /// In en, this message translates to:
  /// **'Pin'**
  String get notePin;

  /// No description provided for @noteUnpin.
  ///
  /// In en, this message translates to:
  /// **'Unpin'**
  String get noteUnpin;

  /// No description provided for @noteMute.
  ///
  /// In en, this message translates to:
  /// **'Mute thread'**
  String get noteMute;

  /// No description provided for @noteCopyLink.
  ///
  /// In en, this message translates to:
  /// **'Copy link'**
  String get noteCopyLink;

  /// No description provided for @noteLinkCopied.
  ///
  /// In en, this message translates to:
  /// **'Link copied'**
  String get noteLinkCopied;

  /// No description provided for @semanticsAvatar.
  ///
  /// In en, this message translates to:
  /// **'Avatar'**
  String get semanticsAvatar;

  /// No description provided for @semanticsMedia.
  ///
  /// In en, this message translates to:
  /// **'Media attachment'**
  String get semanticsMedia;

  /// No description provided for @onboardingErrUsername.
  ///
  /// In en, this message translates to:
  /// **'Username must be 1-64 characters: letters, digits or underscore.'**
  String get onboardingErrUsername;

  /// No description provided for @onboardingErrDomain.
  ///
  /// In en, this message translates to:
  /// **'Enter a valid domain (e.g. example.com).'**
  String get onboardingErrDomain;

  /// No description provided for @onboardingErrPublicUrl.
  ///
  /// In en, this message translates to:
  /// **'Public URL must be an absolute http(s) URL.'**
  String get onboardingErrPublicUrl;

  /// No description provided for @onboardingErrRelayWs.
  ///
  /// In en, this message translates to:
  /// **'Relay WebSocket URL must start with ws:// or wss://.'**
  String get onboardingErrRelayWs;

  /// No description provided for @onboardingErrBind.
  ///
  /// In en, this message translates to:
  /// **'Bind address must be host:port (e.g. 127.0.0.1:8788).'**
  String get onboardingErrBind;

  /// No description provided for @settingsFollowRequests.
  ///
  /// In en, this message translates to:
  /// **'Follow requests'**
  String get settingsFollowRequests;

  /// No description provided for @settingsFollowRequestsHint.
  ///
  /// In en, this message translates to:
  /// **'Approve or reject people who want to follow this locked account.'**
  String get settingsFollowRequestsHint;

  /// No description provided for @followRequestsTitle.
  ///
  /// In en, this message translates to:
  /// **'Follow requests'**
  String get followRequestsTitle;

  /// No description provided for @followRequestsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No pending requests.'**
  String get followRequestsEmpty;

  /// No description provided for @followRequestsApprove.
  ///
  /// In en, this message translates to:
  /// **'Approve'**
  String get followRequestsApprove;

  /// No description provided for @followRequestsReject.
  ///
  /// In en, this message translates to:
  /// **'Reject'**
  String get followRequestsReject;

  /// No description provided for @followRequestsApproved.
  ///
  /// In en, this message translates to:
  /// **'Approved {handle}'**
  String followRequestsApproved(String handle);

  /// No description provided for @followRequestsRejected.
  ///
  /// In en, this message translates to:
  /// **'Rejected {handle}'**
  String followRequestsRejected(String handle);

  /// No description provided for @followRequestsLoadFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not load follow requests: {error}'**
  String followRequestsLoadFailed(String error);

  /// No description provided for @followRequestsCoreStopped.
  ///
  /// In en, this message translates to:
  /// **'Start the core to see follow requests.'**
  String get followRequestsCoreStopped;

  /// No description provided for @networkingDiscoveryTitle.
  ///
  /// In en, this message translates to:
  /// **'Peer discovery'**
  String get networkingDiscoveryTitle;

  /// No description provided for @networkingPublicDiscovery.
  ///
  /// In en, this message translates to:
  /// **'Use the public IPFS network for discovery'**
  String get networkingPublicDiscovery;

  /// No description provided for @networkingPublicDiscoveryHint.
  ///
  /// In en, this message translates to:
  /// **'Additional bootstrap and peer discovery. Fedi3 messages are not stored in IPFS.'**
  String get networkingPublicDiscoveryHint;

  /// No description provided for @networkingPeerExchange.
  ///
  /// In en, this message translates to:
  /// **'Remember peers and exchange signed contacts'**
  String get networkingPeerExchange;

  /// No description provided for @networkingPeerExchangeHint.
  ///
  /// In en, this message translates to:
  /// **'Reconnect known peers and help the Fedi3 network grow. Public contact announcements expose network addresses.'**
  String get networkingPeerExchangeHint;

  /// No description provided for @networkingBootstrapLabel.
  ///
  /// In en, this message translates to:
  /// **'Independent Fedi3 bootstrap nodes'**
  String get networkingBootstrapLabel;

  /// No description provided for @networkingBootstrapHint.
  ///
  /// In en, this message translates to:
  /// **'One libp2p multiaddress per line. Changes restart the local core.'**
  String get networkingBootstrapHint;

  /// No description provided for @profileImagesTitle.
  ///
  /// In en, this message translates to:
  /// **'Profile images'**
  String get profileImagesTitle;

  /// No description provided for @profileImageDropHint.
  ///
  /// In en, this message translates to:
  /// **'Drop an image here or click to choose one'**
  String get profileImageDropHint;

  /// No description provided for @profilePasteImage.
  ///
  /// In en, this message translates to:
  /// **'Paste image'**
  String get profilePasteImage;

  /// No description provided for @profileRemoveImage.
  ///
  /// In en, this message translates to:
  /// **'Remove image'**
  String get profileRemoveImage;

  /// No description provided for @profileDetailsTitle.
  ///
  /// In en, this message translates to:
  /// **'Profile details'**
  String get profileDetailsTitle;

  /// No description provided for @backupScopeWarning.
  ///
  /// In en, this message translates to:
  /// **'The file opens your account on another device: it holds your settings and the keys of your account, encrypted with a passphrase. Whoever has both the file and the passphrase can use your account, so keep them apart. Messages and media are not included: they arrive from your other devices.'**
  String get backupScopeWarning;

  /// No description provided for @backupPassphrase.
  ///
  /// In en, this message translates to:
  /// **'Passphrase (at least 12 characters)'**
  String get backupPassphrase;

  /// No description provided for @configRecoveryTitle.
  ///
  /// In en, this message translates to:
  /// **'Configuration unavailable'**
  String get configRecoveryTitle;

  /// No description provided for @credentialsUnavailableHint.
  ///
  /// In en, this message translates to:
  /// **'The credential store of the system does not answer. Close and reopen Fedi3, then press Retry. Your existing configuration is preserved.'**
  String get credentialsUnavailableHint;

  /// No description provided for @keyringUnavailableHint.
  ///
  /// In en, this message translates to:
  /// **'Unlock your system keyring, then Retry. Linux requires libsecret and an active Secret Service (GNOME Keyring or KWallet). Your existing configuration is preserved.'**
  String get keyringUnavailableHint;

  /// No description provided for @corruptConfigHint.
  ///
  /// In en, this message translates to:
  /// **'The configuration and its backup could not be read. Restore a valid copy of the file, then Retry. Existing data is preserved.'**
  String get corruptConfigHint;

  /// No description provided for @clientUpdatesTitle.
  ///
  /// In en, this message translates to:
  /// **'Client updates'**
  String get clientUpdatesTitle;

  /// No description provided for @clientUpdatesHint.
  ///
  /// In en, this message translates to:
  /// **'Check official releases. Downloads are verified before installation.'**
  String get clientUpdatesHint;

  /// No description provided for @clientUpdatesCheck.
  ///
  /// In en, this message translates to:
  /// **'Check for updates'**
  String get clientUpdatesCheck;

  /// No description provided for @clientUpdatesAvailable.
  ///
  /// In en, this message translates to:
  /// **'Version {version} is available'**
  String clientUpdatesAvailable(String version);

  /// No description provided for @clientUpdatesVersion.
  ///
  /// In en, this message translates to:
  /// **'Installed version: {version}'**
  String clientUpdatesVersion(String version);

  /// No description provided for @clientUpdatesCurrent.
  ///
  /// In en, this message translates to:
  /// **'No newer stable release is available.'**
  String get clientUpdatesCurrent;

  /// No description provided for @clientUpdatesRelease.
  ///
  /// In en, this message translates to:
  /// **'View release'**
  String get clientUpdatesRelease;

  /// No description provided for @clientUpdatesDownload.
  ///
  /// In en, this message translates to:
  /// **'Download verified update'**
  String get clientUpdatesDownload;

  /// No description provided for @clientUpdatesVerified.
  ///
  /// In en, this message translates to:
  /// **'Download complete. SHA256 verified.'**
  String get clientUpdatesVerified;

  /// No description provided for @clientUpdatesManual.
  ///
  /// In en, this message translates to:
  /// **'Close Fedi3 before replacing the installed application with the new package. Keep your profile data. On mobile, use your installation source or store.'**
  String get clientUpdatesManual;

  /// No description provided for @clientUpdatesInstall.
  ///
  /// In en, this message translates to:
  /// **'Install AppImage update'**
  String get clientUpdatesInstall;

  /// No description provided for @clientUpdatesFolder.
  ///
  /// In en, this message translates to:
  /// **'Open download folder'**
  String get clientUpdatesFolder;

  /// No description provided for @clientUpdatesRestart.
  ///
  /// In en, this message translates to:
  /// **'Update installed. Close and reopen Fedi3 to use it. The previous AppImage is saved with the .previous suffix.'**
  String get clientUpdatesRestart;

  /// No description provided for @chatGroupCreated.
  ///
  /// In en, this message translates to:
  /// **'Group created'**
  String get chatGroupCreated;

  /// No description provided for @chatGroupRenamed.
  ///
  /// In en, this message translates to:
  /// **'Group renamed'**
  String get chatGroupRenamed;

  /// No description provided for @chatMemberAdded.
  ///
  /// In en, this message translates to:
  /// **'Member added'**
  String get chatMemberAdded;

  /// No description provided for @chatMemberRemoved.
  ///
  /// In en, this message translates to:
  /// **'Member removed'**
  String get chatMemberRemoved;

  /// No description provided for @chatMemberLeft.
  ///
  /// In en, this message translates to:
  /// **'Member left'**
  String get chatMemberLeft;

  /// No description provided for @chatThreadDeleted.
  ///
  /// In en, this message translates to:
  /// **'Chat deleted'**
  String get chatThreadDeleted;

  /// No description provided for @chatSendFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not send: {error}'**
  String chatSendFailed(String error);

  /// No description provided for @retry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get retry;

  /// No description provided for @audioSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Audio'**
  String get audioSettingsTitle;

  /// No description provided for @audioSettingsHint.
  ///
  /// In en, this message translates to:
  /// **'Choose the microphone and audio output used by calls on this PC, then test them.'**
  String get audioSettingsHint;

  /// No description provided for @audioInputTitle.
  ///
  /// In en, this message translates to:
  /// **'Microphone'**
  String get audioInputTitle;

  /// No description provided for @audioInputHint.
  ///
  /// In en, this message translates to:
  /// **'Audio source for calls.'**
  String get audioInputHint;

  /// No description provided for @audioOutputTitle.
  ///
  /// In en, this message translates to:
  /// **'Audio output'**
  String get audioOutputTitle;

  /// No description provided for @audioOutputHint.
  ///
  /// In en, this message translates to:
  /// **'Headphones or speakers for calls.'**
  String get audioOutputHint;

  /// No description provided for @audioSystemDefault.
  ///
  /// In en, this message translates to:
  /// **'System default'**
  String get audioSystemDefault;

  /// No description provided for @audioDeviceMissing.
  ///
  /// In en, this message translates to:
  /// **'Device unavailable (the default will be used)'**
  String get audioDeviceMissing;

  /// No description provided for @audioNoDevices.
  ///
  /// In en, this message translates to:
  /// **'No devices detected.'**
  String get audioNoDevices;

  /// No description provided for @audioRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh list'**
  String get audioRefresh;

  /// No description provided for @audioTestMic.
  ///
  /// In en, this message translates to:
  /// **'Test microphone'**
  String get audioTestMic;

  /// No description provided for @audioStopTest.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get audioStopTest;

  /// No description provided for @audioTestMicHint.
  ///
  /// In en, this message translates to:
  /// **'Records 5 seconds with the chosen microphone and plays it back on the chosen output.'**
  String get audioTestMicHint;

  /// No description provided for @audioDefaultMicHint.
  ///
  /// In en, this message translates to:
  /// **'The recorder cannot reach the chosen device: using the default.'**
  String get audioDefaultMicHint;

  /// No description provided for @audioTestOutput.
  ///
  /// In en, this message translates to:
  /// **'Play test tone'**
  String get audioTestOutput;

  /// No description provided for @audioTestOutputHint.
  ///
  /// In en, this message translates to:
  /// **'Plays a sound on the chosen output without changing the system audio.'**
  String get audioTestOutputHint;

  /// No description provided for @audioAppliedHint.
  ///
  /// In en, this message translates to:
  /// **'Changes apply to the next calls. When a device is unavailable, the call uses the default.'**
  String get audioAppliedHint;

  /// No description provided for @audioScreenShareHint.
  ///
  /// In en, this message translates to:
  /// **'During screen sharing, system audio is captured from the default output. If no call output is chosen, the app moves the call to another device so the other side does not hear its own voice.'**
  String get audioScreenShareHint;

  /// No description provided for @callSwitchCamera.
  ///
  /// In en, this message translates to:
  /// **'Switch camera'**
  String get callSwitchCamera;

  /// No description provided for @callSwitchCameraFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not switch the camera.'**
  String get callSwitchCameraFailed;

  /// No description provided for @onboardingLoginWithQr.
  ///
  /// In en, this message translates to:
  /// **'Log in with QR'**
  String get onboardingLoginWithQr;

  /// No description provided for @pairingTitle.
  ///
  /// In en, this message translates to:
  /// **'Link another device'**
  String get pairingTitle;

  /// No description provided for @pairingIntro.
  ///
  /// In en, this message translates to:
  /// **'On the other device open Log in → Log in with QR. A phone scans this code; for a computer, scan the code it shows. Do not create another account.'**
  String get pairingIntro;

  /// No description provided for @pairingRegenerate.
  ///
  /// In en, this message translates to:
  /// **'New code'**
  String get pairingRegenerate;

  /// No description provided for @pairingWaiting.
  ///
  /// In en, this message translates to:
  /// **'QR ready. Scan it with the device you want to link.'**
  String get pairingWaiting;

  /// No description provided for @pairingPreparing.
  ///
  /// In en, this message translates to:
  /// **'Preparing the QR code…'**
  String get pairingPreparing;

  /// No description provided for @pairingLoginFirst.
  ///
  /// In en, this message translates to:
  /// **'Log in on this device first.'**
  String get pairingLoginFirst;

  /// No description provided for @pairingExpired.
  ///
  /// In en, this message translates to:
  /// **'The pairing code expired. Generate a new one.'**
  String get pairingExpired;

  /// No description provided for @pairingInvalidUrl.
  ///
  /// In en, this message translates to:
  /// **'This account has no relay configured, so QR login is unavailable.'**
  String get pairingInvalidUrl;

  /// No description provided for @pairingError.
  ///
  /// In en, this message translates to:
  /// **'Could not prepare the QR code: {error}'**
  String pairingError(String error);

  /// No description provided for @syncTitle.
  ///
  /// In en, this message translates to:
  /// **'Copying your account'**
  String get syncTitle;

  /// No description provided for @syncIntro.
  ///
  /// In en, this message translates to:
  /// **'Your profile, chats and notifications are coming to this device. Fedi3 opens by itself when everything is here.'**
  String get syncIntro;

  /// No description provided for @syncStepAccount.
  ///
  /// In en, this message translates to:
  /// **'Profile, contacts and notifications'**
  String get syncStepAccount;

  /// No description provided for @syncStepChat.
  ///
  /// In en, this message translates to:
  /// **'Chats and watched stories'**
  String get syncStepChat;

  /// No description provided for @syncStepHistory.
  ///
  /// In en, this message translates to:
  /// **'Older chats from your other devices'**
  String get syncStepHistory;

  /// No description provided for @syncSecondsLeft.
  ///
  /// In en, this message translates to:
  /// **'About {count} seconds left'**
  String syncSecondsLeft(int count);

  /// No description provided for @syncMinutesLeft.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, one{About 1 minute left} other{About {count} minutes left}}'**
  String syncMinutesLeft(int count);

  /// No description provided for @syncRelayUnreachable.
  ///
  /// In en, this message translates to:
  /// **'The relay is not answering. Trying again by itself.'**
  String get syncRelayUnreachable;

  /// No description provided for @syncOpenNow.
  ///
  /// In en, this message translates to:
  /// **'Open Fedi3 now'**
  String get syncOpenNow;

  /// No description provided for @syncOpenNowHint.
  ///
  /// In en, this message translates to:
  /// **'The rest arrives while you use it, without alerts for what is old.'**
  String get syncOpenNowHint;

  /// No description provided for @linkDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Log in with QR'**
  String get linkDeviceTitle;

  /// No description provided for @linkDeviceIntro.
  ///
  /// In en, this message translates to:
  /// **'Scan the QR code shown by the device that is already logged in to this account.'**
  String get linkDeviceIntro;

  /// No description provided for @linkDeviceExpired.
  ///
  /// In en, this message translates to:
  /// **'This code expired. Ask the logged-in device for a new one.'**
  String get linkDeviceExpired;

  /// No description provided for @linkDeviceInvalidCode.
  ///
  /// In en, this message translates to:
  /// **'This is not a Fedi3 pairing code.'**
  String get linkDeviceInvalidCode;

  /// No description provided for @linkDeviceError.
  ///
  /// In en, this message translates to:
  /// **'Could not log in: {error}'**
  String linkDeviceError(String error);

  /// No description provided for @loginOtherIdentity.
  ///
  /// In en, this message translates to:
  /// **'This device already holds the data of another identity with the same username, for example from an old installation. Nothing was changed. You can set that data aside and try again: it is only renamed, never deleted.'**
  String get loginOtherIdentity;

  /// No description provided for @loginSetAsideRetry.
  ///
  /// In en, this message translates to:
  /// **'Set the old data aside and try again'**
  String get loginSetAsideRetry;

  /// No description provided for @settingsLinkDevice.
  ///
  /// In en, this message translates to:
  /// **'Link a new device'**
  String get settingsLinkDevice;

  /// No description provided for @settingsLinkDeviceHint.
  ///
  /// In en, this message translates to:
  /// **'Add this account to another phone or computer.'**
  String get settingsLinkDeviceHint;

  /// No description provided for @networkingDeviceSync.
  ///
  /// In en, this message translates to:
  /// **'Sync activity across devices'**
  String get networkingDeviceSync;

  /// No description provided for @networkingDeviceSyncHint.
  ///
  /// In en, this message translates to:
  /// **'Replicate chats, receipts and call signalling to every linked client of this account.'**
  String get networkingDeviceSyncHint;

  /// No description provided for @pairingAuthenticationRejected.
  ///
  /// In en, this message translates to:
  /// **'The relay rejected this device’s account token. This screen creates a QR; to scan the QR shown on your PC, use Login → Log in with QR on the phone. Keep existing account data and use a device that is already connected to generate the code.'**
  String get pairingAuthenticationRejected;

  /// No description provided for @statsTitle.
  ///
  /// In en, this message translates to:
  /// **'Stats for nerds'**
  String get statsTitle;

  /// No description provided for @statsCodec.
  ///
  /// In en, this message translates to:
  /// **'Codec'**
  String get statsCodec;

  /// No description provided for @statsResolution.
  ///
  /// In en, this message translates to:
  /// **'Resolution'**
  String get statsResolution;

  /// No description provided for @statsFps.
  ///
  /// In en, this message translates to:
  /// **'Frame rate'**
  String get statsFps;

  /// No description provided for @statsBitrate.
  ///
  /// In en, this message translates to:
  /// **'Bitrate'**
  String get statsBitrate;

  /// No description provided for @statsBuffer.
  ///
  /// In en, this message translates to:
  /// **'Buffer'**
  String get statsBuffer;

  /// No description provided for @statsLatency.
  ///
  /// In en, this message translates to:
  /// **'Latency'**
  String get statsLatency;

  /// No description provided for @statsJitter.
  ///
  /// In en, this message translates to:
  /// **'Jitter'**
  String get statsJitter;

  /// No description provided for @statsLoss.
  ///
  /// In en, this message translates to:
  /// **'Packet loss'**
  String get statsLoss;

  /// No description provided for @statsRoute.
  ///
  /// In en, this message translates to:
  /// **'Route'**
  String get statsRoute;

  /// No description provided for @statsRouteDirect.
  ///
  /// In en, this message translates to:
  /// **'Direct P2P'**
  String get statsRouteDirect;

  /// No description provided for @statsRouteNat.
  ///
  /// In en, this message translates to:
  /// **'P2P through NAT'**
  String get statsRouteNat;

  /// No description provided for @statsRouteRelay.
  ///
  /// In en, this message translates to:
  /// **'TURN relay'**
  String get statsRouteRelay;

  /// No description provided for @statsPeers.
  ///
  /// In en, this message translates to:
  /// **'Peers'**
  String get statsPeers;

  /// No description provided for @statsWaiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting for data…'**
  String get statsWaiting;

  /// No description provided for @liveNoViewers.
  ///
  /// In en, this message translates to:
  /// **'Nobody is watching yet.'**
  String get liveNoViewers;

  /// No description provided for @liveChatHint.
  ///
  /// In en, this message translates to:
  /// **'Add a comment…'**
  String get liveChatHint;

  /// No description provided for @liveViewersTitle.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 viewer}other{{count} viewers}}'**
  String liveViewersTitle(int count);

  /// No description provided for @liveGoLive.
  ///
  /// In en, this message translates to:
  /// **'Go live'**
  String get liveGoLive;

  /// No description provided for @liveBadge.
  ///
  /// In en, this message translates to:
  /// **'LIVE'**
  String get liveBadge;

  /// No description provided for @liveYourLive.
  ///
  /// In en, this message translates to:
  /// **'Your live'**
  String get liveYourLive;

  /// No description provided for @liveOwnThisDevice.
  ///
  /// In en, this message translates to:
  /// **'You\'re live from this device. Open Fedi3 on another device to watch it.'**
  String get liveOwnThisDevice;

  /// No description provided for @callOnOtherDevice.
  ///
  /// In en, this message translates to:
  /// **'On a call on another device: {title}'**
  String callOnOtherDevice(String title);

  /// No description provided for @liveTitleHint.
  ///
  /// In en, this message translates to:
  /// **'Add a title (optional)'**
  String get liveTitleHint;

  /// No description provided for @liveFollowersOnly.
  ///
  /// In en, this message translates to:
  /// **'Only my followers can watch'**
  String get liveFollowersOnly;

  /// No description provided for @liveStart.
  ///
  /// In en, this message translates to:
  /// **'Start live'**
  String get liveStart;

  /// No description provided for @liveEnd.
  ///
  /// In en, this message translates to:
  /// **'End'**
  String get liveEnd;

  /// No description provided for @liveEndConfirm.
  ///
  /// In en, this message translates to:
  /// **'End the live for everyone?'**
  String get liveEndConfirm;

  /// No description provided for @liveJoined.
  ///
  /// In en, this message translates to:
  /// **'joined'**
  String get liveJoined;

  /// No description provided for @liveConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get liveConnecting;

  /// No description provided for @liveFull.
  ///
  /// In en, this message translates to:
  /// **'This live is full.'**
  String get liveFull;

  /// No description provided for @liveForbidden.
  ///
  /// In en, this message translates to:
  /// **'Only followers can watch this live.'**
  String get liveForbidden;

  /// No description provided for @liveHostLost.
  ///
  /// In en, this message translates to:
  /// **'The connection with the broadcaster was lost.'**
  String get liveHostLost;

  /// No description provided for @liveCameraError.
  ///
  /// In en, this message translates to:
  /// **'Camera or microphone not available.'**
  String get liveCameraError;

  /// No description provided for @liveSwitchCamera.
  ///
  /// In en, this message translates to:
  /// **'Switch camera'**
  String get liveSwitchCamera;

  /// No description provided for @liveSourceCamera.
  ///
  /// In en, this message translates to:
  /// **'Camera'**
  String get liveSourceCamera;

  /// No description provided for @liveSourceScreen.
  ///
  /// In en, this message translates to:
  /// **'Screen + camera'**
  String get liveSourceScreen;

  /// No description provided for @liveScreenError.
  ///
  /// In en, this message translates to:
  /// **'Screen capture is not available.'**
  String get liveScreenError;

  /// No description provided for @livePipShowHide.
  ///
  /// In en, this message translates to:
  /// **'Show or hide the camera'**
  String get livePipShowHide;

  /// No description provided for @livePipRound.
  ///
  /// In en, this message translates to:
  /// **'Round camera'**
  String get livePipRound;

  /// No description provided for @livePipSquare.
  ///
  /// In en, this message translates to:
  /// **'Square camera'**
  String get livePipSquare;

  /// No description provided for @livePipHint.
  ///
  /// In en, this message translates to:
  /// **'Drag the camera anywhere'**
  String get livePipHint;

  /// No description provided for @liveStartFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not start the live: {error}'**
  String liveStartFailed(String error);

  /// No description provided for @liveIsLive.
  ///
  /// In en, this message translates to:
  /// **'{name} is live'**
  String liveIsLive(String name);

  /// No description provided for @liveSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get liveSend;

  /// No description provided for @liveWatchFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not open the live: {error}'**
  String liveWatchFailed(String error);

  /// No description provided for @navReels.
  ///
  /// In en, this message translates to:
  /// **'Reels'**
  String get navReels;

  /// No description provided for @reelsTitle.
  ///
  /// In en, this message translates to:
  /// **'Reels'**
  String get reelsTitle;

  /// No description provided for @reelsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No reels yet'**
  String get reelsEmpty;

  /// No description provided for @reelsEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'Reels from the people you follow and from the network show up here.'**
  String get reelsEmptyHint;

  /// No description provided for @reelsCreate.
  ///
  /// In en, this message translates to:
  /// **'Create a reel'**
  String get reelsCreate;

  /// No description provided for @reelsLike.
  ///
  /// In en, this message translates to:
  /// **'Like'**
  String get reelsLike;

  /// No description provided for @reelsComments.
  ///
  /// In en, this message translates to:
  /// **'Comments'**
  String get reelsComments;

  /// No description provided for @commentsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No comments yet'**
  String get commentsEmpty;

  /// No description provided for @commentsHint.
  ///
  /// In en, this message translates to:
  /// **'Add a comment…'**
  String get commentsHint;

  /// No description provided for @reelsPosition.
  ///
  /// In en, this message translates to:
  /// **'Position in the video'**
  String get reelsPosition;

  /// No description provided for @reelsShare.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get reelsShare;

  /// No description provided for @reelsMore.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get reelsMore;

  /// No description provided for @reelsMute.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get reelsMute;

  /// No description provided for @reelsUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get reelsUnmute;

  /// No description provided for @reelsFollow.
  ///
  /// In en, this message translates to:
  /// **'Follow'**
  String get reelsFollow;

  /// No description provided for @reelsCopyLink.
  ///
  /// In en, this message translates to:
  /// **'Copy link'**
  String get reelsCopyLink;

  /// No description provided for @reelsViewProfile.
  ///
  /// In en, this message translates to:
  /// **'View profile'**
  String get reelsViewProfile;

  /// No description provided for @reelsShowSensitive.
  ///
  /// In en, this message translates to:
  /// **'Show'**
  String get reelsShowSensitive;

  /// No description provided for @createTitle.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get createTitle;

  /// No description provided for @createPost.
  ///
  /// In en, this message translates to:
  /// **'Post'**
  String get createPost;

  /// No description provided for @createPostHint.
  ///
  /// In en, this message translates to:
  /// **'Text, photos and videos in the feed'**
  String get createPostHint;

  /// No description provided for @createStory.
  ///
  /// In en, this message translates to:
  /// **'Story'**
  String get createStory;

  /// No description provided for @createStoryHint.
  ///
  /// In en, this message translates to:
  /// **'Visible for 24 hours'**
  String get createStoryHint;

  /// No description provided for @createReel.
  ///
  /// In en, this message translates to:
  /// **'Reel'**
  String get createReel;

  /// No description provided for @createReelHint.
  ///
  /// In en, this message translates to:
  /// **'Vertical video for the Reels feed'**
  String get createReelHint;

  /// No description provided for @createLive.
  ///
  /// In en, this message translates to:
  /// **'Live'**
  String get createLive;

  /// No description provided for @createLiveHint.
  ///
  /// In en, this message translates to:
  /// **'Broadcast now to your followers'**
  String get createLiveHint;

  /// No description provided for @createMobileOnly.
  ///
  /// In en, this message translates to:
  /// **'Stories and reels are published from the phone app.'**
  String get createMobileOnly;

  /// No description provided for @storyReplyHint.
  ///
  /// In en, this message translates to:
  /// **'Send a message…'**
  String get storyReplyHint;

  /// No description provided for @storyReplySent.
  ///
  /// In en, this message translates to:
  /// **'Message sent'**
  String get storyReplySent;

  /// No description provided for @storyLike.
  ///
  /// In en, this message translates to:
  /// **'Like'**
  String get storyLike;

  /// No description provided for @storySeenBy.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=0{No views yet}other{Seen by {views}}}'**
  String storySeenBy(int count, String views);

  /// No description provided for @storyViewers.
  ///
  /// In en, this message translates to:
  /// **'Viewers'**
  String get storyViewers;

  /// No description provided for @storyViewersHint.
  ///
  /// In en, this message translates to:
  /// **'The people who watch your story appear here. Only you can see them.'**
  String get storyViewersHint;

  /// No description provided for @storyMessageViewer.
  ///
  /// In en, this message translates to:
  /// **'Send a message'**
  String get storyMessageViewer;

  /// No description provided for @reelsViews.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 view}other{{views} views}}'**
  String reelsViews(int count, String views);

  /// No description provided for @liveReplayBadge.
  ///
  /// In en, this message translates to:
  /// **'REPLAY'**
  String get liveReplayBadge;

  /// No description provided for @liveEndedTitle.
  ///
  /// In en, this message translates to:
  /// **'Your live has ended'**
  String get liveEndedTitle;

  /// No description provided for @liveReplayShare.
  ///
  /// In en, this message translates to:
  /// **'Share to story'**
  String get liveReplayShare;

  /// No description provided for @liveReplayDiscard.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get liveReplayDiscard;

  /// No description provided for @liveReplayDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get liveReplayDone;

  /// No description provided for @liveReplaySaved.
  ///
  /// In en, this message translates to:
  /// **'The live is in your story'**
  String get liveReplaySaved;

  /// No description provided for @liveReplayNoRecording.
  ///
  /// In en, this message translates to:
  /// **'This device could not record the live.'**
  String get liveReplayNoRecording;

  /// No description provided for @storyReplyTo.
  ///
  /// In en, this message translates to:
  /// **'Reply to {name}…'**
  String storyReplyTo(String name);

  /// No description provided for @liveReplayInfo.
  ///
  /// In en, this message translates to:
  /// **'{minutes} min · {megabytes} MB, with comments and reactions. It stays in your story for 24 hours.'**
  String liveReplayInfo(int minutes, int megabytes);

  /// No description provided for @liveReplayUploading.
  ///
  /// In en, this message translates to:
  /// **'Saving to your story… {done}/{total}'**
  String liveReplayUploading(int done, int total);

  /// No description provided for @liveReplayFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not save the live: {error}'**
  String liveReplayFailed(String error);

  /// No description provided for @liveReplayLimit.
  ///
  /// In en, this message translates to:
  /// **'Only the first {minutes} minutes are kept.'**
  String liveReplayLimit(int minutes);

  /// No description provided for @liveReplayPart.
  ///
  /// In en, this message translates to:
  /// **'Live replay · part {part} of {parts}'**
  String liveReplayPart(int part, int parts);

  /// No description provided for @undo.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get undo;

  /// No description provided for @accountMute.
  ///
  /// In en, this message translates to:
  /// **'Mute {name}'**
  String accountMute(String name);

  /// No description provided for @accountUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute {name}'**
  String accountUnmute(String name);

  /// No description provided for @accountBlock.
  ///
  /// In en, this message translates to:
  /// **'Block {name}'**
  String accountBlock(String name);

  /// No description provided for @accountUnblock.
  ///
  /// In en, this message translates to:
  /// **'Unblock {name}'**
  String accountUnblock(String name);

  /// No description provided for @accountReport.
  ///
  /// In en, this message translates to:
  /// **'Report'**
  String get accountReport;

  /// No description provided for @accountMutedDone.
  ///
  /// In en, this message translates to:
  /// **'{name} is muted. You will no longer see their posts.'**
  String accountMutedDone(String name);

  /// No description provided for @accountUnmutedDone.
  ///
  /// In en, this message translates to:
  /// **'{name} is no longer muted.'**
  String accountUnmutedDone(String name);

  /// No description provided for @accountBlockedDone.
  ///
  /// In en, this message translates to:
  /// **'{name} is blocked.'**
  String accountBlockedDone(String name);

  /// No description provided for @accountUnblockedDone.
  ///
  /// In en, this message translates to:
  /// **'{name} is no longer blocked.'**
  String accountUnblockedDone(String name);

  /// No description provided for @accountBlockConfirm.
  ///
  /// In en, this message translates to:
  /// **'Block {name}?'**
  String accountBlockConfirm(String name);

  /// No description provided for @accountBlockHint.
  ///
  /// In en, this message translates to:
  /// **'They will not be able to follow you, write to you or call you, and you will not see their posts. If you follow each other, that ends. They are not told.'**
  String get accountBlockHint;

  /// No description provided for @accountBlockAction.
  ///
  /// In en, this message translates to:
  /// **'Block'**
  String get accountBlockAction;

  /// No description provided for @accountUnblockAction.
  ///
  /// In en, this message translates to:
  /// **'Unblock'**
  String get accountUnblockAction;

  /// No description provided for @accountUnmuteAction.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get accountUnmuteAction;

  /// No description provided for @accountBlockedNotice.
  ///
  /// In en, this message translates to:
  /// **'You blocked this account.'**
  String get accountBlockedNotice;

  /// No description provided for @accountMutedNotice.
  ///
  /// In en, this message translates to:
  /// **'You muted this account. Its posts are hidden from your feeds.'**
  String get accountMutedNotice;

  /// No description provided for @reportTitle.
  ///
  /// In en, this message translates to:
  /// **'Report {name}'**
  String reportTitle(String name);

  /// No description provided for @reportHint.
  ///
  /// In en, this message translates to:
  /// **'The report goes to the administrators. The reported person is not told by the app.'**
  String get reportHint;

  /// No description provided for @reportReasonSpam.
  ///
  /// In en, this message translates to:
  /// **'Spam or scam'**
  String get reportReasonSpam;

  /// No description provided for @reportReasonHarassment.
  ///
  /// In en, this message translates to:
  /// **'Harassment or hate'**
  String get reportReasonHarassment;

  /// No description provided for @reportReasonViolence.
  ///
  /// In en, this message translates to:
  /// **'Violence or threats'**
  String get reportReasonViolence;

  /// No description provided for @reportReasonNudity.
  ///
  /// In en, this message translates to:
  /// **'Nudity or sexual content'**
  String get reportReasonNudity;

  /// No description provided for @reportReasonFalse.
  ///
  /// In en, this message translates to:
  /// **'False information or impersonation'**
  String get reportReasonFalse;

  /// No description provided for @reportReasonOther.
  ///
  /// In en, this message translates to:
  /// **'Something else'**
  String get reportReasonOther;

  /// No description provided for @reportDetailsHint.
  ///
  /// In en, this message translates to:
  /// **'Add details (optional)'**
  String get reportDetailsHint;

  /// No description provided for @reportAlsoBlock.
  ///
  /// In en, this message translates to:
  /// **'Also block this account'**
  String get reportAlsoBlock;

  /// No description provided for @reportSend.
  ///
  /// In en, this message translates to:
  /// **'Send report'**
  String get reportSend;

  /// No description provided for @reportSent.
  ///
  /// In en, this message translates to:
  /// **'Report sent. Thank you.'**
  String get reportSent;

  /// No description provided for @moderationBlockedAccounts.
  ///
  /// In en, this message translates to:
  /// **'Blocked accounts'**
  String get moderationBlockedAccounts;

  /// No description provided for @moderationMutedAccounts.
  ///
  /// In en, this message translates to:
  /// **'Muted accounts'**
  String get moderationMutedAccounts;

  /// No description provided for @moderationBlockedServers.
  ///
  /// In en, this message translates to:
  /// **'Blocked servers'**
  String get moderationBlockedServers;

  /// No description provided for @moderationNoBlockedAccounts.
  ///
  /// In en, this message translates to:
  /// **'No blocked accounts. To block someone, open the menu of a post or profile.'**
  String get moderationNoBlockedAccounts;

  /// No description provided for @moderationNoMutedAccounts.
  ///
  /// In en, this message translates to:
  /// **'No muted accounts.'**
  String get moderationNoMutedAccounts;

  /// No description provided for @moderationNoBlockedServers.
  ///
  /// In en, this message translates to:
  /// **'No blocked servers.'**
  String get moderationNoBlockedServers;

  /// No description provided for @moderationAddServer.
  ///
  /// In en, this message translates to:
  /// **'Block a server'**
  String get moderationAddServer;

  /// No description provided for @moderationAddServerHint.
  ///
  /// In en, this message translates to:
  /// **'Nothing from this server will reach you. Use *.example.com to include its subdomains.'**
  String get moderationAddServerHint;

  /// No description provided for @moderationServerField.
  ///
  /// In en, this message translates to:
  /// **'Server name, for example example.com'**
  String get moderationServerField;

  /// No description provided for @moderationIntro.
  ///
  /// In en, this message translates to:
  /// **'Blocked accounts cannot contact you. Muted accounts can, but you do not see their posts or alerts.'**
  String get moderationIntro;

  /// No description provided for @moderationCoreStopped.
  ///
  /// In en, this message translates to:
  /// **'Go online to manage blocks.'**
  String get moderationCoreStopped;

  /// No description provided for @liveEndedViewer.
  ///
  /// In en, this message translates to:
  /// **'Live ended'**
  String get liveEndedViewer;

  /// No description provided for @liveEndedBy.
  ///
  /// In en, this message translates to:
  /// **'{name}\'s live has ended.'**
  String liveEndedBy(String name);

  /// No description provided for @liveEndedClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get liveEndedClose;

  /// No description provided for @liveUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Live not available'**
  String get liveUnavailable;

  /// No description provided for @resetAppTitle.
  ///
  /// In en, this message translates to:
  /// **'Remove the account from this device?'**
  String get resetAppTitle;

  /// No description provided for @resetAppHint.
  ///
  /// In en, this message translates to:
  /// **'You are signed out of {handle} on this device. To sign in again you need the recovery key or another linked device: the settings backup alone is not enough.'**
  String resetAppHint(String handle);

  /// No description provided for @resetAppBackup.
  ///
  /// In en, this message translates to:
  /// **'Show recovery key'**
  String get resetAppBackup;

  /// No description provided for @resetAppAction.
  ///
  /// In en, this message translates to:
  /// **'Remove account'**
  String get resetAppAction;

  /// No description provided for @settingsLogout.
  ///
  /// In en, this message translates to:
  /// **'Remove account from this device'**
  String get settingsLogout;

  /// No description provided for @settingsLogoutHint.
  ///
  /// In en, this message translates to:
  /// **'Save the recovery key first'**
  String get settingsLogoutHint;

  /// No description provided for @settingsServerConfig.
  ///
  /// In en, this message translates to:
  /// **'Server and connection'**
  String get settingsServerConfig;

  /// No description provided for @settingsDevicesSection.
  ///
  /// In en, this message translates to:
  /// **'Devices and sync'**
  String get settingsDevicesSection;

  /// No description provided for @pairingScanned.
  ///
  /// In en, this message translates to:
  /// **'Code scanned'**
  String get pairingScanned;

  /// No description provided for @pairingScannedHint.
  ///
  /// In en, this message translates to:
  /// **'The other device is signing in to your account and copying your chats. You can close this page.'**
  String get pairingScannedHint;

  /// No description provided for @relayAdminReports.
  ///
  /// In en, this message translates to:
  /// **'Reports'**
  String get relayAdminReports;

  /// No description provided for @relayAdminBlocks.
  ///
  /// In en, this message translates to:
  /// **'Blocks'**
  String get relayAdminBlocks;

  /// No description provided for @relayReportsNone.
  ///
  /// In en, this message translates to:
  /// **'No reports to review.'**
  String get relayReportsNone;

  /// No description provided for @relayReportsNoneClosed.
  ///
  /// In en, this message translates to:
  /// **'No handled reports yet.'**
  String get relayReportsNoneClosed;

  /// No description provided for @relayReportsOpen.
  ///
  /// In en, this message translates to:
  /// **'To review'**
  String get relayReportsOpen;

  /// No description provided for @relayReportsClosed.
  ///
  /// In en, this message translates to:
  /// **'Handled'**
  String get relayReportsClosed;

  /// No description provided for @relayReportBy.
  ///
  /// In en, this message translates to:
  /// **'Reported by {user}, {time}'**
  String relayReportBy(String user, String time);

  /// No description provided for @relayReportBlock.
  ///
  /// In en, this message translates to:
  /// **'Block on this relay'**
  String get relayReportBlock;

  /// No description provided for @relayReportClose.
  ///
  /// In en, this message translates to:
  /// **'Mark as handled'**
  String get relayReportClose;

  /// No description provided for @relayBlocksNone.
  ///
  /// In en, this message translates to:
  /// **'Nothing is blocked on this relay.'**
  String get relayBlocksNone;

  /// No description provided for @relayBlocksHint.
  ///
  /// In en, this message translates to:
  /// **'Nobody on this relay receives anything from these accounts and servers.'**
  String get relayBlocksHint;

  /// No description provided for @relayBlocksField.
  ///
  /// In en, this message translates to:
  /// **'Server name or profile address'**
  String get relayBlocksField;

  /// No description provided for @feedSourceAll.
  ///
  /// In en, this message translates to:
  /// **'Everything'**
  String get feedSourceAll;

  /// No description provided for @feedSourceAllHint.
  ///
  /// In en, this message translates to:
  /// **'Every post that reaches you, from any source'**
  String get feedSourceAllHint;

  /// No description provided for @feedSourceFollowing.
  ///
  /// In en, this message translates to:
  /// **'Following'**
  String get feedSourceFollowing;

  /// No description provided for @feedSourceFollowingHint.
  ///
  /// In en, this message translates to:
  /// **'Accounts you follow and your own posts'**
  String get feedSourceFollowingHint;

  /// No description provided for @feedSourceDiscover.
  ///
  /// In en, this message translates to:
  /// **'Discover'**
  String get feedSourceDiscover;

  /// No description provided for @feedSourceDiscoverHint.
  ///
  /// In en, this message translates to:
  /// **'Public posts from Fedi3 and the fediverse'**
  String get feedSourceDiscoverHint;

  /// No description provided for @feedSourceFedi3.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 network'**
  String get feedSourceFedi3;

  /// No description provided for @feedSourceFedi3Hint.
  ///
  /// In en, this message translates to:
  /// **'Public posts of all Fedi3 users, also those you do not follow'**
  String get feedSourceFedi3Hint;

  /// No description provided for @feedSourceFediverse.
  ///
  /// In en, this message translates to:
  /// **'Federated'**
  String get feedSourceFediverse;

  /// No description provided for @feedSourceFediverseHint.
  ///
  /// In en, this message translates to:
  /// **'Public posts from Mastodon, Misskey and other servers'**
  String get feedSourceFediverseHint;

  /// No description provided for @feedFiltersSource.
  ///
  /// In en, this message translates to:
  /// **'Source'**
  String get feedFiltersSource;

  /// No description provided for @feedFiltersContent.
  ///
  /// In en, this message translates to:
  /// **'Show only'**
  String get feedFiltersContent;

  /// No description provided for @feedFiltersReset.
  ///
  /// In en, this message translates to:
  /// **'Reset'**
  String get feedFiltersReset;

  /// No description provided for @feedFiltersRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove filter'**
  String get feedFiltersRemove;

  /// No description provided for @feedBackToTop.
  ///
  /// In en, this message translates to:
  /// **'Back to top'**
  String get feedBackToTop;

  /// No description provided for @storiesYourStory.
  ///
  /// In en, this message translates to:
  /// **'Your story'**
  String get storiesYourStory;

  /// No description provided for @storiesAddStory.
  ///
  /// In en, this message translates to:
  /// **'Add to your story'**
  String get storiesAddStory;

  /// No description provided for @chatVerifiedBadge.
  ///
  /// In en, this message translates to:
  /// **'End-to-end encrypted · Verified'**
  String get chatVerifiedBadge;

  /// No description provided for @verifyTitle.
  ///
  /// In en, this message translates to:
  /// **'Verify security'**
  String get verifyTitle;

  /// No description provided for @verifyAction.
  ///
  /// In en, this message translates to:
  /// **'Verify'**
  String get verifyAction;

  /// No description provided for @verifyDismiss.
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get verifyDismiss;

  /// No description provided for @verifyExplain.
  ///
  /// In en, this message translates to:
  /// **'Compare this number with the one {name} sees, in person or on a call, or scan their QR code. If they are the same, nobody can read your conversation.'**
  String verifyExplain(String name);

  /// No description provided for @verifyScan.
  ///
  /// In en, this message translates to:
  /// **'Scan their QR code'**
  String get verifyScan;

  /// No description provided for @verifyScanHint.
  ///
  /// In en, this message translates to:
  /// **'Point the camera at the code {name} sees under Verify security.'**
  String verifyScanHint(String name);

  /// No description provided for @verifyMark.
  ///
  /// In en, this message translates to:
  /// **'Mark as verified'**
  String get verifyMark;

  /// No description provided for @verifyRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove verification'**
  String get verifyRemove;

  /// No description provided for @verifyDone.
  ///
  /// In en, this message translates to:
  /// **'{name} is verified.'**
  String verifyDone(String name);

  /// No description provided for @verifyMismatch.
  ///
  /// In en, this message translates to:
  /// **'The codes do not match. Do not share private information with {name} until you have found out why, for example by asking in person.'**
  String verifyMismatch(String name);

  /// No description provided for @verifyOtherContact.
  ///
  /// In en, this message translates to:
  /// **'This code belongs to another account, not to {name}.'**
  String verifyOtherContact(String name);

  /// No description provided for @verifyUnknownCode.
  ///
  /// In en, this message translates to:
  /// **'This is not a Fedi3 verification code.'**
  String get verifyUnknownCode;

  /// No description provided for @verifyChanged.
  ///
  /// In en, this message translates to:
  /// **'The security key of {name} changed. It usually means that they reinstalled Fedi3. To be sure that nobody is in between, verify it.'**
  String verifyChanged(String name);

  /// No description provided for @verifyChangedHeld.
  ///
  /// In en, this message translates to:
  /// **'The security key of {name}, whom you had verified, changed. Your messages wait until you verify or accept it.'**
  String verifyChangedHeld(String name);

  /// No description provided for @verifyAccept.
  ///
  /// In en, this message translates to:
  /// **'Accept without verifying'**
  String get verifyAccept;

  /// No description provided for @verifyAcceptTitle.
  ///
  /// In en, this message translates to:
  /// **'Accept the new key?'**
  String get verifyAcceptTitle;

  /// No description provided for @verifyAcceptBody.
  ///
  /// In en, this message translates to:
  /// **'Do it only if {name} told you that they reinstalled Fedi3 or changed device. The waiting messages will be sent.'**
  String verifyAcceptBody(String name);

  /// No description provided for @verifyUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The security key of this contact is not available now. Check the connection and try again.'**
  String get verifyUnavailable;

  /// No description provided for @verifyFailed.
  ///
  /// In en, this message translates to:
  /// **'Not saved. Try again.'**
  String get verifyFailed;

  /// No description provided for @appLockTitle.
  ///
  /// In en, this message translates to:
  /// **'App lock'**
  String get appLockTitle;

  /// No description provided for @appLockHint.
  ///
  /// In en, this message translates to:
  /// **'Ask for a PIN to open Fedi3 on this device.'**
  String get appLockHint;

  /// No description provided for @appLockForgetWarning.
  ///
  /// In en, this message translates to:
  /// **'If you forget the PIN you will have to reinstall Fedi3 and sign in with the recovery key or with another device. Save the recovery key first.'**
  String get appLockForgetWarning;

  /// No description provided for @appLockBiometric.
  ///
  /// In en, this message translates to:
  /// **'Unlock with fingerprint or face'**
  String get appLockBiometric;

  /// No description provided for @appLockChange.
  ///
  /// In en, this message translates to:
  /// **'Change PIN'**
  String get appLockChange;

  /// No description provided for @appLockAfter.
  ///
  /// In en, this message translates to:
  /// **'Lock after leaving the app'**
  String get appLockAfter;

  /// No description provided for @appLockNow.
  ///
  /// In en, this message translates to:
  /// **'Immediately'**
  String get appLockNow;

  /// No description provided for @appLockMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{After 1 minute} other{After {count} minutes}}'**
  String appLockMinutes(int count);

  /// No description provided for @appLockEnter.
  ///
  /// In en, this message translates to:
  /// **'Enter your PIN'**
  String get appLockEnter;

  /// No description provided for @appLockCurrent.
  ///
  /// In en, this message translates to:
  /// **'Enter the current PIN'**
  String get appLockCurrent;

  /// No description provided for @appLockChoose.
  ///
  /// In en, this message translates to:
  /// **'Choose a PIN with at least 4 digits'**
  String get appLockChoose;

  /// No description provided for @appLockRepeat.
  ///
  /// In en, this message translates to:
  /// **'Enter the PIN again'**
  String get appLockRepeat;

  /// No description provided for @appLockDifferent.
  ///
  /// In en, this message translates to:
  /// **'The PINs do not match. Start again.'**
  String get appLockDifferent;

  /// No description provided for @appLockWrong.
  ///
  /// In en, this message translates to:
  /// **'Wrong PIN'**
  String get appLockWrong;

  /// No description provided for @appLockWait.
  ///
  /// In en, this message translates to:
  /// **'Too many attempts. Try again in {seconds} s.'**
  String appLockWait(int seconds);

  /// No description provided for @appLockReason.
  ///
  /// In en, this message translates to:
  /// **'Unlock Fedi3'**
  String get appLockReason;

  /// No description provided for @appLockForgot.
  ///
  /// In en, this message translates to:
  /// **'Forgot your PIN?'**
  String get appLockForgot;

  /// No description provided for @appLockForgotBody.
  ///
  /// In en, this message translates to:
  /// **'For your safety the PIN cannot be reset. Reinstall Fedi3, then sign in with the recovery key or link this device from another one.'**
  String get appLockForgotBody;

  /// No description provided for @appLockDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get appLockDelete;

  /// No description provided for @appLockNext.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get appLockNext;

  /// No description provided for @feedOrder.
  ///
  /// In en, this message translates to:
  /// **'Order'**
  String get feedOrder;

  /// No description provided for @feedOrderHighlights.
  ///
  /// In en, this message translates to:
  /// **'Highlights'**
  String get feedOrderHighlights;

  /// No description provided for @feedOrderHighlightsHint.
  ///
  /// In en, this message translates to:
  /// **'Recent posts, the popular ones first. The same rules for everyone, without studying what you do'**
  String get feedOrderHighlightsHint;

  /// No description provided for @feedOrderRecent.
  ///
  /// In en, this message translates to:
  /// **'Most recent'**
  String get feedOrderRecent;

  /// No description provided for @feedOrderRecentHint.
  ///
  /// In en, this message translates to:
  /// **'Only by time'**
  String get feedOrderRecentHint;

  /// No description provided for @rankWhy.
  ///
  /// In en, this message translates to:
  /// **'Why am I seeing this'**
  String get rankWhy;

  /// No description provided for @rankTime.
  ///
  /// In en, this message translates to:
  /// **'It starts from the time it was published'**
  String get rankTime;

  /// No description provided for @rankFollowed.
  ///
  /// In en, this message translates to:
  /// **'You follow who shares it'**
  String get rankFollowed;

  /// No description provided for @rankPopularity.
  ///
  /// In en, this message translates to:
  /// **'Popular among the posts of these days'**
  String get rankPopularity;

  /// No description provided for @rankReply.
  ///
  /// In en, this message translates to:
  /// **'It is a reply'**
  String get rankReply;

  /// No description provided for @rankBurst.
  ///
  /// In en, this message translates to:
  /// **'The same account has newer posts'**
  String get rankBurst;

  /// No description provided for @rankTrial.
  ///
  /// In en, this message translates to:
  /// **'Drawn by lot among the reels that few people have seen'**
  String get rankTrial;

  /// No description provided for @rankHours.
  ///
  /// In en, this message translates to:
  /// **'{hours} h'**
  String rankHours(String hours);

  /// No description provided for @rankPrivacy.
  ///
  /// In en, this message translates to:
  /// **'What you watch, like or search never changes the order.'**
  String get rankPrivacy;

  /// No description provided for @backupExportShare.
  ///
  /// In en, this message translates to:
  /// **'Share backup file'**
  String get backupExportShare;

  /// No description provided for @backupPassphraseTitle.
  ///
  /// In en, this message translates to:
  /// **'Backup passphrase'**
  String get backupPassphraseTitle;

  /// No description provided for @backupPassphraseNew.
  ///
  /// In en, this message translates to:
  /// **'Choose a passphrase for this file. You will type it on the other device: without it the backup cannot be opened.'**
  String get backupPassphraseNew;

  /// No description provided for @backupPassphraseOpen.
  ///
  /// In en, this message translates to:
  /// **'Type the passphrase you chose when you made this backup.'**
  String get backupPassphraseOpen;

  /// No description provided for @backupPassphraseWrong.
  ///
  /// In en, this message translates to:
  /// **'Wrong passphrase, or the file is damaged. Try again.'**
  String get backupPassphraseWrong;

  /// No description provided for @backupPassphraseShow.
  ///
  /// In en, this message translates to:
  /// **'Show or hide'**
  String get backupPassphraseShow;

  /// No description provided for @backupInvalidFile.
  ///
  /// In en, this message translates to:
  /// **'This is not a Fedi3 backup, or it comes from a newer version of the app.'**
  String get backupInvalidFile;

  /// No description provided for @backupKeysUnavailable.
  ///
  /// In en, this message translates to:
  /// **'The keys of your account cannot be read right now. Wait until the app is connected and try again.'**
  String get backupKeysUnavailable;

  /// No description provided for @backupNoKeysTitle.
  ///
  /// In en, this message translates to:
  /// **'Backup without keys'**
  String get backupNoKeysTitle;

  /// No description provided for @backupNoKeysBody.
  ///
  /// In en, this message translates to:
  /// **'This backup was made by an older version and does not hold the keys of your account. Update Fedi3 on the device where you are signed in and make a new backup. Go on only if the data folder of this account is already on this device.'**
  String get backupNoKeysBody;

  /// No description provided for @backupNoKeysAnyway.
  ///
  /// In en, this message translates to:
  /// **'Import anyway'**
  String get backupNoKeysAnyway;

  /// No description provided for @pairingScanComputer.
  ///
  /// In en, this message translates to:
  /// **'Scan the code of a computer'**
  String get pairingScanComputer;

  /// No description provided for @pairingScanComputerHint.
  ///
  /// In en, this message translates to:
  /// **'On the computer open Fedi3 → Log in → Log in with QR, then point the camera at the code on its screen.'**
  String get pairingScanComputerHint;

  /// No description provided for @pairingScanWrongCode.
  ///
  /// In en, this message translates to:
  /// **'This is not the code of a computer. It is shown by the computer that has yet to sign in, under Log in → Log in with QR.'**
  String get pairingScanWrongCode;

  /// No description provided for @linkDeviceWrongCode.
  ///
  /// In en, this message translates to:
  /// **'This is not the code to sign in on this phone. On the device already signed in, open Settings → Link a new device and scan the code shown there.'**
  String get linkDeviceWrongCode;

  /// No description provided for @pairingComputerConfirmTitle.
  ///
  /// In en, this message translates to:
  /// **'Link this computer?'**
  String get pairingComputerConfirmTitle;

  /// No description provided for @pairingComputerConfirmBody.
  ///
  /// In en, this message translates to:
  /// **'It will have full access to your account, chats included. Go on only if the code is on the screen of your own computer, never if someone sent it to you.'**
  String get pairingComputerConfirmBody;

  /// No description provided for @pairingComputerConfirm.
  ///
  /// In en, this message translates to:
  /// **'Link'**
  String get pairingComputerConfirm;

  /// No description provided for @pairingSending.
  ///
  /// In en, this message translates to:
  /// **'Sending your account to the computer…'**
  String get pairingSending;

  /// No description provided for @pairingWaitingComputer.
  ///
  /// In en, this message translates to:
  /// **'Sent. The computer signs in within a few seconds.'**
  String get pairingWaitingComputer;

  /// No description provided for @pairingComputerRelay.
  ///
  /// In en, this message translates to:
  /// **'If nothing happens, on the computer open \"Is your relay not in the list?\" and enter this address:'**
  String get pairingComputerRelay;

  /// No description provided for @pairingCopyCode.
  ///
  /// In en, this message translates to:
  /// **'Copy code'**
  String get pairingCopyCode;

  /// No description provided for @pairingCopyCodeHint.
  ///
  /// In en, this message translates to:
  /// **'To paste on a computer. It gives full access to your account for 10 minutes: do not send it to anyone.'**
  String get pairingCopyCodeHint;

  /// No description provided for @pairingCodeCopied.
  ///
  /// In en, this message translates to:
  /// **'Code copied'**
  String get pairingCodeCopied;

  /// No description provided for @linkDeviceScanTitle.
  ///
  /// In en, this message translates to:
  /// **'Scan this code with your phone'**
  String get linkDeviceScanTitle;

  /// No description provided for @linkDeviceScanSteps.
  ///
  /// In en, this message translates to:
  /// **'On the phone where you are signed in, open Settings → Link a new device → Scan the code of a computer. This computer needs no camera.'**
  String get linkDeviceScanSteps;

  /// No description provided for @linkDeviceOtherRelay.
  ///
  /// In en, this message translates to:
  /// **'Is your relay not in the list?'**
  String get linkDeviceOtherRelay;

  /// No description provided for @linkDeviceOtherRelayHint.
  ///
  /// In en, this message translates to:
  /// **'Needed only for a private relay. Your phone shows the address after the scan.'**
  String get linkDeviceOtherRelayHint;

  /// No description provided for @linkDeviceRelayAdded.
  ///
  /// In en, this message translates to:
  /// **'Also looking on {relay}'**
  String linkDeviceRelayAdded(String relay);

  /// No description provided for @linkDevicePasteTitle.
  ///
  /// In en, this message translates to:
  /// **'Or paste a code'**
  String get linkDevicePasteTitle;

  /// No description provided for @linkDevicePasteHint.
  ///
  /// In en, this message translates to:
  /// **'On the other device open Settings → Link a new device → Copy code.'**
  String get linkDevicePasteHint;

  /// No description provided for @linkDevicePasteField.
  ///
  /// In en, this message translates to:
  /// **'Code (fedi3://pair…)'**
  String get linkDevicePasteField;

  /// No description provided for @migrateTitle.
  ///
  /// In en, this message translates to:
  /// **'Move to another relay'**
  String get migrateTitle;

  /// No description provided for @migrateSubtitle.
  ///
  /// In en, this message translates to:
  /// **'Move your account and keep your followers'**
  String get migrateSubtitle;

  /// No description provided for @migrateAccountGroup.
  ///
  /// In en, this message translates to:
  /// **'Your account'**
  String get migrateAccountGroup;

  /// No description provided for @migrateOnRelay.
  ///
  /// In en, this message translates to:
  /// **'Now on {relay}'**
  String migrateOnRelay(String relay);

  /// No description provided for @migrateChoose.
  ///
  /// In en, this message translates to:
  /// **'Choose the new relay'**
  String get migrateChoose;

  /// No description provided for @migrateOther.
  ///
  /// In en, this message translates to:
  /// **'Another relay…'**
  String get migrateOther;

  /// No description provided for @migrateOtherField.
  ///
  /// In en, this message translates to:
  /// **'Relay address'**
  String get migrateOtherField;

  /// No description provided for @migrateVerify.
  ///
  /// In en, this message translates to:
  /// **'Check'**
  String get migrateVerify;

  /// No description provided for @migrateChecking.
  ///
  /// In en, this message translates to:
  /// **'Checking the relay…'**
  String get migrateChecking;

  /// No description provided for @migrateVerifyReady.
  ///
  /// In en, this message translates to:
  /// **'This relay is ready for you. You can move.'**
  String get migrateVerifyReady;

  /// No description provided for @migrateVerifyClosed.
  ///
  /// In en, this message translates to:
  /// **'This relay is invite-only. Paste the token its operator gave you.'**
  String get migrateVerifyClosed;

  /// No description provided for @migrateVerifyTaken.
  ///
  /// In en, this message translates to:
  /// **'Your username is already taken on this relay. Choose another one.'**
  String get migrateVerifyTaken;

  /// No description provided for @migrateVerifyUnreachable.
  ///
  /// In en, this message translates to:
  /// **'This relay does not answer right now ({reason}). Choose another one or try later.'**
  String migrateVerifyUnreachable(String reason);

  /// No description provided for @migrateTokenField.
  ///
  /// In en, this message translates to:
  /// **'Token from the relay operator'**
  String get migrateTokenField;

  /// No description provided for @migrateWhatHappens.
  ///
  /// In en, this message translates to:
  /// **'What happens'**
  String get migrateWhatHappens;

  /// No description provided for @migrateStepFollowers.
  ///
  /// In en, this message translates to:
  /// **'Your followers move with you, automatically.'**
  String get migrateStepFollowers;

  /// No description provided for @migrateStepFollowersCount.
  ///
  /// In en, this message translates to:
  /// **'Your {count} followers move with you, automatically.'**
  String migrateStepFollowersCount(int count);

  /// No description provided for @migrateStepHandle.
  ///
  /// In en, this message translates to:
  /// **'Your address becomes {handle}.'**
  String migrateStepHandle(String handle);

  /// No description provided for @migrateStepHandleUnknown.
  ///
  /// In en, this message translates to:
  /// **'Your address takes the name of the new relay.'**
  String get migrateStepHandleUnknown;

  /// No description provided for @migrateStepHandleKept.
  ///
  /// In en, this message translates to:
  /// **'Your address stays {handle}.'**
  String migrateStepHandleKept(String handle);

  /// No description provided for @migrateStepData.
  ///
  /// In en, this message translates to:
  /// **'Posts, chats and contacts stay on this device.'**
  String get migrateStepData;

  /// No description provided for @migrateStepSafe.
  ///
  /// In en, this message translates to:
  /// **'If the new relay does not work, you stay where you are.'**
  String get migrateStepSafe;

  /// No description provided for @migrateAction.
  ///
  /// In en, this message translates to:
  /// **'Move account'**
  String get migrateAction;

  /// No description provided for @migrateInProgress.
  ///
  /// In en, this message translates to:
  /// **'Moving…'**
  String get migrateInProgress;

  /// No description provided for @migrateErrInvalidRelay.
  ///
  /// In en, this message translates to:
  /// **'Enter a valid relay address, like relay.example.com.'**
  String get migrateErrInvalidRelay;

  /// No description provided for @migrateErrSameRelay.
  ///
  /// In en, this message translates to:
  /// **'That is already your relay.'**
  String get migrateErrSameRelay;

  /// No description provided for @migrateRefused.
  ///
  /// In en, this message translates to:
  /// **'The relay did not accept your account, so nothing changed. Check the token or choose another relay.'**
  String get migrateRefused;

  /// No description provided for @migrateUnreachable.
  ///
  /// In en, this message translates to:
  /// **'The relay did not answer, so nothing changed. Try again later or choose another relay.'**
  String get migrateUnreachable;

  /// No description provided for @migrateFailed.
  ///
  /// In en, this message translates to:
  /// **'The move did not work and nothing changed: {error}'**
  String migrateFailed(String error);

  /// No description provided for @migrateDone.
  ///
  /// In en, this message translates to:
  /// **'Done. Your account is now on {host}.'**
  String migrateDone(String host);

  /// No description provided for @migrateConfirmTitle.
  ///
  /// In en, this message translates to:
  /// **'Move your account?'**
  String get migrateConfirmTitle;

  /// No description provided for @migrateConfirmBody.
  ///
  /// In en, this message translates to:
  /// **'Your account moves from {from} to {to}. The app reconnects for a moment.'**
  String migrateConfirmBody(String from, String to);

  /// No description provided for @migrateConfirmAction.
  ///
  /// In en, this message translates to:
  /// **'Move'**
  String get migrateConfirmAction;

  /// No description provided for @backupRelayTokenHint.
  ///
  /// In en, this message translates to:
  /// **'An open relay accepts this automatically generated token. For a relay that is invite-only, paste the token its operator gave you.'**
  String get backupRelayTokenHint;

  /// No description provided for @resilTitle.
  ///
  /// In en, this message translates to:
  /// **'If the relay disappears'**
  String get resilTitle;

  /// No description provided for @resilHint.
  ///
  /// In en, this message translates to:
  /// **'A relay can shut down without warning. A backup relay keeps your account alive when it does.'**
  String get resilHint;

  /// No description provided for @resilOutageTitle.
  ///
  /// In en, this message translates to:
  /// **'{host} has not answered for {time}'**
  String resilOutageTitle(String host, String time);

  /// No description provided for @resilOutageBackup.
  ///
  /// In en, this message translates to:
  /// **'Your backup relay {host} is ready. If the relay does not come back, you can move there now.'**
  String resilOutageBackup(String host);

  /// No description provided for @resilOutageBackupDown.
  ///
  /// In en, this message translates to:
  /// **'Your backup relay {host} is not answering either: it may be your connection.'**
  String resilOutageBackupDown(String host);

  /// No description provided for @resilOutageNoBackup.
  ///
  /// In en, this message translates to:
  /// **'You can keep reading and writing to people who are online. Set a backup relay to have a place ready next time.'**
  String get resilOutageNoBackup;

  /// No description provided for @resilOutageSnack.
  ///
  /// In en, this message translates to:
  /// **'Your relay {host} is not answering. The backup relay is ready.'**
  String resilOutageSnack(String host);

  /// No description provided for @resilOutageOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get resilOutageOpen;

  /// No description provided for @resilOldRelayPending.
  ///
  /// In en, this message translates to:
  /// **'{host} was unreachable when you moved. Fedi3 will tell it where you went as soon as it is back, so that it can redirect who looks for you there.'**
  String resilOldRelayPending(String host);

  /// No description provided for @resilMinutes.
  ///
  /// In en, this message translates to:
  /// **'{n} min'**
  String resilMinutes(int n);

  /// No description provided for @resilHours.
  ///
  /// In en, this message translates to:
  /// **'{n} h'**
  String resilHours(int n);

  /// No description provided for @resilDays.
  ///
  /// In en, this message translates to:
  /// **'{n} d'**
  String resilDays(int n);

  /// No description provided for @backupRelayTitle.
  ///
  /// In en, this message translates to:
  /// **'Backup relay'**
  String get backupRelayTitle;

  /// No description provided for @backupRelayNone.
  ///
  /// In en, this message translates to:
  /// **'Not set'**
  String get backupRelayNone;

  /// No description provided for @backupRelayExplain.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 keeps your name reserved on a second relay. If your relay stops answering, you move there with one tap and keep your account, your followers and your posts. Nothing moves by itself.'**
  String get backupRelayExplain;

  /// No description provided for @backupRelayCurrent.
  ///
  /// In en, this message translates to:
  /// **'Your backup relay'**
  String get backupRelayCurrent;

  /// No description provided for @backupRelayChoose.
  ///
  /// In en, this message translates to:
  /// **'Choose a backup relay'**
  String get backupRelayChoose;

  /// No description provided for @backupRelayChange.
  ///
  /// In en, this message translates to:
  /// **'Change backup relay'**
  String get backupRelayChange;

  /// No description provided for @backupRelayOther.
  ///
  /// In en, this message translates to:
  /// **'Another relay or an invitation token'**
  String get backupRelayOther;

  /// No description provided for @backupRelaySave.
  ///
  /// In en, this message translates to:
  /// **'Check and save'**
  String get backupRelaySave;

  /// No description provided for @backupRelaySaved.
  ///
  /// In en, this message translates to:
  /// **'Backup relay saved.'**
  String get backupRelaySaved;

  /// No description provided for @backupRelayRemoved.
  ///
  /// In en, this message translates to:
  /// **'Backup relay removed.'**
  String get backupRelayRemoved;

  /// No description provided for @backupRelayRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove backup relay'**
  String get backupRelayRemove;

  /// No description provided for @backupRelayStateReserved.
  ///
  /// In en, this message translates to:
  /// **'Name reserved'**
  String get backupRelayStateReserved;

  /// No description provided for @backupRelayStateTaken.
  ///
  /// In en, this message translates to:
  /// **'On that relay this name belongs to someone else. Choose another relay.'**
  String get backupRelayStateTaken;

  /// No description provided for @backupRelayStateClosed.
  ///
  /// In en, this message translates to:
  /// **'That relay does not accept new accounts with this token. Ask who runs it for a token.'**
  String get backupRelayStateClosed;

  /// No description provided for @backupRelayStateUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Not reachable right now. Fedi3 tries again by itself.'**
  String get backupRelayStateUnreachable;

  /// No description provided for @backupRelayStateUnknown.
  ///
  /// In en, this message translates to:
  /// **'Reserving your name…'**
  String get backupRelayStateUnknown;

  /// No description provided for @backupRelayLastCheck.
  ///
  /// In en, this message translates to:
  /// **'Checked {time}'**
  String backupRelayLastCheck(String time);

  /// No description provided for @backupRelaySwitchNow.
  ///
  /// In en, this message translates to:
  /// **'Move to this relay now'**
  String get backupRelaySwitchNow;

  /// No description provided for @backupRelaySwitchTitle.
  ///
  /// In en, this message translates to:
  /// **'Move to {host}?'**
  String backupRelaySwitchTitle(String host);

  /// No description provided for @backupRelaySwitchBody.
  ///
  /// In en, this message translates to:
  /// **'Your address becomes {handle} and your followers are asked to follow you there. Do it when your relay is gone for good: going back means moving again.'**
  String backupRelaySwitchBody(String handle);

  /// No description provided for @backupRelaySwitchBodyOwnDomain.
  ///
  /// In en, this message translates to:
  /// **'Your address {handle} does not change. Right after the move, update the account file on your domain so that it points to the new relay: until then other servers keep writing to the old one.'**
  String backupRelaySwitchBodyOwnDomain(String handle);

  /// No description provided for @noteBoostedByMany.
  ///
  /// In en, this message translates to:
  /// **'Boosted by {name} and {count, plural, =1{1 other} other{{count} others}}'**
  String noteBoostedByMany(String name, int count);

  /// No description provided for @noteMuteHashtag.
  ///
  /// In en, this message translates to:
  /// **'Mute {word}'**
  String noteMuteHashtag(String word);

  /// No description provided for @noteUnmuteHashtag.
  ///
  /// In en, this message translates to:
  /// **'Unmute {word}'**
  String noteUnmuteHashtag(String word);

  /// No description provided for @noteMuteWords.
  ///
  /// In en, this message translates to:
  /// **'Mute a word…'**
  String get noteMuteWords;

  /// No description provided for @muteWordsTitle.
  ///
  /// In en, this message translates to:
  /// **'Muted words and hashtags'**
  String get muteWordsTitle;

  /// No description provided for @muteWordsHint.
  ///
  /// In en, this message translates to:
  /// **'Posts with these words or hashtags disappear from your feeds, search and notifications. Nobody is told. A word matches whole words only: \"cat\" hides \"Cat!\" and #cat, not \"category\".'**
  String get muteWordsHint;

  /// No description provided for @muteWordsInPost.
  ///
  /// In en, this message translates to:
  /// **'In this post'**
  String get muteWordsInPost;

  /// No description provided for @muteWordsField.
  ///
  /// In en, this message translates to:
  /// **'Word, phrase or #hashtag'**
  String get muteWordsField;

  /// No description provided for @muteWordsAdd.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get muteWordsAdd;

  /// No description provided for @muteWordsMuted.
  ///
  /// In en, this message translates to:
  /// **'{word} muted'**
  String muteWordsMuted(String word);

  /// No description provided for @muteWordsUnmuted.
  ///
  /// In en, this message translates to:
  /// **'{word} is no longer muted'**
  String muteWordsUnmuted(String word);

  /// No description provided for @muteWordsInvalid.
  ///
  /// In en, this message translates to:
  /// **'Write a word, a phrase or a #hashtag.'**
  String get muteWordsInvalid;

  /// No description provided for @muteWordsNone.
  ///
  /// In en, this message translates to:
  /// **'No muted words yet.'**
  String get muteWordsNone;

  /// No description provided for @muteWordsRemove.
  ///
  /// In en, this message translates to:
  /// **'Unmute {word}'**
  String muteWordsRemove(String word);

  /// No description provided for @catchUpTitle.
  ///
  /// In en, this message translates to:
  /// **'What I missed'**
  String get catchUpTitle;

  /// No description provided for @catchUpQuietCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 post from someone who rarely posts} other{{count} posts from people who rarely post}}'**
  String catchUpQuietCount(int count);

  /// No description provided for @catchUpSharedCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 post shared by several people} other{{count} posts shared by several people}}'**
  String catchUpSharedCount(int count);

  /// No description provided for @catchUpQuietSection.
  ///
  /// In en, this message translates to:
  /// **'They rarely post'**
  String get catchUpQuietSection;

  /// No description provided for @catchUpQuietHint.
  ///
  /// In en, this message translates to:
  /// **'People you follow who published very little this month.'**
  String get catchUpQuietHint;

  /// No description provided for @catchUpSharedSection.
  ///
  /// In en, this message translates to:
  /// **'Shared by several people'**
  String get catchUpSharedSection;

  /// No description provided for @catchUpSharedHint.
  ///
  /// In en, this message translates to:
  /// **'Each post once, with who boosted it.'**
  String get catchUpSharedHint;

  /// No description provided for @catchUpPrivacy.
  ///
  /// In en, this message translates to:
  /// **'Chosen from who you follow and how much they publish. What you read, like or search is never used.'**
  String get catchUpPrivacy;

  /// No description provided for @catchUpDismiss.
  ///
  /// In en, this message translates to:
  /// **'Hide until next time'**
  String get catchUpDismiss;

  /// No description provided for @catchUpDone.
  ///
  /// In en, this message translates to:
  /// **'I\'m caught up'**
  String get catchUpDone;

  /// No description provided for @catchUpEmpty.
  ///
  /// In en, this message translates to:
  /// **'Nothing left to catch up on.'**
  String get catchUpEmpty;

  /// No description provided for @pollTitle.
  ///
  /// In en, this message translates to:
  /// **'Poll'**
  String get pollTitle;

  /// No description provided for @pollRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove the poll'**
  String get pollRemove;

  /// No description provided for @pollOptionLabel.
  ///
  /// In en, this message translates to:
  /// **'Option {number}'**
  String pollOptionLabel(int number);

  /// No description provided for @pollOptionRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove this option'**
  String get pollOptionRemove;

  /// No description provided for @pollAddOption.
  ///
  /// In en, this message translates to:
  /// **'Add option'**
  String get pollAddOption;

  /// No description provided for @pollMultiple.
  ///
  /// In en, this message translates to:
  /// **'Several answers'**
  String get pollMultiple;

  /// No description provided for @pollMultipleHint.
  ///
  /// In en, this message translates to:
  /// **'You can choose more than one answer.'**
  String get pollMultipleHint;

  /// No description provided for @pollDurationTitle.
  ///
  /// In en, this message translates to:
  /// **'How long the poll lasts'**
  String get pollDurationTitle;

  /// No description provided for @pollLasts.
  ///
  /// In en, this message translates to:
  /// **'Lasts {duration}'**
  String pollLasts(String duration);

  /// No description provided for @pollDurationMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 minute}other{{count} minutes}}'**
  String pollDurationMinutes(int count);

  /// No description provided for @pollDurationHours.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 hour}other{{count} hours}}'**
  String pollDurationHours(int count);

  /// No description provided for @pollDurationDays.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 day}other{{count} days}}'**
  String pollDurationDays(int count);

  /// No description provided for @pollNoMedia.
  ///
  /// In en, this message translates to:
  /// **'A post has either media or a poll'**
  String get pollNoMedia;

  /// No description provided for @pollVote.
  ///
  /// In en, this message translates to:
  /// **'Vote'**
  String get pollVote;

  /// No description provided for @pollShowResults.
  ///
  /// In en, this message translates to:
  /// **'See results'**
  String get pollShowResults;

  /// No description provided for @pollBackToVote.
  ///
  /// In en, this message translates to:
  /// **'Back to vote'**
  String get pollBackToVote;

  /// No description provided for @pollRefresh.
  ///
  /// In en, this message translates to:
  /// **'Update the results'**
  String get pollRefresh;

  /// No description provided for @pollYourVote.
  ///
  /// In en, this message translates to:
  /// **'your vote'**
  String get pollYourVote;

  /// No description provided for @pollVotes.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=0{No votes}=1{1 vote}other{{count} votes}}'**
  String pollVotes(int count);

  /// No description provided for @pollEnded.
  ///
  /// In en, this message translates to:
  /// **'Closed'**
  String get pollEnded;

  /// No description provided for @pollOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get pollOpen;

  /// No description provided for @pollEndsInMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 minute left}other{{count} minutes left}}'**
  String pollEndsInMinutes(int count);

  /// No description provided for @pollEndsInHours.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 hour left}other{{count} hours left}}'**
  String pollEndsInHours(int count);

  /// No description provided for @pollEndsInDays.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 day left}other{{count} days left}}'**
  String pollEndsInDays(int count);

  /// No description provided for @pollVoteFailed.
  ///
  /// In en, this message translates to:
  /// **'The vote was not sent. Try again.'**
  String get pollVoteFailed;

  /// No description provided for @pollRefreshFailed.
  ///
  /// In en, this message translates to:
  /// **'The results could not be updated.'**
  String get pollRefreshFailed;

  /// No description provided for @scheduleTitle.
  ///
  /// In en, this message translates to:
  /// **'Schedule'**
  String get scheduleTitle;

  /// No description provided for @scheduleAction.
  ///
  /// In en, this message translates to:
  /// **'Schedule'**
  String get scheduleAction;

  /// No description provided for @scheduleAt.
  ///
  /// In en, this message translates to:
  /// **'{day}, {time}'**
  String scheduleAt(String day, String time);

  /// No description provided for @scheduleRemove.
  ///
  /// In en, this message translates to:
  /// **'Publish now instead'**
  String get scheduleRemove;

  /// No description provided for @scheduleHint.
  ///
  /// In en, this message translates to:
  /// **'A scheduled post stays on this device and goes out at its time if Fedi3 is running here. If the device is off, it goes out as soon as Fedi3 starts again.'**
  String get scheduleHint;

  /// No description provided for @schedulePast.
  ///
  /// In en, this message translates to:
  /// **'Choose a time in the future.'**
  String get schedulePast;

  /// No description provided for @scheduleDone.
  ///
  /// In en, this message translates to:
  /// **'Post scheduled'**
  String get scheduleDone;

  /// No description provided for @scheduledTitle.
  ///
  /// In en, this message translates to:
  /// **'Scheduled posts'**
  String get scheduledTitle;

  /// No description provided for @scheduledEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Scheduled post'**
  String get scheduledEditTitle;

  /// No description provided for @scheduledEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'No scheduled posts'**
  String get scheduledEmptyTitle;

  /// No description provided for @scheduledEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'While you write a post, choose Schedule to publish it later.'**
  String get scheduledEmptyHint;

  /// No description provided for @scheduledLoadFailed.
  ///
  /// In en, this message translates to:
  /// **'The scheduled posts could not be read'**
  String get scheduledLoadFailed;

  /// No description provided for @scheduledActionFailed.
  ///
  /// In en, this message translates to:
  /// **'It did not work. Try again.'**
  String get scheduledActionFailed;

  /// No description provided for @scheduledActions.
  ///
  /// In en, this message translates to:
  /// **'Actions'**
  String get scheduledActions;

  /// No description provided for @scheduledEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get scheduledEdit;

  /// No description provided for @scheduledPublishNow.
  ///
  /// In en, this message translates to:
  /// **'Publish now'**
  String get scheduledPublishNow;

  /// No description provided for @scheduledDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete this scheduled post?'**
  String get scheduledDeleteTitle;

  /// No description provided for @scheduledDeleteHint.
  ///
  /// In en, this message translates to:
  /// **'It will not be published.'**
  String get scheduledDeleteHint;

  /// No description provided for @scheduledFailed.
  ///
  /// In en, this message translates to:
  /// **'It was not published. Open it to check it, or publish it now.'**
  String get scheduledFailed;

  /// No description provided for @scheduledLate.
  ///
  /// In en, this message translates to:
  /// **'Its time has passed: it goes out in a moment.'**
  String get scheduledLate;

  /// No description provided for @scheduledAttachments.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 attachment}other{{count} attachments}}'**
  String scheduledAttachments(int count);

  /// No description provided for @scheduledPollOptions.
  ///
  /// In en, this message translates to:
  /// **'Poll, {count} options'**
  String scheduledPollOptions(int count);

  /// No description provided for @quoteAction.
  ///
  /// In en, this message translates to:
  /// **'Quote'**
  String get quoteAction;

  /// No description provided for @quoteRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove the quote'**
  String get quoteRemove;

  /// No description provided for @quoteMediaCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 attachment} other{{count} attachments}}'**
  String quoteMediaCount(int count);

  /// No description provided for @composeInteractions.
  ///
  /// In en, this message translates to:
  /// **'Replies and quotes'**
  String get composeInteractions;

  /// No description provided for @interactionEveryone.
  ///
  /// In en, this message translates to:
  /// **'Everyone'**
  String get interactionEveryone;

  /// No description provided for @interactionFollowers.
  ///
  /// In en, this message translates to:
  /// **'Followers only'**
  String get interactionFollowers;

  /// No description provided for @interactionMentioned.
  ///
  /// In en, this message translates to:
  /// **'Only people you mention'**
  String get interactionMentioned;

  /// No description provided for @interactionNobody.
  ///
  /// In en, this message translates to:
  /// **'Nobody'**
  String get interactionNobody;

  /// No description provided for @interactionReplyTitle.
  ///
  /// In en, this message translates to:
  /// **'Who can reply'**
  String get interactionReplyTitle;

  /// No description provided for @interactionQuoteTitle.
  ///
  /// In en, this message translates to:
  /// **'Who can quote the post'**
  String get interactionQuoteTitle;

  /// No description provided for @interactionReplyEveryoneHint.
  ///
  /// In en, this message translates to:
  /// **'Anyone who sees the post'**
  String get interactionReplyEveryoneHint;

  /// No description provided for @interactionReplyFollowersHint.
  ///
  /// In en, this message translates to:
  /// **'People who follow you, and those you mention'**
  String get interactionReplyFollowersHint;

  /// No description provided for @interactionReplyMentionedHint.
  ///
  /// In en, this message translates to:
  /// **'Only the people named in the post'**
  String get interactionReplyMentionedHint;

  /// No description provided for @interactionQuoteEveryoneHint.
  ///
  /// In en, this message translates to:
  /// **'Anyone can quote it in a post of their own'**
  String get interactionQuoteEveryoneHint;

  /// No description provided for @interactionQuoteFollowersHint.
  ///
  /// In en, this message translates to:
  /// **'Only people who follow you'**
  String get interactionQuoteFollowersHint;

  /// No description provided for @interactionQuoteNobodyHint.
  ///
  /// In en, this message translates to:
  /// **'The post cannot be quoted'**
  String get interactionQuoteNobodyHint;

  /// No description provided for @interactionLimitsNote.
  ///
  /// In en, this message translates to:
  /// **'Fedi3, Mastodon and GoToSocial respect these choices. Other platforms may ignore them: Fedi3 then does not show you those replies and does not notify you of those quotes.'**
  String get interactionLimitsNote;

  /// No description provided for @interactionReplySummary.
  ///
  /// In en, this message translates to:
  /// **'Replies: {who}'**
  String interactionReplySummary(String who);

  /// No description provided for @interactionQuoteSummary.
  ///
  /// In en, this message translates to:
  /// **'Quotes: {who}'**
  String interactionQuoteSummary(String who);

  /// No description provided for @interactionRefused.
  ///
  /// In en, this message translates to:
  /// **'The author limited who can reply to this post or quote it.'**
  String get interactionRefused;

  /// No description provided for @noteRepliesFollowersOnly.
  ///
  /// In en, this message translates to:
  /// **'Only followers of the author can reply'**
  String get noteRepliesFollowersOnly;

  /// No description provided for @noteRepliesMentionedOnly.
  ///
  /// In en, this message translates to:
  /// **'Only the people mentioned can reply'**
  String get noteRepliesMentionedOnly;

  /// No description provided for @notificationsQuote.
  ///
  /// In en, this message translates to:
  /// **'Quoted your post'**
  String get notificationsQuote;

  /// No description provided for @privacyNewPostsTitle.
  ///
  /// In en, this message translates to:
  /// **'New posts'**
  String get privacyNewPostsTitle;

  /// No description provided for @privacyNewPostsHint.
  ///
  /// In en, this message translates to:
  /// **'What a new post starts with. You can change it for each post while writing.'**
  String get privacyNewPostsHint;

  /// No description provided for @feedTabHome.
  ///
  /// In en, this message translates to:
  /// **'Home'**
  String get feedTabHome;

  /// No description provided for @feedsTitle.
  ///
  /// In en, this message translates to:
  /// **'Hashtags and lists'**
  String get feedsTitle;

  /// No description provided for @feedsIntro.
  ///
  /// In en, this message translates to:
  /// **'Every hashtag you follow and every list has its own tab at the top of the Home. Posts are in order of time: nothing here is chosen from what you read.'**
  String get feedsIntro;

  /// No description provided for @feedsManage.
  ///
  /// In en, this message translates to:
  /// **'Manage hashtags and lists'**
  String get feedsManage;

  /// No description provided for @feedsTagsTitle.
  ///
  /// In en, this message translates to:
  /// **'Followed hashtags'**
  String get feedsTagsTitle;

  /// No description provided for @feedsTagsEmpty.
  ///
  /// In en, this message translates to:
  /// **'You don\'t follow any hashtag yet.'**
  String get feedsTagsEmpty;

  /// No description provided for @feedsTagField.
  ///
  /// In en, this message translates to:
  /// **'Follow a hashtag'**
  String get feedsTagField;

  /// No description provided for @feedsTagFollow.
  ///
  /// In en, this message translates to:
  /// **'Follow'**
  String get feedsTagFollow;

  /// No description provided for @feedsTagFollowing.
  ///
  /// In en, this message translates to:
  /// **'Following'**
  String get feedsTagFollowing;

  /// No description provided for @feedsTagUnfollow.
  ///
  /// In en, this message translates to:
  /// **'Unfollow'**
  String get feedsTagUnfollow;

  /// No description provided for @feedsTagInvalid.
  ///
  /// In en, this message translates to:
  /// **'That is not a hashtag: use letters, numbers and _ without spaces.'**
  String get feedsTagInvalid;

  /// No description provided for @feedsTagTooMany.
  ///
  /// In en, this message translates to:
  /// **'You already follow {max} hashtags. Stop following one to add another.'**
  String feedsTagTooMany(int max);

  /// No description provided for @feedsTagFollowed.
  ///
  /// In en, this message translates to:
  /// **'You follow #{tag}: it has its own tab in the Home.'**
  String feedsTagFollowed(String tag);

  /// No description provided for @feedsTagUnfollowed.
  ///
  /// In en, this message translates to:
  /// **'You no longer follow #{tag}.'**
  String feedsTagUnfollowed(String tag);

  /// No description provided for @feedsListsTitle.
  ///
  /// In en, this message translates to:
  /// **'Lists'**
  String get feedsListsTitle;

  /// No description provided for @feedsListsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No list yet. Make one to read only the people you choose.'**
  String get feedsListsEmpty;

  /// No description provided for @feedsListNew.
  ///
  /// In en, this message translates to:
  /// **'New list'**
  String get feedsListNew;

  /// No description provided for @feedsListName.
  ///
  /// In en, this message translates to:
  /// **'Name of the list'**
  String get feedsListName;

  /// No description provided for @feedsListCreate.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get feedsListCreate;

  /// No description provided for @feedsListRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get feedsListRename;

  /// No description provided for @feedsListDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete list'**
  String get feedsListDelete;

  /// No description provided for @feedsListDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete “{name}”?'**
  String feedsListDeleteTitle(String name);

  /// No description provided for @feedsListDeleteBody.
  ///
  /// In en, this message translates to:
  /// **'The list and its tab go away. Nothing changes about who you follow.'**
  String get feedsListDeleteBody;

  /// No description provided for @feedsListMembers.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=0{Nobody yet}=1{1 person}other{{count} people}}'**
  String feedsListMembers(int count);

  /// No description provided for @feedsListTooMany.
  ///
  /// In en, this message translates to:
  /// **'You already have {max} lists.'**
  String feedsListTooMany(int max);

  /// No description provided for @feedsListFull.
  ///
  /// In en, this message translates to:
  /// **'This list is full: it holds {max} people.'**
  String feedsListFull(int max);

  /// No description provided for @feedsListPeople.
  ///
  /// In en, this message translates to:
  /// **'People of the list'**
  String get feedsListPeople;

  /// No description provided for @feedsListSearch.
  ///
  /// In en, this message translates to:
  /// **'Add someone: name or address'**
  String get feedsListSearch;

  /// No description provided for @feedsListNoMembers.
  ///
  /// In en, this message translates to:
  /// **'Nobody here yet'**
  String get feedsListNoMembers;

  /// No description provided for @feedsListNoMembersHint.
  ///
  /// In en, this message translates to:
  /// **'Search for someone above, or choose “Add to a list” on a profile. You can also add people you don\'t follow: their public posts appear in this list, not in the Home.'**
  String get feedsListNoMembersHint;

  /// No description provided for @feedsListNoResults.
  ///
  /// In en, this message translates to:
  /// **'Nobody found with that name.'**
  String get feedsListNoResults;

  /// No description provided for @feedsListAdd.
  ///
  /// In en, this message translates to:
  /// **'Add'**
  String get feedsListAdd;

  /// No description provided for @feedsListRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get feedsListRemove;

  /// No description provided for @feedsAddToList.
  ///
  /// In en, this message translates to:
  /// **'Add to a list'**
  String get feedsAddToList;

  /// No description provided for @feedsAddToListTitle.
  ///
  /// In en, this message translates to:
  /// **'Lists with {name}'**
  String feedsAddToListTitle(String name);

  /// No description provided for @feedsEmptyTagTitle.
  ///
  /// In en, this message translates to:
  /// **'No posts with #{tag} yet'**
  String feedsEmptyTagTitle(String tag);

  /// No description provided for @feedsEmptyTagHint.
  ///
  /// In en, this message translates to:
  /// **'Public posts with this hashtag appear here as they reach your device or your relay.'**
  String get feedsEmptyTagHint;

  /// No description provided for @feedsEmptyListTitle.
  ///
  /// In en, this message translates to:
  /// **'No posts from this list yet'**
  String get feedsEmptyListTitle;

  /// No description provided for @feedsEmptyListHint.
  ///
  /// In en, this message translates to:
  /// **'Posts of its people appear here as they arrive.'**
  String get feedsEmptyListHint;

  /// No description provided for @accountsTitle.
  ///
  /// In en, this message translates to:
  /// **'Accounts on this device'**
  String get accountsTitle;

  /// No description provided for @accountsHint.
  ///
  /// In en, this message translates to:
  /// **'One account is open at a time: notifications and calls arrive only for the open one.'**
  String get accountsHint;

  /// No description provided for @accountsAdd.
  ///
  /// In en, this message translates to:
  /// **'Add an account'**
  String get accountsAdd;

  /// No description provided for @accountsAddHint.
  ///
  /// In en, this message translates to:
  /// **'New or existing. The current one stays on this device.'**
  String get accountsAddHint;

  /// No description provided for @accountsSwitchTo.
  ///
  /// In en, this message translates to:
  /// **'Switch to {handle}'**
  String accountsSwitchTo(String handle);

  /// No description provided for @accountsSwitching.
  ///
  /// In en, this message translates to:
  /// **'Switching account…'**
  String get accountsSwitching;

  /// No description provided for @accountsBusyCall.
  ///
  /// In en, this message translates to:
  /// **'End the call before switching account.'**
  String get accountsBusyCall;

  /// No description provided for @accountsSwitchFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not switch account: {error}'**
  String accountsSwitchFailed(String error);

  /// No description provided for @accountsBackTitle.
  ///
  /// In en, this message translates to:
  /// **'Back to one of your accounts'**
  String get accountsBackTitle;

  /// No description provided for @followImportTitle.
  ///
  /// In en, this message translates to:
  /// **'Import who you follow'**
  String get followImportTitle;

  /// No description provided for @followImportTileHint.
  ///
  /// In en, this message translates to:
  /// **'From Mastodon or another fediverse server.'**
  String get followImportTileHint;

  /// No description provided for @followImportHint.
  ///
  /// In en, this message translates to:
  /// **'Bring over the people you follow on Mastodon or another server, so your Home does not start empty. They receive an ordinary follow request.'**
  String get followImportHint;

  /// No description provided for @followImportStepsTitle.
  ///
  /// In en, this message translates to:
  /// **'How to do it'**
  String get followImportStepsTitle;

  /// No description provided for @followImportSteps.
  ///
  /// In en, this message translates to:
  /// **'1. On Mastodon open Preferences, then Import and export, then Data export.\n2. Download the CSV file of the accounts you follow.\n3. Choose that file below.'**
  String get followImportSteps;

  /// No description provided for @followImportPick.
  ///
  /// In en, this message translates to:
  /// **'Choose the CSV file'**
  String get followImportPick;

  /// No description provided for @followImportPasteLabel.
  ///
  /// In en, this message translates to:
  /// **'Or paste the addresses'**
  String get followImportPasteLabel;

  /// No description provided for @followImportPasteHint.
  ///
  /// In en, this message translates to:
  /// **'One per line, for example name@mastodon.social'**
  String get followImportPasteHint;

  /// No description provided for @followImportFound.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =0{No accounts found} =1{1 account found} other{{count} accounts found}}'**
  String followImportFound(int count);

  /// No description provided for @followImportEmpty.
  ///
  /// In en, this message translates to:
  /// **'There are no account addresses here. Use the CSV file of your follows, or one address per line.'**
  String get followImportEmpty;

  /// No description provided for @followImportTooBig.
  ///
  /// In en, this message translates to:
  /// **'This file is too large to be a list of follows.'**
  String get followImportTooBig;

  /// No description provided for @followImportUnreadable.
  ///
  /// In en, this message translates to:
  /// **'This file could not be read.'**
  String get followImportUnreadable;

  /// No description provided for @followImportStart.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Follow 1 account} other{Follow {count} accounts}}'**
  String followImportStart(int count);

  /// No description provided for @followImportRunning.
  ///
  /// In en, this message translates to:
  /// **'Following: {done} of {total}'**
  String followImportRunning(int done, int total);

  /// No description provided for @followImportRunningHint.
  ///
  /// In en, this message translates to:
  /// **'You can keep using Fedi3, the import goes on by itself.'**
  String get followImportRunningHint;

  /// No description provided for @followImportPaused.
  ///
  /// In en, this message translates to:
  /// **'Paused: {count} left'**
  String followImportPaused(int count);

  /// No description provided for @followImportDone.
  ///
  /// In en, this message translates to:
  /// **'Import finished'**
  String get followImportDone;

  /// No description provided for @followImportFollowed.
  ///
  /// In en, this message translates to:
  /// **'Followed now'**
  String get followImportFollowed;

  /// No description provided for @followImportAlready.
  ///
  /// In en, this message translates to:
  /// **'Already followed'**
  String get followImportAlready;

  /// No description provided for @followImportFailed.
  ///
  /// In en, this message translates to:
  /// **'Not reached'**
  String get followImportFailed;

  /// No description provided for @followImportFailedHint.
  ///
  /// In en, this message translates to:
  /// **'Their server did not answer or the account no longer exists.'**
  String get followImportFailedHint;

  /// No description provided for @followImportStop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get followImportStop;

  /// No description provided for @followImportResume.
  ///
  /// In en, this message translates to:
  /// **'Resume'**
  String get followImportResume;

  /// No description provided for @followImportRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry the ones not reached'**
  String get followImportRetry;

  /// No description provided for @followImportAgain.
  ///
  /// In en, this message translates to:
  /// **'Import another list'**
  String get followImportAgain;

  /// No description provided for @followImportCoreOff.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 is not connected right now. Try again in a moment.'**
  String get followImportCoreOff;

  /// No description provided for @newsCoreStopped.
  ///
  /// In en, this message translates to:
  /// **'Fedi3 is not connected right now. The news come back as soon as it is online.'**
  String get newsCoreStopped;

  /// No description provided for @newsTitle.
  ///
  /// In en, this message translates to:
  /// **'News'**
  String get newsTitle;

  /// No description provided for @newsAllFeeds.
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get newsAllFeeds;

  /// No description provided for @newsFilterAll.
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get newsFilterAll;

  /// No description provided for @newsFilterUnread.
  ///
  /// In en, this message translates to:
  /// **'To read'**
  String get newsFilterUnread;

  /// No description provided for @newsFilterSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get newsFilterSaved;

  /// No description provided for @newsMarkAllRead.
  ///
  /// In en, this message translates to:
  /// **'Mark all these as read'**
  String get newsMarkAllRead;

  /// No description provided for @newsManage.
  ///
  /// In en, this message translates to:
  /// **'Manage sources'**
  String get newsManage;

  /// No description provided for @newsRefresh.
  ///
  /// In en, this message translates to:
  /// **'Look for new articles'**
  String get newsRefresh;

  /// No description provided for @newsYourFeeds.
  ///
  /// In en, this message translates to:
  /// **'Your sources'**
  String get newsYourFeeds;

  /// No description provided for @newsAddFeed.
  ///
  /// In en, this message translates to:
  /// **'Add a source'**
  String get newsAddFeed;

  /// No description provided for @newsAdd.
  ///
  /// In en, this message translates to:
  /// **'Add'**
  String get newsAdd;

  /// No description provided for @newsAddField.
  ///
  /// In en, this message translates to:
  /// **'Address of the site or of its feed'**
  String get newsAddField;

  /// No description provided for @newsAddHint.
  ///
  /// In en, this message translates to:
  /// **'Write the address of a site, for example ansa.it: Fedi3 finds its feed on its own. A feed address (RSS, Atom or JSON Feed) works too.'**
  String get newsAddHint;

  /// No description provided for @newsAddInvalid.
  ///
  /// In en, this message translates to:
  /// **'That does not look like the address of a site.'**
  String get newsAddInvalid;

  /// No description provided for @newsAddNoFeed.
  ///
  /// In en, this message translates to:
  /// **'No feed found at that address. Look on the site for a link called RSS or Feed and paste it here.'**
  String get newsAddNoFeed;

  /// No description provided for @newsAddUnreachable.
  ///
  /// In en, this message translates to:
  /// **'The site did not answer. Check the address or try again later.'**
  String get newsAddUnreachable;

  /// No description provided for @newsAddTooMany.
  ///
  /// In en, this message translates to:
  /// **'You already follow {count} sources. Remove one to add another.'**
  String newsAddTooMany(int count);

  /// No description provided for @newsFeedAdded.
  ///
  /// In en, this message translates to:
  /// **'You now follow {title}.'**
  String newsFeedAdded(String title);

  /// No description provided for @newsNameInvalid.
  ///
  /// In en, this message translates to:
  /// **'That name is not valid: use from 1 to 40 characters for a folder.'**
  String get newsNameInvalid;

  /// No description provided for @newsSourcesTitle.
  ///
  /// In en, this message translates to:
  /// **'News sources'**
  String get newsSourcesTitle;

  /// No description provided for @newsSourcesIntro.
  ///
  /// In en, this message translates to:
  /// **'Follow sites, blogs and newspapers and read their articles in Fedi3, the latest first. Your sources, what you have read and what you saved are the same on all your devices. Each device downloads the articles straight from the sites: the relay does not know what you read.'**
  String get newsSourcesIntro;

  /// No description provided for @newsFollowedTitle.
  ///
  /// In en, this message translates to:
  /// **'Sources you follow'**
  String get newsFollowedTitle;

  /// No description provided for @newsFollowedEmpty.
  ///
  /// In en, this message translates to:
  /// **'You do not follow any source yet.'**
  String get newsFollowedEmpty;

  /// No description provided for @newsToRead.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 to read}other{{count} to read}}'**
  String newsToRead(int count);

  /// No description provided for @newsFeedRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get newsFeedRename;

  /// No description provided for @newsFeedName.
  ///
  /// In en, this message translates to:
  /// **'Name of the source'**
  String get newsFeedName;

  /// No description provided for @newsFeedMove.
  ///
  /// In en, this message translates to:
  /// **'Move to a folder'**
  String get newsFeedMove;

  /// No description provided for @newsFeedRemove.
  ///
  /// In en, this message translates to:
  /// **'Stop following'**
  String get newsFeedRemove;

  /// No description provided for @newsFeedRemoveTitle.
  ///
  /// In en, this message translates to:
  /// **'Stop following {title}?'**
  String newsFeedRemoveTitle(String title);

  /// No description provided for @newsFeedRemoveBody.
  ///
  /// In en, this message translates to:
  /// **'Its articles leave this reader on all your devices. The ones you saved stay.'**
  String get newsFeedRemoveBody;

  /// No description provided for @newsFolderNone.
  ///
  /// In en, this message translates to:
  /// **'No folder'**
  String get newsFolderNone;

  /// No description provided for @newsFolderNew.
  ///
  /// In en, this message translates to:
  /// **'New folder'**
  String get newsFolderNew;

  /// No description provided for @newsFolderName.
  ///
  /// In en, this message translates to:
  /// **'Name of the folder'**
  String get newsFolderName;

  /// No description provided for @newsFolderRename.
  ///
  /// In en, this message translates to:
  /// **'Rename the folder'**
  String get newsFolderRename;

  /// No description provided for @newsFeedProblemFormat.
  ///
  /// In en, this message translates to:
  /// **'The site no longer answers with a feed.'**
  String get newsFeedProblemFormat;

  /// No description provided for @newsFeedProblemHttp.
  ///
  /// In en, this message translates to:
  /// **'The site refused the last request (error {code}).'**
  String newsFeedProblemHttp(String code);

  /// No description provided for @newsFeedProblemUnreachable.
  ///
  /// In en, this message translates to:
  /// **'The site did not answer the last time.'**
  String get newsFeedProblemUnreachable;

  /// No description provided for @newsOtherReaders.
  ///
  /// In en, this message translates to:
  /// **'Other readers'**
  String get newsOtherReaders;

  /// No description provided for @newsOtherReadersHint.
  ///
  /// In en, this message translates to:
  /// **'OPML is the file that feed readers use to exchange the list of sources.'**
  String get newsOtherReadersHint;

  /// No description provided for @newsImport.
  ///
  /// In en, this message translates to:
  /// **'Import from another reader'**
  String get newsImport;

  /// No description provided for @newsImportHint.
  ///
  /// In en, this message translates to:
  /// **'Choose the OPML file exported by the other reader.'**
  String get newsImportHint;

  /// No description provided for @newsImportFileType.
  ///
  /// In en, this message translates to:
  /// **'OPML files'**
  String get newsImportFileType;

  /// No description provided for @newsImportInvalid.
  ///
  /// In en, this message translates to:
  /// **'That file is not a list of sources (OPML).'**
  String get newsImportInvalid;

  /// No description provided for @newsImportDone.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=0{No new source: you already follow them all}=1{1 source added}other{{count} sources added}}'**
  String newsImportDone(int count);

  /// No description provided for @newsImportSkipped.
  ///
  /// In en, this message translates to:
  /// **'{count,plural,=1{1 source was left out}other{{count} sources were left out}}: you can follow up to {max}.'**
  String newsImportSkipped(int count, int max);

  /// No description provided for @newsExport.
  ///
  /// In en, this message translates to:
  /// **'Export your sources'**
  String get newsExport;

  /// No description provided for @newsExportDone.
  ///
  /// In en, this message translates to:
  /// **'List of sources saved.'**
  String get newsExportDone;

  /// No description provided for @newsEmptyTitle.
  ///
  /// In en, this message translates to:
  /// **'Your news, in one place'**
  String get newsEmptyTitle;

  /// No description provided for @newsEmptyHint.
  ///
  /// In en, this message translates to:
  /// **'Follow sites, blogs and newspapers: their articles arrive here, the latest first, on all your devices.'**
  String get newsEmptyHint;

  /// No description provided for @newsEmptySavedTitle.
  ///
  /// In en, this message translates to:
  /// **'Nothing saved yet'**
  String get newsEmptySavedTitle;

  /// No description provided for @newsEmptySavedHint.
  ///
  /// In en, this message translates to:
  /// **'Touch the bookmark on an article to keep it here, on all your devices.'**
  String get newsEmptySavedHint;

  /// No description provided for @newsEmptyUnreadTitle.
  ///
  /// In en, this message translates to:
  /// **'You have read everything'**
  String get newsEmptyUnreadTitle;

  /// No description provided for @newsEmptyUnreadHint.
  ///
  /// In en, this message translates to:
  /// **'New articles appear here as the sites publish them.'**
  String get newsEmptyUnreadHint;

  /// No description provided for @newsEmptyFeedTitle.
  ///
  /// In en, this message translates to:
  /// **'No articles here'**
  String get newsEmptyFeedTitle;

  /// No description provided for @newsEmptyFeedHint.
  ///
  /// In en, this message translates to:
  /// **'Pull down to look for new ones.'**
  String get newsEmptyFeedHint;

  /// No description provided for @newsLoading.
  ///
  /// In en, this message translates to:
  /// **'Looking for articles…'**
  String get newsLoading;

  /// No description provided for @newsReadingTime.
  ///
  /// In en, this message translates to:
  /// **'{minutes} min read'**
  String newsReadingTime(int minutes);

  /// No description provided for @newsUnreadMark.
  ///
  /// In en, this message translates to:
  /// **'To read'**
  String get newsUnreadMark;

  /// No description provided for @newsSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get newsSave;

  /// No description provided for @newsUnsave.
  ///
  /// In en, this message translates to:
  /// **'Remove from saved'**
  String get newsUnsave;

  /// No description provided for @newsShare.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get newsShare;

  /// No description provided for @newsShareOther.
  ///
  /// In en, this message translates to:
  /// **'Share with another app'**
  String get newsShareOther;

  /// No description provided for @newsPublish.
  ///
  /// In en, this message translates to:
  /// **'Post on Fedi3'**
  String get newsPublish;

  /// No description provided for @newsPublishShort.
  ///
  /// In en, this message translates to:
  /// **'Post'**
  String get newsPublishShort;

  /// No description provided for @newsMarkRead.
  ///
  /// In en, this message translates to:
  /// **'Mark as read'**
  String get newsMarkRead;

  /// No description provided for @newsMarkUnread.
  ///
  /// In en, this message translates to:
  /// **'Mark as to read'**
  String get newsMarkUnread;

  /// No description provided for @newsOpenOriginal.
  ///
  /// In en, this message translates to:
  /// **'Open on the site'**
  String get newsOpenOriginal;

  /// No description provided for @newsOpenFailed.
  ///
  /// In en, this message translates to:
  /// **'The article could not be opened.'**
  String get newsOpenFailed;

  /// No description provided for @newsCopyLink.
  ///
  /// In en, this message translates to:
  /// **'Copy the link'**
  String get newsCopyLink;

  /// No description provided for @newsLinkCopied.
  ///
  /// In en, this message translates to:
  /// **'Link copied.'**
  String get newsLinkCopied;

  /// No description provided for @newsSendToChat.
  ///
  /// In en, this message translates to:
  /// **'Send in chat'**
  String get newsSendToChat;

  /// No description provided for @newsSentToChat.
  ///
  /// In en, this message translates to:
  /// **'Sent to {name}.'**
  String newsSentToChat(String name);

  /// No description provided for @newsChatNone.
  ///
  /// In en, this message translates to:
  /// **'You have no conversations yet. Start one from the Chat section.'**
  String get newsChatNone;

  /// No description provided for @newsByAuthor.
  ///
  /// In en, this message translates to:
  /// **'By {author}'**
  String newsByAuthor(String author);

  /// No description provided for @newsOnlyStart.
  ///
  /// In en, this message translates to:
  /// **'This site puts only the beginning of its articles in the feed.'**
  String get newsOnlyStart;

  /// No description provided for @newsReadOnSite.
  ///
  /// In en, this message translates to:
  /// **'Read it all'**
  String get newsReadOnSite;

  /// No description provided for @newsMoreFrom.
  ///
  /// In en, this message translates to:
  /// **'More from {title}'**
  String newsMoreFrom(String title);

  /// No description provided for @newsReadingOptions.
  ///
  /// In en, this message translates to:
  /// **'Reading'**
  String get newsReadingOptions;

  /// No description provided for @newsTextSize.
  ///
  /// In en, this message translates to:
  /// **'Text size'**
  String get newsTextSize;

  /// No description provided for @newsLoadImages.
  ///
  /// In en, this message translates to:
  /// **'Show pictures'**
  String get newsLoadImages;

  /// No description provided for @chatNoticeCreated.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You created the group} other{{who} created the group}}'**
  String chatNoticeCreated(String self, String who);

  /// No description provided for @chatNoticeRenamed.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You renamed the group to “{title}”} other{{who} renamed the group to “{title}”}}'**
  String chatNoticeRenamed(String self, String who, String title);

  /// No description provided for @chatNoticeAdded.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You added {names}} other{{who} added {names}}}'**
  String chatNoticeAdded(String self, String who, String names);

  /// No description provided for @chatNoticeRemoved.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You removed {names}} other{{who} removed {names}}}'**
  String chatNoticeRemoved(String self, String who, String names);

  /// No description provided for @chatNoticeLeft.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You left the group} other{{who} left the group}}'**
  String chatNoticeLeft(String self, String who);

  /// No description provided for @chatNoticeAbout.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You changed the group description} other{{who} changed the group description}}'**
  String chatNoticeAbout(String self, String who);

  /// No description provided for @chatNoticePhoto.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You changed the group photo} other{{who} changed the group photo}}'**
  String chatNoticePhoto(String self, String who);

  /// No description provided for @chatNoticeRules.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You changed the group permissions} other{{who} changed the group permissions}}'**
  String chatNoticeRules(String self, String who);

  /// No description provided for @chatNoticePromoted.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You made {names} an administrator} other{{who} made {names} an administrator}}'**
  String chatNoticePromoted(String self, String who, String names);

  /// No description provided for @chatNoticeDemoted.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You took the administrator role from {names}} other{{who} took the administrator role from {names}}}'**
  String chatNoticeDemoted(String self, String who, String names);

  /// No description provided for @chatNoticeTransferred.
  ///
  /// In en, this message translates to:
  /// **'{self, select, true{You handed the group over to {names}} other{{who} handed the group over to {names}}}'**
  String chatNoticeTransferred(String self, String who, String names);

  /// No description provided for @chatGroupAboutChanged.
  ///
  /// In en, this message translates to:
  /// **'Group description changed'**
  String get chatGroupAboutChanged;

  /// No description provided for @chatGroupPhotoChanged.
  ///
  /// In en, this message translates to:
  /// **'Group photo changed'**
  String get chatGroupPhotoChanged;

  /// No description provided for @chatGroupRulesChanged.
  ///
  /// In en, this message translates to:
  /// **'Group permissions changed'**
  String get chatGroupRulesChanged;

  /// No description provided for @chatGroupPromoted.
  ///
  /// In en, this message translates to:
  /// **'New administrator'**
  String get chatGroupPromoted;

  /// No description provided for @chatGroupDemoted.
  ///
  /// In en, this message translates to:
  /// **'Administrator removed'**
  String get chatGroupDemoted;

  /// No description provided for @chatGroupTransferred.
  ///
  /// In en, this message translates to:
  /// **'The group has a new owner'**
  String get chatGroupTransferred;

  /// No description provided for @chatYou.
  ///
  /// In en, this message translates to:
  /// **'you'**
  String get chatYou;

  /// No description provided for @chatPreviewBy.
  ///
  /// In en, this message translates to:
  /// **'{name}: {text}'**
  String chatPreviewBy(String name, String text);

  /// No description provided for @chatPreviewYou.
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get chatPreviewYou;

  /// No description provided for @chatDraft.
  ///
  /// In en, this message translates to:
  /// **'Draft: {text}'**
  String chatDraft(String text);

  /// No description provided for @chatMute.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get chatMute;

  /// No description provided for @chatUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get chatUnmute;

  /// No description provided for @chatMuted.
  ///
  /// In en, this message translates to:
  /// **'Muted'**
  String get chatMuted;

  /// No description provided for @chatMarkRead.
  ///
  /// In en, this message translates to:
  /// **'Mark as read'**
  String get chatMarkRead;

  /// No description provided for @chatMarkUnread.
  ///
  /// In en, this message translates to:
  /// **'Mark as unread'**
  String get chatMarkUnread;

  /// No description provided for @chatClear.
  ///
  /// In en, this message translates to:
  /// **'Clear history'**
  String get chatClear;

  /// No description provided for @chatClearHint.
  ///
  /// In en, this message translates to:
  /// **'The messages disappear from your devices. The others keep them.'**
  String get chatClearHint;

  /// No description provided for @chatDeleteForMe.
  ///
  /// In en, this message translates to:
  /// **'Delete for me'**
  String get chatDeleteForMe;

  /// No description provided for @chatDeleteForAll.
  ///
  /// In en, this message translates to:
  /// **'Delete for everyone'**
  String get chatDeleteForAll;

  /// No description provided for @chatDeleteChoice.
  ///
  /// In en, this message translates to:
  /// **'Deleted for everyone, the message disappears from the chat of all the members. Deleted for you, the others keep it.'**
  String get chatDeleteChoice;

  /// No description provided for @chatDeleteForMeHint.
  ///
  /// In en, this message translates to:
  /// **'The message disappears from your devices. The others keep it.'**
  String get chatDeleteForMeHint;

  /// No description provided for @chatNotMember.
  ///
  /// In en, this message translates to:
  /// **'You are no longer in this group.'**
  String get chatNotMember;

  /// No description provided for @chatOnlyAdmins.
  ///
  /// In en, this message translates to:
  /// **'Only administrators can write here.'**
  String get chatOnlyAdmins;

  /// No description provided for @chatMessageNotFound.
  ///
  /// In en, this message translates to:
  /// **'The message is no longer in this chat.'**
  String get chatMessageNotFound;

  /// No description provided for @chatJoinConfirm.
  ///
  /// In en, this message translates to:
  /// **'Do you want to ask to join this group?'**
  String get chatJoinConfirm;

  /// No description provided for @chatJoinSent.
  ///
  /// In en, this message translates to:
  /// **'Request sent. The group appears here as soon as a device of who invited you is online.'**
  String get chatJoinSent;

  /// No description provided for @chatJoinOldLink.
  ///
  /// In en, this message translates to:
  /// **'This link was made by an older version and no longer works. Ask for a new one.'**
  String get chatJoinOldLink;

  /// No description provided for @groupInfo.
  ///
  /// In en, this message translates to:
  /// **'Group info'**
  String get groupInfo;

  /// No description provided for @groupMembersCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 member} other{{count} members}}'**
  String groupMembersCount(int count);

  /// No description provided for @groupEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit group'**
  String get groupEdit;

  /// No description provided for @groupAbout.
  ///
  /// In en, this message translates to:
  /// **'Description'**
  String get groupAbout;

  /// No description provided for @groupAboutHint.
  ///
  /// In en, this message translates to:
  /// **'What the group is about'**
  String get groupAboutHint;

  /// No description provided for @groupPhotoChange.
  ///
  /// In en, this message translates to:
  /// **'Change photo'**
  String get groupPhotoChange;

  /// No description provided for @groupPhotoRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove photo'**
  String get groupPhotoRemove;

  /// No description provided for @groupPhotoNotImage.
  ///
  /// In en, this message translates to:
  /// **'Choose an image.'**
  String get groupPhotoNotImage;

  /// No description provided for @groupAddPeople.
  ///
  /// In en, this message translates to:
  /// **'Add people'**
  String get groupAddPeople;

  /// No description provided for @groupAddSearch.
  ///
  /// In en, this message translates to:
  /// **'Search by name or @user@server'**
  String get groupAddSearch;

  /// No description provided for @groupAddNobody.
  ///
  /// In en, this message translates to:
  /// **'Nobody found.'**
  String get groupAddNobody;

  /// No description provided for @groupPermissions.
  ///
  /// In en, this message translates to:
  /// **'What members can do'**
  String get groupPermissions;

  /// No description provided for @groupPermissionsHint.
  ///
  /// In en, this message translates to:
  /// **'The owner and the administrators can always do everything.'**
  String get groupPermissionsHint;

  /// No description provided for @groupCanSend.
  ///
  /// In en, this message translates to:
  /// **'Write messages'**
  String get groupCanSend;

  /// No description provided for @groupCanAdd.
  ///
  /// In en, this message translates to:
  /// **'Add people'**
  String get groupCanAdd;

  /// No description provided for @groupCanEdit.
  ///
  /// In en, this message translates to:
  /// **'Change name, photo and description'**
  String get groupCanEdit;

  /// No description provided for @groupCanPin.
  ///
  /// In en, this message translates to:
  /// **'Pin messages'**
  String get groupCanPin;

  /// No description provided for @groupInvite.
  ///
  /// In en, this message translates to:
  /// **'Invite link'**
  String get groupInvite;

  /// No description provided for @groupInviteHint.
  ///
  /// In en, this message translates to:
  /// **'Whoever has the link can join the group. They enter when your device or the owner\'s is online.'**
  String get groupInviteHint;

  /// No description provided for @groupInviteCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy invite link'**
  String get groupInviteCopy;

  /// No description provided for @groupInviteReset.
  ///
  /// In en, this message translates to:
  /// **'Create a new link'**
  String get groupInviteReset;

  /// No description provided for @groupInviteResetHint.
  ///
  /// In en, this message translates to:
  /// **'The current link stops working.'**
  String get groupInviteResetHint;

  /// No description provided for @groupPromote.
  ///
  /// In en, this message translates to:
  /// **'Make administrator'**
  String get groupPromote;

  /// No description provided for @groupDemote.
  ///
  /// In en, this message translates to:
  /// **'Remove as administrator'**
  String get groupDemote;

  /// No description provided for @groupTransfer.
  ///
  /// In en, this message translates to:
  /// **'Hand the group over'**
  String get groupTransfer;

  /// No description provided for @groupTransferHint.
  ///
  /// In en, this message translates to:
  /// **'{name} becomes the owner and you stay as an administrator. Only {name} can give the group back.'**
  String groupTransferHint(String name);

  /// No description provided for @groupRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove from group'**
  String get groupRemove;

  /// No description provided for @groupRemoveHint.
  ///
  /// In en, this message translates to:
  /// **'{name} no longer gets the messages of the group.'**
  String groupRemoveHint(String name);

  /// No description provided for @groupLeaveOwnerHint.
  ///
  /// In en, this message translates to:
  /// **'You are the owner. The group goes to the first administrator, or to the first member.'**
  String get groupLeaveOwnerHint;

  /// No description provided for @groupOwnerUnknown.
  ///
  /// In en, this message translates to:
  /// **'The owner of this group is not known yet. It appears once a member who knows it is online with the latest version.'**
  String get groupOwnerUnknown;

  /// No description provided for @chatCamera.
  ///
  /// In en, this message translates to:
  /// **'Camera'**
  String get chatCamera;

  /// No description provided for @chatGallery.
  ///
  /// In en, this message translates to:
  /// **'Photos and videos'**
  String get chatGallery;

  /// No description provided for @chatFile.
  ///
  /// In en, this message translates to:
  /// **'File'**
  String get chatFile;

  /// No description provided for @chatCameraPhoto.
  ///
  /// In en, this message translates to:
  /// **'Photo'**
  String get chatCameraPhoto;

  /// No description provided for @chatCameraVideo.
  ///
  /// In en, this message translates to:
  /// **'Video'**
  String get chatCameraVideo;

  /// No description provided for @chatCameraSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get chatCameraSend;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en', 'it'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
    case 'it':
      return AppLocalizationsIt();
  }

  throw FlutterError(
      'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
      'an issue with the localizations generation tool. Please file an issue '
      'on GitHub with a reproducible sample app and the gen-l10n configuration '
      'that was used.');
}
