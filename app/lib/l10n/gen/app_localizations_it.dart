// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Italian (`it`).
class AppLocalizationsIt extends AppLocalizations {
  AppLocalizationsIt([String locale = 'it']) : super(locale);

  @override
  String get mediaQualityTitle => 'Qualità delle foto e dei video che invii';

  @override
  String get mediaQualityStandard => 'Standard: più leggeri e veloci';

  @override
  String get mediaQualityHigh => 'Alta: più dettagli, file più grandi';

  @override
  String mediaPreparingVideo(int percent) {
    return 'Preparazione del video… $percent%';
  }

  @override
  String get fileErrUnsupported =>
      'Questo file non si può usare: il formato non è supportato oppure è danneggiato.';

  @override
  String get fileErrUnreadable =>
      'Non riesco a leggere questo file. Se è su un cloud, controlla la connessione o scaricalo prima sul dispositivo.';

  @override
  String get fileErrTooLarge => 'Questo file è troppo grande.';

  @override
  String get fileReading => 'Apro il file…';

  @override
  String get visualFileTooLarge =>
      'Il file supera il limite di 20 MiB. Seleziona un video più breve o compresso.';

  @override
  String get visualTitle => 'Storie e Reel';

  @override
  String get visualStories => 'Storie';

  @override
  String get visualReels => 'Reel';

  @override
  String get visualEmpty => 'Nessun contenuto visivo disponibile';

  @override
  String get visualMore => 'Carica altro';

  @override
  String get visualDiscussion => 'Apri discussione';

  @override
  String get visualExpired => 'Questa storia è scaduta';

  @override
  String get visualNewReel => 'Nuovo reel';

  @override
  String get visualStoryPublicHint =>
      'Foto o video pubblico. La storia scompare dai feed di Fedi3 dopo 24 ore.';

  @override
  String get visualReelPublicHint =>
      'Video pubblico. I reel restano disponibili fino alla rimozione.';

  @override
  String get visualPickGallery => 'Galleria';

  @override
  String get visualRecordVideo => 'Registra video';

  @override
  String get visualPickStoryHint => 'Scegli una foto o un video';

  @override
  String get visualPickReelHint => 'Scegli un video';

  @override
  String get visualCaption => 'Didascalia (facoltativa)';

  @override
  String get visualCameraDenied =>
      'Consenti l\'accesso a fotocamera e microfono nelle impostazioni di sistema per scattare da qui.';

  @override
  String get visualCameraUnavailable =>
      'Fotocamera non disponibile. Puoi comunque scegliere dalla galleria.';

  @override
  String get visualCameraRetry => 'Riprova';

  @override
  String get visualFlash => 'Flash';

  @override
  String get visualFlipCamera => 'Cambia fotocamera';

  @override
  String get visualShutterHintStory =>
      'Tocca per una foto, tieni premuto per un video';

  @override
  String get visualShutterHintReel => 'Tocca o tieni premuto per registrare';

  @override
  String get visualRetake => 'Rifai';

  @override
  String get visualShareStory => 'La tua storia';

  @override
  String get visualShareReel => 'Condividi';

  @override
  String get visualStopRecording => 'Ferma registrazione';

  @override
  String get visualTakePhoto => 'Scatta foto';

  @override
  String get appTitle => 'Fedi3';

  @override
  String get navTimeline => 'Home';

  @override
  String get navCompose => 'Componi';

  @override
  String get navNotifications => 'Notifiche';

  @override
  String get navSearch => 'Cerca';

  @override
  String get navChat => 'Chat';

  @override
  String get settingsRelaysHint =>
      'Scegli i relay, scopri i peer e controlla la connettività.';

  @override
  String get navRelays => 'Relay';

  @override
  String get navSettings => 'Impostazioni';

  @override
  String get save => 'Salva';

  @override
  String get cancel => 'Annulla';

  @override
  String get ok => 'OK';

  @override
  String err(String error) {
    return 'Errore: $error';
  }

  @override
  String get copy => 'Copia';

  @override
  String get copied => 'Copiato';

  @override
  String get enabled => 'Attivo';

  @override
  String get disabled => 'Disattivo';

  @override
  String get coreAuthErrorTitle => 'Autenticazione del core non riuscita';

  @override
  String get coreAuthErrorHint =>
      'Verifica il token interno nelle impostazioni di sicurezza. Se hai avviato un core di sviluppo separato, usa lo stesso token oppure arrestalo e avvia il core dall’app.';

  @override
  String get networkErrorTitle => 'Problema di rete';

  @override
  String get networkErrorHint => 'Controlla la connessione e riprova.';

  @override
  String get networkErrorRetry => 'Riprova';

  @override
  String get coreOnline => 'Core online';

  @override
  String get relayRefusedTitle => 'Il relay non riconosce questo dispositivo';

  @override
  String get relayRefusedShort => 'Accesso al relay rifiutato';

  @override
  String get relayRefusedHint =>
      'Il token dell’account salvato qui non è quello registrato sul relay, che quindi non accetta file da questo dispositivo e non gli consegna i messaggi. Su un dispositivo dove l’account funziona apri Impostazioni → Avanzate → Server e connessione e copia il Token dell’account sul relay senza salvare. Incollalo qui nella stessa pagina e salva. Se nessun dispositivo funziona, chiedi un nuovo token a chi gestisce il relay. Non rimuovere l’account da questo dispositivo.';

  @override
  String get relayRefusedFix => 'Come rimediare';

  @override
  String get relayRefusedOpen => 'Inserisci il token';

  @override
  String get coreOffline => 'Core offline';

  @override
  String get searchTitle => 'Cerca';

  @override
  String get searchHint => 'Cerca post, utenti, hashtag';

  @override
  String get searchTabPosts => 'Post';

  @override
  String get searchTabUsers => 'Utenti';

  @override
  String get searchTabHashtags => 'Hashtag';

  @override
  String get searchRecent => 'Ricerche recenti';

  @override
  String get searchClearHistory => 'Cancella cronologia';

  @override
  String get searchNoResults => 'Nessun risultato';

  @override
  String get searchShowingFor => 'Risultati per';

  @override
  String get searchSourceTitle => 'Dove cercare';

  @override
  String get searchScopeNetwork => 'Tutta la rete Fedi3';

  @override
  String get searchScopeNetworkHint =>
      'Questo dispositivo e i relay, che si scambiano i post pubblici';

  @override
  String get searchScopeDevice => 'Solo questo dispositivo';

  @override
  String get searchScopeDeviceHint =>
      'I post già arrivati qui. Quello che scrivi non esce dal dispositivo';

  @override
  String get searchFromTitle => 'Scritto da';

  @override
  String get searchFromHint => 'nome o nome@server';

  @override
  String get searchContentMedia => 'Con media';

  @override
  String get searchContentLinks => 'Con link';

  @override
  String get searchContentPolls => 'Con sondaggi';

  @override
  String get searchPeriodTitle => 'Periodo';

  @override
  String get searchPeriodAny => 'Sempre';

  @override
  String get searchPeriodDay => 'Ultime 24 ore';

  @override
  String get searchPeriodWeek => 'Ultima settimana';

  @override
  String get searchPeriodMonth => 'Ultimo mese';

  @override
  String get searchPeriodYear => 'Ultimo anno';

  @override
  String get searchTips =>
      'Puoi anche scrivere \"parole esatte\", -parola per escluderla, #hashtag e from:nome.';

  @override
  String get searchNetworkUnavailable =>
      'Il relay non risponde: questi sono solo i post su questo dispositivo.';

  @override
  String get searchNoResultsHint =>
      'Si trovano solo i post pubblici. Prova con meno parole o togli un filtro.';

  @override
  String get searchClear => 'Cancella';

  @override
  String searchTagCount(int count) {
    return '$count post';
  }

  @override
  String get chatTitle => 'Chat';

  @override
  String get chatThreadTitle => 'Conversazione';

  @override
  String get chatNewTitle => 'Nuova chat';

  @override
  String get chatNewTooltip => 'Avvia una nuova chat';

  @override
  String get chatNewMissingFields => 'Aggiungi destinatari e un messaggio.';

  @override
  String get chatNewFailed => 'Creazione chat non riuscita.';

  @override
  String get chatRecipients => 'Destinatari';

  @override
  String get chatRecipientsHint =>
      'es. @alice@example.com, https://server/users/bob';

  @override
  String get chatMessage => 'Messaggio';

  @override
  String get chatMessageHint => 'Scrivi un messaggio…';

  @override
  String get chatCreate => 'Crea';

  @override
  String get chatSend => 'Invia';

  @override
  String get chatRefresh => 'Aggiorna';

  @override
  String get chatThreadsEmpty => 'Nessuna chat';

  @override
  String get chatE2eBadge => 'Cifrata end-to-end';

  @override
  String get announcementsTitle => 'Annunci';

  @override
  String get announcementsSubtitle => 'Aggiornamenti ufficiali dai maintainer';

  @override
  String get announcementsEmpty => 'Nessun annuncio disponibile.';

  @override
  String get announcementsRefresh => 'Aggiorna';

  @override
  String get announcementsNewAlert => 'Nuovi annunci dai maintainer';

  @override
  String get announcementsOpen => 'Apri';

  @override
  String get announcementsOffline =>
      'Impossibile raggiungere il repository: mostro l’ultima copia salvata.';

  @override
  String get announcementsSource => 'Sorgente Git';

  @override
  String announcementsLastSync(String when) {
    return 'Ultimo controllo: $when';
  }

  @override
  String get announcementsMarkRead => 'Segna come letti';

  @override
  String get chatSelectThreadHint =>
      'Seleziona una conversazione per leggerla qui.';

  @override
  String get chatEmptyHint =>
      'Le conversazioni cifrate end-to-end appariranno qui.';

  @override
  String get chatEmpty => 'Nessun messaggio';

  @override
  String get chatNoMessages => 'Nessun messaggio';

  @override
  String get chatDirectMessage => 'Messaggio diretto';

  @override
  String get chatGroup => 'Chat di gruppo';

  @override
  String get chatMessageDeleted => 'Messaggio eliminato';

  @override
  String get chatMessageEmpty => 'Messaggio vuoto';

  @override
  String get chatEdit => 'Modifica';

  @override
  String get chatDelete => 'Elimina';

  @override
  String get chatEditTitle => 'Modifica messaggio';

  @override
  String get chatDeleteTitle => 'Elimina messaggio';

  @override
  String get chatSave => 'Salva';

  @override
  String get chatNewDmTab => 'Messaggio';

  @override
  String get chatNewGroupTab => 'Gruppo';

  @override
  String get chatNewSearchHint => 'Cerca tra i contatti reciproci';

  @override
  String get chatNewMutualEmpty => 'Nessun contatto reciproco';

  @override
  String get chatNewMutualHint =>
      'Segui qualcuno e fatti seguire per iniziare una chat.';

  @override
  String get chatNewSortTitle => 'Ordina';

  @override
  String get chatNewSortInteractions => 'Interazioni';

  @override
  String get chatNewSortAlpha => 'A-Z';

  @override
  String chatNewInteractions(int count) {
    return 'Interazioni: $count';
  }

  @override
  String get chatNewGroupName => 'Nome del gruppo';

  @override
  String get chatNewGroupNameHint => 'Es. Team progetto';

  @override
  String get chatNewCreateGroup => 'Crea gruppo';

  @override
  String chatNewSelectedCount(int count) {
    return '$count selezionati';
  }

  @override
  String get chatNewGroupDefault => 'Gruppo';

  @override
  String get chatRoleOwner => 'Proprietario';

  @override
  String get chatRoleAdmin => 'Amministratore';

  @override
  String get callAudio => 'Chiamata audio';

  @override
  String get callVideo => 'Chiamata video';

  @override
  String get callIncoming => 'Chiamata in arrivo';

  @override
  String get callMissed => 'Chiamata persa';

  @override
  String get callMissedVideo => 'Videochiamata persa';

  @override
  String get callIncomingVideo => 'Videochiamata';

  @override
  String get callIncomingAudio => 'Chiamata audio';

  @override
  String get callAccept => 'Accetta';

  @override
  String get callDecline => 'Rifiuta';

  @override
  String get chatAudioNote => 'Nota audio';

  @override
  String get chatVideoNote => 'Video messaggio';

  @override
  String get chatSendNote => 'Invia nota';

  @override
  String get voicePlay => 'Riproduci';

  @override
  String get voicePause => 'Pausa';

  @override
  String get voiceResume => 'Continua a registrare';

  @override
  String get voiceListen => 'Ferma e ascolta';

  @override
  String get voiceDiscard => 'Elimina';

  @override
  String get voiceRecordFailed =>
      'Impossibile registrare. Controlla il microfono.';

  @override
  String get videoRecordFailed =>
      'Impossibile registrare. Controlla la fotocamera e il microfono.';

  @override
  String get callNoPermission => 'Permesso microfono negato';

  @override
  String get callMute => 'Microfono';

  @override
  String get callUnmute => 'Riattiva microfono';

  @override
  String get callCamera => 'Fotocamera';

  @override
  String get callScreenShare => 'Condividi schermo';

  @override
  String get callEnd => 'Termina';

  @override
  String get callConnecting => 'Connessione…';

  @override
  String get callWaiting => 'In attesa…';

  @override
  String get callNoAnswer => 'Nessuna risposta';

  @override
  String get callReconnecting => 'Riconnessione…';

  @override
  String get callRinging => 'Sta squillando…';

  @override
  String get callEnded => 'Chiamata terminata';

  @override
  String get callEndedDeclined => 'Chiamata rifiutata';

  @override
  String get callEndedBusy => 'In un\'altra chiamata';

  @override
  String get callEndedLost => 'Connessione persa';

  @override
  String get callEndedFailed => 'Impossibile avviare la chiamata';

  @override
  String get callMicrophoneHint =>
      'Controlla il microfono, il suo permesso e la rete, poi richiama.';

  @override
  String get callReturn => 'Torna alla chiamata';

  @override
  String get callWeakConnection => 'Connessione debole';

  @override
  String get callSpeaker => 'Vivavoce';

  @override
  String get callCameraFailed => 'Impossibile accendere la fotocamera.';

  @override
  String get callScreenShareFailed => 'Impossibile condividere lo schermo.';

  @override
  String get chatSearchAllTitle => 'Cerca nelle chat';

  @override
  String get chatSearchAllHint => 'Cerca in tutte le conversazioni';

  @override
  String get chatSearchTooltip => 'Cerca nei messaggi';

  @override
  String get chatSearchHint => 'Cerca nella chat';

  @override
  String get chatSearchNoResults => 'Nessun messaggio trovato';

  @override
  String get chatForward => 'Inoltra';

  @override
  String get chatForwardTitle => 'Inoltra a…';

  @override
  String get chatForwarded => 'Messaggio inoltrato';

  @override
  String get chatMediaFallback => 'Allegato';

  @override
  String get chatPreviewPhoto => 'Foto';

  @override
  String get chatPreviewVideo => 'Video';

  @override
  String get chatPreviewAudio => 'Audio';

  @override
  String chatPreviewAttachments(int count) {
    return '$count allegati';
  }

  @override
  String get chatNewMessage => 'Nuovo messaggio';

  @override
  String get chatNewMessageBody => 'Hai ricevuto un nuovo messaggio.';

  @override
  String get chatOpen => 'Apri';

  @override
  String get chatGif => 'GIF';

  @override
  String get chatGifSearchHint => 'Cerca GIF…';

  @override
  String get chatGifEmpty => 'Nessuna GIF trovata';

  @override
  String get chatGifMissingKey =>
      'Aggiungi una API key GIF nelle impostazioni per abilitare la ricerca.';

  @override
  String get chatEdited => 'modificato';

  @override
  String get chatRecordingEmpty => 'Non è stato registrato nulla. Riprova.';

  @override
  String get chatStatusPending => 'In attesa';

  @override
  String get chatStatusQueued => 'In coda';

  @override
  String get chatStatusSent => 'Inviato';

  @override
  String get chatStatusDelivered => 'Consegnato';

  @override
  String get chatStatusSeenAll => 'Letto da tutti';

  @override
  String get chatStatusSeen => 'Visto';

  @override
  String get chatReply => 'Rispondi';

  @override
  String get chatReplyClear => 'Annulla risposta';

  @override
  String get chatReplyUnknown => 'Messaggio originale';

  @override
  String get chatMembers => 'Membri';

  @override
  String get chatReact => 'Reagisci';

  @override
  String get chatDeleteThread => 'Elimina chat';

  @override
  String get chatDeleteThreadHint =>
      'La chat verrà rimossa dal tuo dispositivo.';

  @override
  String get chatDeleteGroup => 'Elimina gruppo';

  @override
  String get chatDeleteGroupHint =>
      'Il gruppo verrà eliminato per tutti i membri.';

  @override
  String get chatLeaveGroup => 'Esci dal gruppo';

  @override
  String get chatLeaveGroupHint =>
      'Il gruppo resterà disponibile per gli altri membri.';

  @override
  String get chatLatest => 'Vai all’ultimo messaggio';

  @override
  String get chatMoreActions => 'Altre azioni';

  @override
  String get chatPin => 'Fissa chat';

  @override
  String get chatUnpin => 'Rimuovi fissata';

  @override
  String get chatPinMessage => 'Fissa messaggio';

  @override
  String get chatUnpinMessage => 'Rimuovi messaggio fissato';

  @override
  String get chatPinned => 'Messaggio fissato';

  @override
  String get chatPinnedMessage => 'MESSAGGIO FISSATO';

  @override
  String get chatUnpinned => 'Messaggio rimosso dai fissati';

  @override
  String get chatInviteCopied => 'Link invito copiato';

  @override
  String get chatJoinTitle => 'Unisciti a un gruppo';

  @override
  String get chatJoinHint => 'Incolla il link invito (fedi3://chat/...)';

  @override
  String get chatJoinAction => 'Unisciti';

  @override
  String get chatJoinInvalid => 'Link invito non valido';

  @override
  String chatTyping(String name) {
    return '$name sta scrivendo…';
  }

  @override
  String get chatTypingDirect => 'sta scrivendo…';

  @override
  String chatTypingTwo(String first, String second) {
    return '$first e $second scrivono…';
  }

  @override
  String get chatTypingMany => 'Più persone scrivono…';

  @override
  String chatSeenBy(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Visto da $count persone',
      one: 'Visto da 1 persona',
    );
    return '$_temp0';
  }

  @override
  String get chatSeenNotYet => 'Non ancora visto';

  @override
  String get chatSeenByNobody => 'Nessuno l\'ha ancora visto';

  @override
  String chatSeenAt(String when) {
    return 'Visto: $when';
  }

  @override
  String get coreStart => 'Avvia core';

  @override
  String get coreStop => 'Ferma core';

  @override
  String get timelineEmptyHint =>
      'Segui persone o esplora il Fediverso per riempire questa timeline.';

  @override
  String get timelineEmptyFilterHint =>
      'Nessun post corrisponde ai filtri in uso.';

  @override
  String get listNoItems => 'Nessun elemento';

  @override
  String get listEnd => 'Fine';

  @override
  String get listLoadMore => 'Carica altro';

  @override
  String timelineNewPosts(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count nuovi post',
      one: '1 nuovo post',
    );
    return '$_temp0';
  }

  @override
  String get timelineRefreshTitle => 'Aggiorna';

  @override
  String get timelineRefreshHint =>
      'Recupera ciò che è stato pubblicato mentre eri offline';

  @override
  String get activityBoost => 'Boost';

  @override
  String get activityReply => 'Rispondi';

  @override
  String get activityLike => 'Mi piace';

  @override
  String get activityReact => 'Reazione';

  @override
  String get activityReplyTitle => 'Rispondi';

  @override
  String get activityReplyHint => 'Scrivi una risposta…';

  @override
  String get activityCancel => 'Annulla';

  @override
  String get activitySend => 'Invia';

  @override
  String get activityUnsupported => 'Elemento non supportato';

  @override
  String get activityViewRaw => 'Mostra raw';

  @override
  String get activityHideRaw => 'Nascondi raw';

  @override
  String get noteInReplyTo => 'In risposta a';

  @override
  String noteBoostedBy(String name) {
    return 'Boost di $name';
  }

  @override
  String get noteThreadTitle => 'Conversazione';

  @override
  String get noteLoadingThread => 'Caricamento…';

  @override
  String get noteShowReplies => 'Mostra risposte';

  @override
  String get noteHideReplies => 'Nascondi risposte';

  @override
  String get noteLoadingReplies => 'Caricamento risposte…';

  @override
  String noteRepliesShow(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Mostra $count risposte',
      one: 'Mostra 1 risposta',
    );
    return '$_temp0';
  }

  @override
  String get noteRepliesNone => 'Nessuna risposta da mostrare';

  @override
  String get noteInteractionsShow => 'Mostra chi';

  @override
  String get noteInteractionsLocal => 'Quelli noti a questo dispositivo';

  @override
  String get noteLikedBy => 'Piace a';

  @override
  String get noteBoostsOf => 'Boost di';

  @override
  String get noteQuotedBy => 'Citato da';

  @override
  String get noteOpenConversation => 'Apri la conversazione';

  @override
  String threadReplies(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count risposte',
      one: '1 risposta',
      zero: 'Ancora nessuna risposta',
    );
    return '$_temp0';
  }

  @override
  String get threadOrderTooltip => 'Ordine delle risposte';

  @override
  String get threadOrderOldest => 'Dalla più vecchia';

  @override
  String get threadOrderNewest => 'Dalla più recente';

  @override
  String get threadLookingForReplies => 'Cerco altre risposte…';

  @override
  String get threadLookingForEarlier => 'Cerco i post precedenti…';

  @override
  String get threadEarlierMissing =>
      'Il server dei post precedenti di questa conversazione ora non risponde.';

  @override
  String get threadEarlierHidden =>
      'Questa è una risposta a un post cancellato o non pubblico, che non puoi vedere.';

  @override
  String noteInteractionsMore(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'e altre $count persone, che il server del post non nomina',
      one: 'e un\'altra persona, che il server del post non nomina',
    );
    return '$_temp0';
  }

  @override
  String get noteMoreReactions => 'Mostra tutte le reazioni';

  @override
  String get noteAuthorTag => 'Autore';

  @override
  String get threadReplyMissing => 'Questa risposta non si può mostrare qui';

  @override
  String threadReplyMissingFrom(String author) {
    return 'La risposta di $author non si può mostrare qui';
  }

  @override
  String get threadOpenInBrowser => 'Apri nel browser';

  @override
  String threadShowAll(int count) {
    return 'Mostra tutta la conversazione ($count)';
  }

  @override
  String get noteReactionAdd => 'Aggiungi reazione';

  @override
  String get noteContentWarning => 'Contenuto sensibile';

  @override
  String get noteShowContent => 'Mostra';

  @override
  String get noteHideContent => 'Nascondi';

  @override
  String get noteActions => 'Azioni';

  @override
  String get noteEdit => 'Modifica';

  @override
  String get noteDelete => 'Elimina';

  @override
  String get noteDeleted => 'Nota eliminata';

  @override
  String get noteEditTitle => 'Modifica post';

  @override
  String get noteEditSave => 'Salva';

  @override
  String get noteEditMissingAudience => 'Destinatario mancante';

  @override
  String get noteDeleteTitle => 'Elimina nota';

  @override
  String get noteDeleteHint => 'Sei sicuro di voler eliminare questa nota?';

  @override
  String get noteDeleteConfirm => 'Elimina';

  @override
  String get noteDeleteMissingAudience => 'Destinatario mancante';

  @override
  String get timeAgoJustNow => 'adesso';

  @override
  String timeAgoMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minuti fa',
      one: '1 minuto fa',
    );
    return '$_temp0';
  }

  @override
  String timeAgoHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count ore fa',
      one: '1 ora fa',
    );
    return '$_temp0';
  }

  @override
  String timeAgoDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count giorni fa',
      one: '1 giorno fa',
    );
    return '$_temp0';
  }

  @override
  String timeAgoMonths(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count mesi fa',
      one: '1 mese fa',
    );
    return '$_temp0';
  }

  @override
  String timeAgoYears(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count anni fa',
      one: '1 anno fa',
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
    return '$count g';
  }

  @override
  String get firstRunTitle => 'Benvenuto';

  @override
  String get firstRunIntro =>
      'Il tuo social, sul tuo dispositivo. Federato, privato, solo tuo.';

  @override
  String get firstRunLoginTitle => 'Ho già un account';

  @override
  String get firstRunLoginHint =>
      'Accedi con un account Fedi3 che hai già configurato.';

  @override
  String get firstRunCreateTitle => 'Crea nuovo account';

  @override
  String get firstRunCreateHint =>
      'Crea la tua identità in pochi secondi, ti guidiamo passo passo.';

  @override
  String get inviteTitle => 'Invita qualcuno';

  @override
  String get inviteTileHint =>
      'Un link e un QR per portare gli amici su Fedi3.';

  @override
  String get inviteHint =>
      'Chi apre questo link può installare Fedi3, creare un account sul tuo relay e seguirti.';

  @override
  String get inviteUnavailable =>
      'Il tuo account non ha un indirizzo relay pubblico, quindi non c\'è un link da condividere.';

  @override
  String get inviteRelayOutdated =>
      'Il tuo relay non ha ancora la pagina di invito: va aggiornato prima di condividere il link.';

  @override
  String get inviteShare => 'Condividi l\'invito';

  @override
  String inviteShareText(String url) {
    return 'Vieni su Fedi3 con me: $url';
  }

  @override
  String get inviteHaveOne => 'Ho un invito';

  @override
  String get inviteLinkLabel => 'Link di invito';

  @override
  String get inviteInvalid => 'Questo non è un invito di Fedi3.';

  @override
  String get inviteContinue => 'Continua';

  @override
  String inviteReceived(String handle) {
    return '$handle ti ha invitato';
  }

  @override
  String get inviteReceivedHint =>
      'Crea un account e lo troverai già tra le persone da seguire. Userai il suo relay, oppure puoi sceglierne un altro.';

  @override
  String get starterTitle => 'Chi seguire';

  @override
  String get starterHint =>
      'Scegli qualche account per riempire la tua Home. Puoi smettere di seguirli quando vuoi.';

  @override
  String get starterTileHint =>
      'Persone del tuo relay ed elenchi per argomento.';

  @override
  String get starterInvitedBy => 'Chi ti ha invitato';

  @override
  String get starterRelayPeople => 'Sul tuo relay';

  @override
  String get starterRelayPeopleHint =>
      'Persone che usano Fedi3 vicino a te nella rete.';

  @override
  String get starterSelectAll => 'Seleziona tutti';

  @override
  String get starterSelectNone => 'Deseleziona tutti';

  @override
  String starterFollow(int count) {
    return 'Segui $count';
  }

  @override
  String get starterSkip => 'Non ora';

  @override
  String starterFollowed(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Ora segui $count account',
      one: 'Ora segui 1 account',
    );
    return '$_temp0';
  }

  @override
  String starterFollowFailed(String accounts) {
    return 'Non raggiungibili in questo momento: $accounts';
  }

  @override
  String get onboardingErrClosedRelay =>
      'Questo relay è solo su invito. Scegline un altro, oppure incolla qui sopra il codice che ti ha dato chi lo gestisce.';

  @override
  String get onboardingErrUserTaken =>
      'Questo nome utente è già usato su questo relay. Scegline un altro.';

  @override
  String get firstRunRelayPreviewTitle => 'Anteprima rete relay';

  @override
  String get firstRunRelayPreviewRelays => 'Relay';

  @override
  String get firstRunRelayPreviewPeers => 'Peer';

  @override
  String get firstRunRelayPreviewEmpty => 'Nessun dato disponibile';

  @override
  String get firstRunRelayPreviewError =>
      'Impossibile caricare l\'anteprima relay.';

  @override
  String get relayDirectoryTitle => 'Directory relay';

  @override
  String get relayDirectoryHint =>
      'Relay pubblicati in relays/relays.json, ordinati per la latenza misurata da questo dispositivo.';

  @override
  String get relayDirectoryRefresh => 'Aggiorna';

  @override
  String get relayDirectoryMeasuring => 'Misura della latenza…';

  @override
  String get relayDirectoryEmpty => 'Nessun relay disponibile';

  @override
  String relayDirectoryError(String error) {
    return 'Directory non disponibile: $error';
  }

  @override
  String get relayDirectoryAddYours => 'Aggiungi il tuo relay';

  @override
  String get relayDirectoryUse => 'Usa';

  @override
  String relayDirectoryRank(int rank) {
    return '#$rank';
  }

  @override
  String get relayDirectoryTapHint => 'Tocca un relay per usarlo.';

  @override
  String relayLatencyMs(int ms) {
    return '$ms ms';
  }

  @override
  String get relayLatencyOffline => 'non raggiungibile';

  @override
  String get relayLatencyTlsMismatch => 'host TLS non corrispondente';

  @override
  String get relayLatencyTlsCertificate => 'certificato TLS non valido';

  @override
  String get relayLatencyTimeout => 'timeout';

  @override
  String get relayLatencyHttpError => 'errore HTTP';

  @override
  String get relayLatencyNetworkError => 'errore di rete';

  @override
  String relayLatencyMeasuredAt(String time) {
    return 'Misurata alle $time';
  }

  @override
  String get onboardingCreateTitle => 'Crea account';

  @override
  String get onboardingCreateIntro =>
      'Compila i campi necessari. Il core verrà avviato automaticamente dopo il salvataggio.';

  @override
  String get onboardingLoginTitle => 'Login';

  @override
  String get onboardingLoginIntro =>
      'Usa un dispositivo dove hai già fatto l\'accesso: con un codice QR oppure con un file di backup. Non devi scrivere nessuna chiave.';

  @override
  String get onboardingImportBackup => 'Importa un file di backup';

  @override
  String get onboardingRelaySelect => 'Selezione relay';

  @override
  String get onboardingRelayDiscover => 'Scopri';

  @override
  String get onboardingRelayDiscovering => 'Ricerca…';

  @override
  String get onboardingRelayListHint =>
      'Scegli un relay dalla lista condivisa o inseriscilo manualmente.';

  @override
  String get onboardingRelayPick => 'Seleziona un relay';

  @override
  String get onboardingRelayCustom => 'Usa impostazioni relay personalizzate';

  @override
  String get onboardingAdvanced => 'Impostazioni avanzate';

  @override
  String get onboardingRecoveryTitle => 'Chiave di recupero';

  @override
  String get onboardingInstanceUrl => 'URL istanza (https://...)';

  @override
  String get onboardingRecoveryCode => 'Secondo codice (relay token)';

  @override
  String get onboardingRecoveryCodeField => 'Chiave di recupero';

  @override
  String get onboardingTwoCodes => 'Ho due codici separati';

  @override
  String get onboardingErrSecondCode =>
      'Questa chiave è stata creata da una versione precedente: inserisci anche il secondo codice (relay token) che avevi salvato insieme.';

  @override
  String get onboardingInviteCode => 'Codice d’invito del relay';

  @override
  String get onboardingErrInviteShort =>
      'Il codice d’invito è troppo corto (minimo 16 caratteri).';

  @override
  String get editAccountRelayToken => 'Token dell’account sul relay';

  @override
  String get editAccountRelayTokenHint =>
      'Creato dall’app. Cambialo solo per ricollegare un dispositivo che il relay non riconosce.';

  @override
  String get securityInternalTokenDev =>
      'Solo per sviluppatori. Non serve conoscerlo né salvarlo.';

  @override
  String get securityShowRecoveryKey => 'Mostra chiave di recupero';

  @override
  String get onboardingConnect => 'Connetti';

  @override
  String get onboardingManualConfig => 'Configura manualmente';

  @override
  String get onboardingRecoveryHint =>
      'Conserva questa chiave in un posto sicuro: ti serve per entrare nel tuo account da un altro dispositivo o dopo un ripristino. Chi la conosce può entrare al posto tuo.';

  @override
  String get onboardingCopy => 'Copia';

  @override
  String get composeTitle => 'Componi';

  @override
  String composeCharCount(int used, int max) {
    return '$used/$max';
  }

  @override
  String composeCoreNotRunning(String settings, String start) {
    return 'Core non avviato: vai in $settings e premi $start.';
  }

  @override
  String get composeWhatsHappening => 'Scrivi cosa pensi.';

  @override
  String get composePublic => 'Pubblico';

  @override
  String get composePublicHint => 'Se off: solo follower';

  @override
  String get backgroundServiceTitle => 'Notifiche in background';

  @override
  String get backgroundServiceHint =>
      'Messaggi, chiamate e avvisi arrivano anche con l\'app chiusa.';

  @override
  String get backgroundServiceRunning => 'Servizio attivo';

  @override
  String get backgroundServiceIdle => 'Servizio in pausa (app in primo piano)';

  @override
  String get backgroundSetupTitle => 'Non perdere chiamate e messaggi';

  @override
  String get backgroundSetupBody =>
      'Android ha bisogno del tuo permesso per far ricevere a Fedi3 chiamate e messaggi quando è chiuso.';

  @override
  String get backgroundSetupNotifications => 'Notifiche';

  @override
  String get backgroundSetupNotificationsHint =>
      'Mostra i nuovi messaggi e chi ti chiama.';

  @override
  String get backgroundSetupServiceHint =>
      'Aspetta le novità mentre l\'app è chiusa.';

  @override
  String get backgroundSetupBattery => 'Nessun limite della batteria';

  @override
  String get backgroundSetupBatteryHint =>
      'Chiamate e messaggi arrivano subito, anche a schermo spento.';

  @override
  String get backgroundSetupFullScreen => 'Chiamate a schermo bloccato';

  @override
  String get backgroundSetupFullScreenHint =>
      'Una chiamata accende lo schermo e rispondi senza sbloccare.';

  @override
  String get backgroundSetupAllow => 'Consenti';

  @override
  String get backgroundSetupDone => 'Consentito';

  @override
  String get backgroundNotificationsTitle => 'Consenti le notifiche';

  @override
  String get backgroundNotificationsHint =>
      'Android non permette a Fedi3 di mostrare notifiche, quindi non vedi né messaggi né chiamate. Tocca per consentirle.';

  @override
  String get backgroundBatteryTitle => 'Consenti le chiamate a schermo spento';

  @override
  String get backgroundBatteryHint =>
      'Android limita Fedi3 per risparmiare batteria, quindi chiamate e messaggi possono arrivare tardi. Tocca per togliere il limite.';

  @override
  String get backgroundFullScreenTitle =>
      'Mostra le chiamate a schermo bloccato';

  @override
  String get backgroundFullScreenHint =>
      'Android non permette a una chiamata in arrivo di accendere lo schermo. Tocca per consentirlo.';

  @override
  String get backgroundServiceNotificationBody => 'Controllo nuove attività';

  @override
  String get pushSourceTitle => 'Come arrivano le novità';

  @override
  String get pushSourceGoogle => 'Google';

  @override
  String pushSourceApp(String app) {
    return '$app (UnifiedPush)';
  }

  @override
  String get pushSourceDirect => 'Connessione diretta';

  @override
  String get pushWorks =>
      'Il telefono viene svegliato solo quando arriva qualcosa. Il segnale non dice chi ha scritto né cosa.';

  @override
  String get pushStarting =>
      'Collegamento in corso. Nel frattempo Fedi3 controlla da sé.';

  @override
  String get pushDirect =>
      'Fedi3 resta attivo e controlla da sé. Consuma più batteria.';

  @override
  String get pushNoGoogle =>
      'Questo telefono non ha i servizi Google: Fedi3 resta attivo e controlla da sé.';

  @override
  String get pushNoApp =>
      'L\'app che avevi scelto non è più installata: Fedi3 resta attivo e controlla da sé.';

  @override
  String get pushNoRelay =>
      'Il tuo relay non sa ancora svegliare il telefono: Fedi3 resta attivo e controlla da sé.';

  @override
  String get pushNoAccountRelay =>
      'Il tuo account non usa un relay, quindi niente può svegliare il telefono: Fedi3 resta attivo da sé. Consuma più batteria.';

  @override
  String get pushRefused =>
      'Il servizio di push non risponde: Fedi3 resta attivo e controlla da sé. Riprova quando apri l\'app.';

  @override
  String get pushNeedsApp =>
      'Per usare UnifiedPush installa un\'app come ntfy, poi torna qui.';

  @override
  String get composeAddMediaTitle => 'Aggiungi media';

  @override
  String get composeAddMediaHint => 'Immagini, video o audio';

  @override
  String get composeDropMediaTitle => 'Trascina qui i tuoi media';

  @override
  String get composeDropMediaHint =>
      'Immagini, video o audio — oppure scegli i file';

  @override
  String get composeChooseFiles => 'Scegli file';

  @override
  String get composeAddMediaPath => 'Aggiungi media (path)';

  @override
  String get replyRemoveAttachment => 'Rimuovi allegato';

  @override
  String get composeAddMedia => 'Allega media';

  @override
  String get composeDropHere => 'Trascina qui i file per allegare';

  @override
  String get composeClearDraft => 'Svuota bozza';

  @override
  String get composeDraftSaved => 'Bozza salvata';

  @override
  String get composeDraftRestored => 'Bozza ripristinata';

  @override
  String get composeDraftCleared => 'Bozza eliminata';

  @override
  String get composeDraftResumeTooltip => 'Riprendi bozza';

  @override
  String get composeDraftDeleteTooltip => 'Elimina bozza';

  @override
  String get composeQuickHint => 'Cosa succede nel Fediverso?';

  @override
  String get translationTitle => 'Traduzione';

  @override
  String get translationHint => 'Impostazioni DeepL o DeepLX';

  @override
  String get translationProviderLabel => 'Provider';

  @override
  String get translationProviderDeepL => 'DeepL';

  @override
  String get translationProviderDeepLX => 'DeepLX';

  @override
  String get translationAuthKeyLabel => 'Chiave API';

  @override
  String get translationAuthKeyHint => 'Chiave API DeepL';

  @override
  String get translationUseProLabel => 'Account Pro';

  @override
  String get translationUseProHint =>
      'Usa api.deepl.com invece di api-free.deepl.com';

  @override
  String get translationDeepLXUrlLabel => 'Endpoint DeepLX';

  @override
  String get translationDeepLXUrlHint => 'https://…/translate';

  @override
  String get translationDeepLHint =>
      'Serve una chiave API di DeepL. Quella gratuita si crea su deepl.com, nella pagina del tuo account.';

  @override
  String get translationDeepLXHint =>
      'Scrivi l\'indirizzo completo del tuo servizio DeepLX. Quello pubblico ora chiede una chiave personale dentro l\'indirizzo.';

  @override
  String get noteTranslateSetup =>
      'La traduzione non è configurata: servono una chiave DeepL o l\'indirizzo di un servizio DeepLX.';

  @override
  String get noteTranslateRefused =>
      'Il servizio di traduzione ha risposto senza tradurre. Controlla la chiave o l\'indirizzo nelle impostazioni.';

  @override
  String get noteTranslateOpenSettings => 'Impostazioni di traduzione';

  @override
  String get scanCameraUnavailable => 'La fotocamera non è disponibile';

  @override
  String get scanCameraUnavailableHint =>
      'Consenti a Fedi3 di usare la fotocamera nelle impostazioni di sistema, poi riprova.';

  @override
  String get translationTimeoutLabel => 'Timeout';

  @override
  String translationTimeoutValue(int seconds) {
    String _temp0 = intl.Intl.pluralLogic(
      seconds,
      locale: localeName,
      other: '$seconds secondi',
      one: '$seconds secondo',
    );
    return '$_temp0';
  }

  @override
  String translationTargetLabel(String lang) {
    return 'Lingua di destinazione: $lang';
  }

  @override
  String get noteTranslate => 'Traduci';

  @override
  String get noteShowTranslation => 'Mostra traduzione';

  @override
  String get noteShowOriginal => 'Mostra originale';

  @override
  String noteTranslatedFrom(String lang) {
    return 'Tradotto da $lang';
  }

  @override
  String noteTranslateFailed(String error) {
    return 'Traduzione non riuscita: $error';
  }

  @override
  String get composePost => 'Pubblica';

  @override
  String get composeAttachments => 'Allegati';

  @override
  String composeMediaId(String id) {
    return 'mediaId=$id';
  }

  @override
  String get composeFileFallback => 'file';

  @override
  String get composeMediaFilePathLabel => 'Percorso file media (desktop/dev)';

  @override
  String get composeMediaFilePathHint =>
      'C:\\\\path\\\\img.png oppure /home/user/img.png';

  @override
  String get composeNotUploaded => 'Non caricato';

  @override
  String get composeQueuedOk => 'OK: in coda per la consegna';

  @override
  String get composeErrEmptyContent => 'ERR: contenuto vuoto';

  @override
  String composeErrUnableReadFile(String error) {
    return 'ERR: impossibile leggere il file: $error';
  }

  @override
  String composeErrUnablePickFile(String error) {
    return 'ERR: selezione file fallita: $error';
  }

  @override
  String composeErrInvalidMediaType(String type) {
    return 'ERR: tipo media non valido: $type';
  }

  @override
  String composeErrGeneric(String error) {
    return 'Errore: $error';
  }

  @override
  String get settingsSearchHint => 'Cerca nelle impostazioni';

  @override
  String get settingsNothingFound => 'Nessuna impostazione trovata';

  @override
  String get settingsPrivacySection => 'Privacy e sicurezza';

  @override
  String get settingsLookSection => 'App';

  @override
  String get settingsAdvanced => 'Avanzate';

  @override
  String get settingsAdvancedPageHint => 'Server, relay, rete e diagnostica';

  @override
  String get settingsAccentName => 'Colore';

  @override
  String get uiEmojiPickerHint => 'Dimensione, colonne e stile';

  @override
  String get settingsSaved => 'Impostazioni salvate';

  @override
  String get settingsTitle => 'Impostazioni';

  @override
  String get settingsCore => 'Core';

  @override
  String settingsCoreRunning(int handle) {
    return 'In esecuzione (handle=$handle)';
  }

  @override
  String get settingsCoreStopped => 'Fermo';

  @override
  String get savedTitle => 'Salvati';

  @override
  String get savedHint => 'Disponibili anche offline';

  @override
  String get savedEmptyTitle => 'Nessun post salvato';

  @override
  String get savedEmptyHint =>
      'Tocca il segnalibro su un post per ritrovarlo qui.';

  @override
  String get savedRefresh => 'Aggiorna salvati';

  @override
  String get settingsAccount => 'Account';

  @override
  String get settingsFollowSection => 'Follow / Unfollow';

  @override
  String get settingsActorUrlLabel => 'Actor URL (https://...)';

  @override
  String get settingsFollow => 'Segui';

  @override
  String get settingsUnfollow => 'Non seguire più';

  @override
  String get settingsAdvancedDev => 'Avanzate';

  @override
  String get settingsAdvancedDevHint => 'Start/Stop + status migrazione';

  @override
  String get profileEditTitle => 'Profilo';

  @override
  String get profileEditAction => 'Modifica profilo';

  @override
  String get profileLoadMore => 'Carica altri';

  @override
  String get profileEditHint => 'Profilo pubblico, avatar, banner, campi';

  @override
  String get profileDisplayName => 'Nome visualizzato';

  @override
  String get profileBio => 'Bio';

  @override
  String get profileFollowers => 'Follower';

  @override
  String get profileFollowing => 'Seguiti';

  @override
  String get profileTabReplies => 'Risposte';

  @override
  String get profileFollowed => 'Segui già';

  @override
  String get profileRequested => 'Richiesta inviata';

  @override
  String get profileMessage => 'Messaggio';

  @override
  String profileUnfollowTitle(String name) {
    return 'Smettere di seguire $name?';
  }

  @override
  String get profileCopyHandle => 'Copia indirizzo';

  @override
  String get profileHandleCopied => 'Indirizzo copiato';

  @override
  String get profileDiscardTitle => 'Scartare le modifiche?';

  @override
  String get profileDiscard => 'Scarta';

  @override
  String get profileKeepEditing => 'Continua a modificare';

  @override
  String get profileFieldRemove => 'Rimuovi campo';

  @override
  String get profileChoosePhoto => 'Scegli una foto';

  @override
  String get profileAvatar => 'Avatar';

  @override
  String get profileBanner => 'Banner';

  @override
  String get profileFilePathHint => 'Percorso file (desktop)';

  @override
  String get profileUpload => 'Carica';

  @override
  String get profileSave => 'Salva';

  @override
  String get profileSavedOk => 'Profilo salvato';

  @override
  String profileErrSave(String error) {
    return 'Salvataggio fallito: $error';
  }

  @override
  String profileErrUpload(String error) {
    return 'Upload fallito: $error';
  }

  @override
  String get profileErrCoreNotRunning => 'Core non avviato.';

  @override
  String get profileFieldsTitle => 'Campi profilo';

  @override
  String get profileFieldAdd => 'Aggiungi campo';

  @override
  String get profileFieldEdit => 'Modifica campo';

  @override
  String get profileFieldName => 'Nome';

  @override
  String get profileFieldValue => 'Valore';

  @override
  String get profileFieldNameEmpty => '(vuoto)';

  @override
  String get privacyTitle => 'Privacy';

  @override
  String get privacyHint => 'Chi può seguirti, risponderti e citarti';

  @override
  String get privacyLockedAccount =>
      'Account privato (approvazione follow manuale)';

  @override
  String get privacyLockedAccountHint =>
      'Se attivo, le richieste di follow richiedono approvazione.';

  @override
  String get telemetrySectionTitle => 'Diagnostica';

  @override
  String get telemetryEnabled => 'Diagnostica locale';

  @override
  String get telemetryEnabledHint =>
      'Salva errori e informazioni sulle prestazioni su questo dispositivo. Nessun invio automatico: puoi esportare il log manualmente.';

  @override
  String get telemetryMonitoringEnabled =>
      'Monitoraggio client (debug/staging)';

  @override
  String get telemetryMonitoringHint =>
      'Mantieni un log diagnostico locale per il troubleshooting.';

  @override
  String get telemetryOpen => 'Apri diagnostica';

  @override
  String get telemetryTitle => 'Diagnostica';

  @override
  String get telemetryRefresh => 'Aggiorna';

  @override
  String get telemetryExport => 'Esporta';

  @override
  String get telemetryExportEmpty => 'Nessuna diagnostica da esportare';

  @override
  String get telemetryClear => 'Svuota';

  @override
  String get telemetryEmpty => 'Nessuna diagnostica';

  @override
  String get securityTitle => 'Sicurezza';

  @override
  String get securityHint => 'Notifiche, blocco dell’app e chiave di recupero';

  @override
  String get securityInternalToken => 'Token interno';

  @override
  String get securityInternalTokenHint =>
      'Protegge il collegamento tra l’app e il suo motore interno';

  @override
  String get securityRegenerate => 'Rigenera';

  @override
  String get securityHintInternalEndpoints =>
      'Tieni questo token privato. Se esposto, altri nella tua rete potrebbero chiamare endpoint interni.';

  @override
  String get moderationTitle => 'Moderazione';

  @override
  String get moderationHintTitle =>
      'Account bloccati e silenziati, parole silenziate, server bloccati';

  @override
  String get networkingTitle => 'Rete';

  @override
  String get networkingHintTitle =>
      'Relay e collegamenti diretti tra dispositivi';

  @override
  String get networkingRelay => 'Relay public base URL';

  @override
  String get networkingRelayWs => 'Relay WebSocket';

  @override
  String get networkingBind => 'Bind locale';

  @override
  String get networkingP2p => 'P2P';

  @override
  String get networkingRelaysTitle => 'Discovery relay';

  @override
  String networkingRelaysCount(int count) {
    return '$count relay noti';
  }

  @override
  String get networkingRelaysEmpty => 'Nessun relay';

  @override
  String get networkingRelayDirectoryTitle => 'Directory relay condivisa';

  @override
  String get networkingRelayDirectoryHint =>
      'Ordinati per latenza misurata da questo dispositivo. Aggiorna per riprovare.';

  @override
  String get relayAdminTitle => 'Relay admin';

  @override
  String get relayAdminHint => 'Gestisci utenti relay e audit';

  @override
  String get relayAdminRelayWsLabel => 'Relay WS';

  @override
  String get relayAdminTokenLabel => 'Token admin';

  @override
  String get relayAdminTokenHint => 'Incolla token admin';

  @override
  String get relayAdminTokenMissing =>
      'Aggiungi un token admin per usare il relay admin.';

  @override
  String get relayAdminUsers => 'Utenti';

  @override
  String get relayAdminAudit => 'Audit';

  @override
  String get relayAdminRegister => 'Registra';

  @override
  String get relayAdminRegisterHint => 'username (es. alice)';

  @override
  String get relayAdminUsername => 'Username';

  @override
  String get relayAdminGenerateToken => 'Genera token';

  @override
  String get relayAdminRotate => 'Ruota token';

  @override
  String get relayAdminEnable => 'Abilita';

  @override
  String get relayAdminDisable => 'Disabilita';

  @override
  String get relayAdminDelete => 'Elimina';

  @override
  String get relayAdminAuditFailed => 'Fallito';

  @override
  String get relayAdminUserEnabled => 'Attivo';

  @override
  String get relayAdminUserDisabled => 'Disattivo';

  @override
  String get relayAdminUserSearchHint => 'Cerca utenti…';

  @override
  String relayAdminDeleteConfirm(String username) {
    return 'Eliminare l\'utente $username?';
  }

  @override
  String get relayAdminAuditExport => 'Esporta audit';

  @override
  String relayAdminAuditExported(String path) {
    return 'Audit esportato: $path';
  }

  @override
  String get relayAdminAuditSearchHint => 'Cerca audit…';

  @override
  String get relayAdminAuditFailedOnly => 'Solo falliti';

  @override
  String get relayAdminAuditReverse => 'Ordine inverso';

  @override
  String relayAdminUsersCount(int count) {
    return 'Utenti: $count';
  }

  @override
  String relayAdminUsersDisabledCount(int count) {
    return 'Disattivi: $count';
  }

  @override
  String get relayAdminAuditLast => 'Ultimo audit';

  @override
  String get networkingRelaysError => 'Sync relay non riuscita';

  @override
  String get networkingApRelays => 'ActivityPub relays';

  @override
  String get networkingApRelaysEmpty => 'Nessun AP relay configurato';

  @override
  String get networkingEditAccount => 'Modifica account/networking';

  @override
  String get networkingHint =>
      'Alcune modifiche richiedono il riavvio del core.';

  @override
  String get backupTitle => 'Backup';

  @override
  String get backupHint =>
      'Porta il tuo account su un altro dispositivo con un file';

  @override
  String get backupExportTitle => 'Esporta';

  @override
  String get backupExportSave => 'Salva file backup';

  @override
  String get backupExportCopy => 'Copia JSON backup';

  @override
  String get backupExportOk => 'OK: copiato negli appunti';

  @override
  String get backupExportSaved => 'OK: file backup salvato';

  @override
  String get backupImportTitle => 'Importa';

  @override
  String get backupImportHint => 'Incolla qui un backup copiato in precedenza.';

  @override
  String get backupImportApply => 'Importa ora';

  @override
  String get backupImportFile => 'Importa da file';

  @override
  String get backupImportOk => 'OK: importato (core riavviato)';

  @override
  String backupErr(String error) {
    return 'Errore backup: $error';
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
  String get presenceChangeTooltip => 'Cambia stato';

  @override
  String get suggestedTitle => 'Account suggeriti';

  @override
  String get suggestedHint =>
      'Persone attive nel Fediverso che potresti seguire';

  @override
  String get trendingTitle => 'Scopri';

  @override
  String get trendingHint => 'Hashtag in tendenza nel Fediverso';

  @override
  String get presenceTitle => 'Stato';

  @override
  String get presenceHint => 'Scegli come apparire agli altri.';

  @override
  String get presenceOnline => 'Online';

  @override
  String get presenceBusy => 'Occupato';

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
    return 'Errore: $error';
  }

  @override
  String get relaysTitle => 'Relay';

  @override
  String get relaysCurrent => 'Relay attuale';

  @override
  String get relaysOnlineUsers => 'Utenti online';

  @override
  String get relaysOnlinePeers => 'Peer online';

  @override
  String get relaysTotalUsers => 'Utenti conosciuti';

  @override
  String get relaysPeersSeen => 'Peer visti';

  @override
  String get relaysRelayCount => 'Relay nella mesh';

  @override
  String get relaysViewRaw => 'Mostra telemetria grezza';

  @override
  String get relaysTelemetry => 'Telemetria';

  @override
  String get relaysKnown => 'Relay conosciuti';

  @override
  String relaysLastSeenLabel(String time) {
    return 'Visto l\'ultima volta $time';
  }

  @override
  String relaysLastSeen(String ms) {
    return 'last_seen=$ms';
  }

  @override
  String get relaysPeersTitle => 'Peer conosciuti';

  @override
  String get relaysPeersSearchHint => 'Cerca peer';

  @override
  String get relaysPeersEmpty => 'Nessun peer trovato';

  @override
  String relaysDevices(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count dispositivi',
      one: '1 dispositivo',
    );
    return '$_temp0';
  }

  @override
  String get relaysRecommended => 'Consigliato';

  @override
  String relaysLatency(int ms) {
    return 'Latenza: $ms ms';
  }

  @override
  String get relaysCoverageTitle => 'Copertura ricerca';

  @override
  String relaysCoverageUsers(int indexed, int total) {
    return '$indexed/$total utenti indicizzati';
  }

  @override
  String relaysCoverageLast(String ms) {
    return 'Ultima indicizzazione: $ms';
  }

  @override
  String get onboardingTitle => 'Setup Fedi3';

  @override
  String get onboardingIntro =>
      'Crea la tua istanza locale e collegala a un relay (per compatibilità con le istanze legacy).';

  @override
  String get onboardingUsername => 'Username';

  @override
  String get onboardingDomain => 'Domain (handle: user@domain)';

  @override
  String get onboardingRelayPublicUrl =>
      'Relay public URL (https://relay... oppure http://127.0.0.1:8787)';

  @override
  String get onboardingRelayWs =>
      'Relay WS (wss://... oppure ws://127.0.0.1:8787)';

  @override
  String get onboardingRelayToken => 'Relay token';

  @override
  String get onboardingBind => 'Local bind (host:port)';

  @override
  String get onboardingEnableP2p => 'Abilita P2P';

  @override
  String get onboardingSave => 'Salva e apri app';

  @override
  String get onboardingRelayTokenTooShort =>
      'Relay token troppo corto (min 16 caratteri).';

  @override
  String get editAccountTitle => 'Modifica account';

  @override
  String get editAccountSave => 'Salva';

  @override
  String get editAccountCoreRunningWarning =>
      'Core in esecuzione: verrà fermato automaticamente prima di salvare per evitare incoerenze.';

  @override
  String get editAccountRelayPublicUrl =>
      'Relay public URL (https://relay.example.com)';

  @override
  String get editAccountRelayWs => 'Relay WS (wss://relay.example.com)';

  @override
  String get devCoreTitle => 'Controlli core (dev)';

  @override
  String get devCoreConfigSaved => 'Config (salvata)';

  @override
  String get devCoreStart => 'Avvia';

  @override
  String get devCoreStop => 'Ferma';

  @override
  String get devCoreFetchMigration => 'Leggi status migrazione';

  @override
  String devCoreVersion(String version) {
    return 'Versione core: $version';
  }

  @override
  String devCoreNotLoaded(String error) {
    return 'Core non caricato: $error';
  }

  @override
  String get notificationsTitle => 'Notifiche';

  @override
  String get notificationsEmpty => 'Nessuna notifica';

  @override
  String get notificationsToday => 'Oggi';

  @override
  String get notificationsYesterday => 'Ieri';

  @override
  String get notificationsThisWeek => 'Questa settimana';

  @override
  String get notificationsEarlier => 'Precedenti';

  @override
  String get notificationsCoreNotRunning => 'Core non avviato.';

  @override
  String get notificationsGeneric => 'Notifica';

  @override
  String get notificationsFollow => 'Nuovo follower';

  @override
  String get notificationsFollowAccepted => 'Follow accettato';

  @override
  String get notificationsFollowRejected => 'Follow rifiutato';

  @override
  String get notificationsLike => 'Ha messo Mi piace al tuo post';

  @override
  String get notificationsReact => 'Ha reagito al tuo post';

  @override
  String get notificationsBoost => 'Ha boostato il tuo post';

  @override
  String get notificationsMentionOrReply => 'Menzione / risposta';

  @override
  String get notificationsPostNoText => 'Post senza testo';

  @override
  String get notificationsPostUnavailable =>
      'Questo post non è più disponibile';

  @override
  String get uiSettingsTitle => 'Aspetto e lingua';

  @override
  String get uiSettingsHint => 'Tema, lingua, densità, dimensione testo';

  @override
  String get uiLanguage => 'Lingua';

  @override
  String get uiLanguageSystem => 'Default sistema';

  @override
  String get uiTheme => 'Tema';

  @override
  String get uiThemeSystem => 'Sistema';

  @override
  String get uiThemeLight => 'Chiaro';

  @override
  String get uiThemeDark => 'Scuro';

  @override
  String get uiDensity => 'Densità';

  @override
  String get uiDensityNormal => 'Normale';

  @override
  String get uiDensityCompact => 'Compatta';

  @override
  String get uiAccent => 'Colore accento';

  @override
  String get uiFontSize => 'Dimensione testo';

  @override
  String get uiFontSizeHint => 'Influisce su tutta l\'app';

  @override
  String get gifSettingsTitle => 'GIF';

  @override
  String get gifSettingsHint => 'API key Giphy';

  @override
  String get gifProviderLabel => 'Provider';

  @override
  String get gifProviderHint =>
      'Usa una API key personale per abilitare la ricerca.';

  @override
  String get gifProviderTenor => 'Tenor';

  @override
  String get gifProviderGiphy => 'Giphy';

  @override
  String get gifApiKeyLabel => 'API key';

  @override
  String get gifApiKeyHint => 'Incolla la API key di Giphy';

  @override
  String get gifSettingsDefaultHint =>
      'Puoi usare la key predefinita di Giphy per ora.';

  @override
  String get gifSettingsUseDefault => 'Usa key predefinita';

  @override
  String get composeContentWarningTitle => 'Avviso sul contenuto';

  @override
  String get composeContentWarningHint =>
      'Nascondi il contenuto dietro un avviso';

  @override
  String get composeContentWarningTextLabel => 'Testo avviso';

  @override
  String get composeSensitiveMediaTitle => 'Media sensibili';

  @override
  String get composeSensitiveMediaHint => 'Segna i media come sensibili';

  @override
  String get composeEmojiButton => 'Emoji';

  @override
  String get composeMfmCheatsheet => 'MFM cheatsheet';

  @override
  String get composerBlockStyle => 'Stile blocco';

  @override
  String get composerParagraph => 'Paragrafo';

  @override
  String get composerH1 => 'Titolo 1';

  @override
  String get composerH2 => 'Titolo 2';

  @override
  String get composerH3 => 'Titolo 3';

  @override
  String get composerQuote => 'Citazione';

  @override
  String get composerFont => 'Carattere';

  @override
  String get composerSans => 'Sans serif';

  @override
  String get composerSerif => 'Serif';

  @override
  String get composerMono => 'Monospazio';

  @override
  String get composerSize => 'Dimensione';

  @override
  String get composerSizeS => 'Piccolo';

  @override
  String get composerSizeL => 'Grande';

  @override
  String get composerSizeXL => 'Molto grande';

  @override
  String get composerAlignLeft => 'Allinea a sinistra';

  @override
  String get composerAlignCenter => 'Centra';

  @override
  String get composerAlignRight => 'Allinea a destra';

  @override
  String get composerUndo => 'Annulla';

  @override
  String get composerRedo => 'Ripeti';

  @override
  String get composerEdit => 'Modifica';

  @override
  String get composerPreview => 'Anteprima';

  @override
  String get composerBold => 'Grassetto';

  @override
  String get composerItalic => 'Corsivo';

  @override
  String get composerStrike => 'Barrato';

  @override
  String get composerCode => 'Codice';

  @override
  String get composerLink => 'Link';

  @override
  String get composerBulletList => 'Elenco puntato';

  @override
  String get composerNumberedList => 'Elenco numerato';

  @override
  String get composerDivider => 'Separatore';

  @override
  String get composerEmoji => 'Emoji';

  @override
  String composerStats(int words, int chars, int minutes) {
    return '$words parole · $chars caratteri · $minutes min di lettura';
  }

  @override
  String get composerPreviewMode => 'Anteprima live';

  @override
  String get composerPreviewEmpty => 'Scrivi qualcosa per vedere l’anteprima.';

  @override
  String get composerInsertLink => 'Inserisci link';

  @override
  String get composerLinkUrl => 'URL';

  @override
  String get composerInsert => 'Inserisci';

  @override
  String get composeMfmCheatsheetTitle => 'MFM cheatsheet';

  @override
  String get composeMfmCheatsheetBody =>
      '**grassetto** -> grassetto\n*corsivo* -> corsivo\n~~barrato~~ -> barrato\n`codice` -> codice in linea\n#tag -> hashtag\n:emoji: -> emoji personalizzata\nA capo: nuova linea';

  @override
  String get close => 'Chiudi';

  @override
  String get trayShow => 'Apri Fedi3';

  @override
  String get trayQuit => 'Chiudi Fedi3';

  @override
  String get trayTooltip => 'Fedi3 resta in esecuzione in background';

  @override
  String trayUnread(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Fedi3: $count notifiche da leggere',
      one: 'Fedi3: 1 notifica da leggere',
    );
    return '$_temp0';
  }

  @override
  String get composeVisibilityTitle => 'Visibilità';

  @override
  String get composeVisibilityHint => 'Chi può vedere questo post';

  @override
  String get composeVisibilityPublic => 'Pubblico';

  @override
  String get composeVisibilityHome => 'Home';

  @override
  String get composeVisibilityFollowers => 'Solo follower';

  @override
  String get composeVisibilityDirect => 'Diretto';

  @override
  String get composeVisibilityPublicHint =>
      'Chiunque, anche nelle timeline pubbliche';

  @override
  String get composeVisibilityHomeHint =>
      'Chiunque, ma non nelle timeline pubbliche';

  @override
  String get composeVisibilityFollowersHint => 'Solo le persone che ti seguono';

  @override
  String get composeVisibilityDirectOnly => 'Solo la persona che indichi';

  @override
  String get composeVisibilityPrivate => 'Privato, cifrato';

  @override
  String get composeVisibilityFriendsHint =>
      'Solo gli amici che hai scelto. Cifrato, non si può condividere';

  @override
  String get composeVisibilityCommunityHint =>
      'Solo i membri di questa comunità. Cifrato';

  @override
  String get privateTitle => 'Privato';

  @override
  String get privateTooltip => 'Privato: amici e comunità';

  @override
  String get privateFriends => 'Amici';

  @override
  String get privateCommunities => 'Comunità';

  @override
  String get privateCommunity => 'Comunità';

  @override
  String get privateWrite => 'Scrivi';

  @override
  String get privateWriteFriends => 'Scrivi agli amici';

  @override
  String get privateDelete => 'Elimina';

  @override
  String get privateDeleteTitle => 'Eliminare il post?';

  @override
  String get privateDeleteHint => 'Sparisce anche per chi lo ha ricevuto.';

  @override
  String get privateAnswerHint => 'Scrivi una risposta';

  @override
  String get privateAnswerAuthorOnly => 'Solo l\'autore legge la tua risposta';

  @override
  String get privateAnswerAllFriends => 'La leggono tutti i tuoi amici';

  @override
  String get privateAnswerCommunity => 'La leggono i membri della comunità';

  @override
  String privateAnswerOnlyTo(String name) {
    return 'Risposta solo per $name';
  }

  @override
  String get privateFriendsTitle => 'I tuoi amici';

  @override
  String privateFriendsCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count amici',
      one: '1 amico',
      zero: 'Nessun amico scelto',
    );
    return '$_temp0';
  }

  @override
  String get privateFriendsHeaderHint =>
      'Scegli chi legge i post per gli amici';

  @override
  String get privateFriendsExplain =>
      'I post \"per gli amici\" arrivano cifrati solo alle persone di questo elenco. Nessuno vede l\'elenco, nemmeno loro, e nessuno viene avvisato quando lo cambi.';

  @override
  String get privateFriendsEmpty =>
      'Aggiungi qualcuno tra chi ti segue per iniziare.';

  @override
  String get privateFriendsAdd => 'Aggiungi amici';

  @override
  String get privateFriendsRemove => 'Togli dagli amici';

  @override
  String privateFriendsUnreachable(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count account non aggiunti: non possono leggere i post cifrati',
      one: '1 account non aggiunto: non può leggere i post cifrati',
    );
    return '$_temp0';
  }

  @override
  String get privateFriendsNoPosts => 'Ancora nessun post per gli amici';

  @override
  String get privateFriendsNoPostsHint =>
      'Qui trovi i post che scrivi per i tuoi amici e quelli di chi ti ha scelto come amico.';

  @override
  String get privateFriendOf => 'Ti hanno scelto come amico';

  @override
  String get privateFriendOfHint =>
      'Ricevi i loro post per gli amici. Se esci non li ricevi più.';

  @override
  String get privateFriendOfLeave => 'Esci';

  @override
  String get privatePickSearch => 'Cerca tra chi ti segue';

  @override
  String get privatePickHint =>
      'Puoi scegliere chi ti segue e usa Fedi3: solo loro possono leggere i post cifrati.';

  @override
  String get privatePickEmpty => 'Nessuno da aggiungere';

  @override
  String get privatePickEmptyHint =>
      'Compaiono qui le persone che ti seguono e usano Fedi3.';

  @override
  String get privateCommunitiesEmpty => 'Nessuna comunità';

  @override
  String get privateCommunitiesEmptyHint =>
      'Una comunità è uno spazio privato e cifrato: solo i membri leggono e scrivono i post.';

  @override
  String get privateCommunityNew => 'Nuova comunità';

  @override
  String get privateCommunityNewHint =>
      'Dai un nome alla comunità, poi scegli chi invitare.';

  @override
  String get privateCommunityName => 'Nome della comunità';

  @override
  String get privateCommunityCreate => 'Crea';

  @override
  String get privateCommunityInvite => 'Invita persone';

  @override
  String privateCommunityMembers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count membri',
      one: '1 membro',
    );
    return '$_temp0';
  }

  @override
  String get privateCommunityOwner => 'Ha creato la comunità';

  @override
  String get privateCommunityRemove => 'Togli dalla comunità';

  @override
  String get privateCommunityRename => 'Rinomina';

  @override
  String get privateCommunityLeave => 'Esci dalla comunità';

  @override
  String get privateCommunityLeaveHint =>
      'Non riceverai più i suoi post e quelli che hai spariranno da questo account.';

  @override
  String get privateCommunityDelete => 'Elimina la comunità';

  @override
  String get privateCommunityDeleteHint =>
      'La comunità e i suoi post spariscono per tutti i membri.';

  @override
  String get privateCommunityNoPosts => 'Ancora nessun post';

  @override
  String get privateCommunityNoPostsHint =>
      'Scrivi il primo: lo leggeranno solo i membri.';

  @override
  String get composeFormat => 'Formato del testo';

  @override
  String get composeMoveUp => 'Sposta su';

  @override
  String get composeMoveDown => 'Sposta giù';

  @override
  String get composeRemoveMedia => 'Togli allegato';

  @override
  String get composeVisibilityDirectLabel => 'Destinatario diretto';

  @override
  String get composeVisibilityDirectHint => '@utente@host o URL attore';

  @override
  String get composeVisibilityDirectMissing => 'Serve un destinatario diretto';

  @override
  String get composeExpand => 'Scrivi un post';

  @override
  String get composeExpandTitle => 'Editor';

  @override
  String get uiEmojiPaletteTitle => 'Palette emoji';

  @override
  String get uiEmojiPaletteHint => 'Modifica emoji rapide';

  @override
  String get emojiPaletteAddLabel => 'Aggiungi emoji';

  @override
  String get emojiPaletteAddHint => '😀 o :shortcode:';

  @override
  String get emojiPaletteAddButton => 'Aggiungi';

  @override
  String get emojiPaletteEmpty => 'Nessuna emoji.';

  @override
  String get emojiPickerTitle => 'Emoji';

  @override
  String get emojiPickerClose => 'Chiudi';

  @override
  String get emojiPickerSearchLabel => 'Cerca';

  @override
  String get emojiPickerSearchHint => 'Emoji o :shortcode:';

  @override
  String get emojiPickerPalette => 'Palette';

  @override
  String get emojiPickerRecent => 'Recenti';

  @override
  String get emojiPickerCommon => 'Comuni';

  @override
  String get emojiPickerCustom => 'Emoji custom';

  @override
  String get reactionPickerTitle => 'Reazioni';

  @override
  String get reactionPickerClose => 'Chiudi';

  @override
  String get reactionPickerSearchLabel => 'Cerca o personalizza';

  @override
  String get reactionPickerSearchHint => 'Emoji o :shortcode:';

  @override
  String get reactionPickerRecent => 'Recenti';

  @override
  String get reactionPickerCommon => 'Comuni';

  @override
  String get reactionPickerNoteEmojis => 'Emoji della nota';

  @override
  String get reactionPickerGlobalEmojis => 'Emoji globali';

  @override
  String get uiEmojiPickerTitle => 'Selettore emoji';

  @override
  String get uiEmojiPickerSizeLabel => 'Dimensione';

  @override
  String get uiEmojiPickerColumnsLabel => 'Colonne';

  @override
  String get uiEmojiPickerStyleLabel => 'Stile emoji custom';

  @override
  String get uiEmojiPickerStyleImage => 'Immagine';

  @override
  String get uiEmojiPickerStyleText => 'Testo';

  @override
  String get uiEmojiPickerPresetLabel => 'Preset';

  @override
  String get uiEmojiPickerPresetCompact => 'Compatto';

  @override
  String get uiEmojiPickerPresetComfort => 'Comodo';

  @override
  String get uiEmojiPickerPresetLarge => 'Grande';

  @override
  String get uiEmojiPickerPreviewLabel => 'Anteprima';

  @override
  String get p2pRelayReserveLabel =>
      'P2P relay reserve (multiaddr, una per riga)';

  @override
  String get postDeliveryModeLabel => 'Modalità consegna post';

  @override
  String get postDeliveryP2pRelay => 'P2P + Relay (fallback dopo 5s)';

  @override
  String get postDeliveryP2pOnly => 'Solo P2P (mai relay)';

  @override
  String get webrtcSectionTitle => 'WebRTC (ICE/TURN)';

  @override
  String get webrtcSectionHint =>
      'Usa TURN/STUN come fallback P2P (consigliato)';

  @override
  String get webrtcAutofill => 'Auto-popola ICE da relay';

  @override
  String get conferenceBadge =>
      'Media instradati dall\'host · non cifrati end-to-end';

  @override
  String get conferenceSectionTitle => 'Conferenze scalabili (SFU)';

  @override
  String get conferenceSectionHint =>
      'Le chiamate di gruppo instradano i media tramite l\'host invece di una mesh completa: meno upload, ma i media non sono cifrati end-to-end';

  @override
  String get webrtcIceUrlsLabel => 'WebRTC ICE URLs (una per riga)';

  @override
  String get webrtcIceUsernameLabel => 'WebRTC ICE username';

  @override
  String get webrtcIceCredentialLabel => 'WebRTC ICE credential';

  @override
  String get fileTypeJson => 'JSON';

  @override
  String get notificationsMarkAllRead => 'Segna tutto come letto';

  @override
  String get notificationsFilterAll => 'Tutte';

  @override
  String get notificationsFilterMentions => 'Menzioni';

  @override
  String get notificationsFilterReactions => 'Reazioni';

  @override
  String get notificationsFilterFollows => 'Follow';

  @override
  String get notificationsFilterBoosts => 'Boost';

  @override
  String get notificationsFilterLikes => 'Like';

  @override
  String get notificationsFollowedBack => 'Follow restituito';

  @override
  String get notificationsFollowBack => 'Segui anche tu';

  @override
  String notificationsFollowBackFailed(String error) {
    return 'Follow restituito fallito: $error';
  }

  @override
  String get notificationsReply => 'Rispondi';

  @override
  String get timelineFiltersTooltip => 'Filtri';

  @override
  String get timelineFiltersTitle => 'Filtri';

  @override
  String get timelineFilterMedia => 'Media';

  @override
  String get timelineFilterReply => 'Risposte';

  @override
  String get timelineFilterBoost => 'Boost';

  @override
  String get timelineFilterMention => 'Menzioni di te';

  @override
  String get mediaDownload => 'Scarica';

  @override
  String get mediaShare => 'Condividi';

  @override
  String get uiAutoplayTitle => 'Riproduci i video da soli';

  @override
  String get uiAutoplayHint => 'Nel feed, senza audio e solo con il Wi-Fi';

  @override
  String get mediaAutoplayOn => 'Riproduzione automatica attiva';

  @override
  String get mediaAutoplayOff => 'Riproduzione automatica disattivata';

  @override
  String get mediaMuted => 'Muto';

  @override
  String get mediaSoundOn => 'Audio attivo';

  @override
  String get mediaOpenInBrowser => 'Apri nel browser';

  @override
  String get mediaCannotPlay => 'Questo file non può essere riprodotto qui.';

  @override
  String get mediaOnlyOnSite =>
      'Questo video si può guardare solo sul suo sito.';

  @override
  String get mediaDownloaded => 'Scaricato';

  @override
  String mediaDownloadFailed(String error) {
    return 'Download fallito: $error';
  }

  @override
  String get noteThreadMuted => 'Thread silenziato';

  @override
  String get noteUnmute => 'Riattiva audio';

  @override
  String get activityNotificationTitle => 'Nuova attività';

  @override
  String get activityNotificationBody => 'Hai nuova attività su Fedi3.';

  @override
  String get noteMoreActions => 'Altre azioni';

  @override
  String get noteBookmark => 'Salva';

  @override
  String get noteUnbookmark => 'Rimuovi dai salvati';

  @override
  String get notePin => 'Fissa';

  @override
  String get noteUnpin => 'Rimuovi fissaggio';

  @override
  String get noteMute => 'Silenzia thread';

  @override
  String get noteCopyLink => 'Copia link';

  @override
  String get noteLinkCopied => 'Link copiato';

  @override
  String get semanticsAvatar => 'Avatar';

  @override
  String get semanticsMedia => 'Allegato media';

  @override
  String get onboardingErrUsername =>
      'Lo username deve avere 1-64 caratteri: lettere, cifre o underscore.';

  @override
  String get onboardingErrDomain =>
      'Inserisci un dominio valido (es. example.com).';

  @override
  String get onboardingErrPublicUrl =>
      'L\'URL pubblico deve essere un URL http(s) assoluto.';

  @override
  String get onboardingErrRelayWs =>
      'L\'URL WebSocket del relay deve iniziare con ws:// o wss://.';

  @override
  String get onboardingErrBind =>
      'L\'indirizzo di bind deve essere host:porta (es. 127.0.0.1:8788).';

  @override
  String get settingsFollowRequests => 'Richieste di seguirti';

  @override
  String get settingsFollowRequestsHint =>
      'Approva o rifiuta chi vuole seguire questo account bloccato.';

  @override
  String get followRequestsTitle => 'Richieste di seguirti';

  @override
  String get followRequestsEmpty => 'Nessuna richiesta in attesa.';

  @override
  String get followRequestsApprove => 'Approva';

  @override
  String get followRequestsReject => 'Rifiuta';

  @override
  String followRequestsApproved(String handle) {
    return 'Approvato $handle';
  }

  @override
  String followRequestsRejected(String handle) {
    return 'Rifiutato $handle';
  }

  @override
  String followRequestsLoadFailed(String error) {
    return 'Impossibile caricare le richieste di follow: $error';
  }

  @override
  String get followRequestsCoreStopped =>
      'Avvia il core per vedere le richieste di follow.';

  @override
  String get networkingDiscoveryTitle => 'Scoperta dei peer';

  @override
  String get networkingPublicDiscovery =>
      'Usa la rete pubblica IPFS per trovare peer';

  @override
  String get networkingPublicDiscoveryHint =>
      'Bootstrap e ricerca aggiuntivi. I messaggi Fedi3 non vengono salvati in IPFS.';

  @override
  String get networkingPeerExchange =>
      'Ricorda i peer e scambia contatti firmati';

  @override
  String get networkingPeerExchangeHint =>
      'Ricollega i peer conosciuti e aiuta la rete Fedi3 a crescere. Gli annunci pubblici espongono gli indirizzi di rete.';

  @override
  String get networkingBootstrapLabel => 'Nodi bootstrap Fedi3 indipendenti';

  @override
  String get networkingBootstrapHint =>
      'Un multiindirizzo libp2p per riga. Le modifiche riavviano il core locale.';

  @override
  String get profileImagesTitle => 'Immagini profilo';

  @override
  String get profileImageDropHint =>
      'Trascina qui un\'immagine o clicca per sceglierla';

  @override
  String get profilePasteImage => 'Incolla immagine';

  @override
  String get profileRemoveImage => 'Rimuovi immagine';

  @override
  String get profileDetailsTitle => 'Dettagli profilo';

  @override
  String get backupScopeWarning =>
      'Il file apre il tuo account su un altro dispositivo: contiene le impostazioni e le chiavi dell\'account, cifrate con una passphrase. Chi ha sia il file sia la passphrase può usare il tuo account, quindi tienili separati. Messaggi e media non sono inclusi: arrivano dagli altri tuoi dispositivi.';

  @override
  String get backupPassphrase => 'Passphrase (almeno 12 caratteri)';

  @override
  String get configRecoveryTitle => 'Configurazione non disponibile';

  @override
  String get credentialsUnavailableHint =>
      'L\'archivio delle credenziali del sistema non risponde. Chiudi e riapri Fedi3, poi premi Riprova. La configurazione esistente è conservata.';

  @override
  String get keyringUnavailableHint =>
      'Sblocca il portachiavi di sistema e premi Riprova. Su Linux serve un servizio Secret Service attivo (GNOME Keyring o KWallet) e libsecret. La configurazione esistente è conservata.';

  @override
  String get corruptConfigHint =>
      'Impossibile leggere la configurazione e la sua copia di sicurezza. Ripristina una copia valida del file, poi premi Riprova. I dati esistenti sono conservati.';

  @override
  String get clientUpdatesTitle => 'Aggiornamenti del client';

  @override
  String get clientUpdatesHint =>
      'Controlla le release ufficiali. I download vengono verificati prima dell’installazione.';

  @override
  String get clientUpdatesCheck => 'Controlla aggiornamenti';

  @override
  String clientUpdatesAvailable(String version) {
    return 'È disponibile la versione $version';
  }

  @override
  String clientUpdatesVersion(String version) {
    return 'Versione installata: $version';
  }

  @override
  String get clientUpdatesCurrent =>
      'Non sono disponibili release stabili più recenti.';

  @override
  String get clientUpdatesRelease => 'Apri release';

  @override
  String get clientUpdatesDownload => 'Scarica aggiornamento verificato';

  @override
  String get clientUpdatesVerified => 'Download completato. SHA256 verificato.';

  @override
  String get clientUpdatesManual =>
      'Chiudi Fedi3 prima di sostituire l’applicazione installata con il nuovo pacchetto. Conserva i dati del profilo. Su mobile, usa la fonte di installazione o lo store.';

  @override
  String get clientUpdatesInstall => 'Installa aggiornamento AppImage';

  @override
  String get clientUpdatesFolder => 'Apri cartella download';

  @override
  String get clientUpdatesRestart =>
      'Aggiornamento installato. Chiudi e riapri Fedi3 per usarlo. La precedente AppImage è salvata con il suffisso .previous.';

  @override
  String get chatGroupCreated => 'Gruppo creato';

  @override
  String get chatGroupRenamed => 'Gruppo rinominato';

  @override
  String get chatMemberAdded => 'Membro aggiunto';

  @override
  String get chatMemberRemoved => 'Membro rimosso';

  @override
  String get chatMemberLeft => 'Membro uscito';

  @override
  String get chatThreadDeleted => 'Chat eliminata';

  @override
  String chatSendFailed(String error) {
    return 'Invio non riuscito: $error';
  }

  @override
  String get retry => 'Riprova';

  @override
  String get audioSettingsTitle => 'Audio';

  @override
  String get audioSettingsHint =>
      'Scegli il microfono e l’uscita audio usati dalle chiamate su questo PC, poi provali.';

  @override
  String get audioInputTitle => 'Microfono';

  @override
  String get audioInputHint => 'Sorgente audio per le chiamate.';

  @override
  String get audioOutputTitle => 'Uscita audio';

  @override
  String get audioOutputHint => 'Cuffie o altoparlanti per le chiamate.';

  @override
  String get audioSystemDefault => 'Predefinito di sistema';

  @override
  String get audioDeviceMissing =>
      'Dispositivo non disponibile (verrà usato il predefinito)';

  @override
  String get audioNoDevices => 'Nessun dispositivo rilevato.';

  @override
  String get audioRefresh => 'Aggiorna elenco';

  @override
  String get audioTestMic => 'Testa microfono';

  @override
  String get audioStopTest => 'Ferma';

  @override
  String get audioTestMicHint =>
      'Registra 5 secondi con il microfono scelto e riproduce la registrazione sull’uscita scelta.';

  @override
  String get audioDefaultMicHint =>
      'Il dispositivo scelto non è raggiungibile dal registratore: uso il predefinito.';

  @override
  String get audioTestOutput => 'Riproduci tono di prova';

  @override
  String get audioTestOutputHint =>
      'Riproduce un suono sull’uscita scelta senza cambiare l’audio di sistema.';

  @override
  String get audioAppliedHint =>
      'Le modifiche valgono per le prossime chiamate. Se un dispositivo non è disponibile, la chiamata usa il predefinito.';

  @override
  String get audioScreenShareHint =>
      'Durante la condivisione schermo l’audio di sistema viene preso dall’uscita predefinita. Se non hai scelto un’uscita della chiamata, l’app la sposta su un altro dispositivo così l’interlocutore non risente la propria voce.';

  @override
  String get callSwitchCamera => 'Cambia fotocamera';

  @override
  String get callSwitchCameraFailed => 'Impossibile cambiare fotocamera.';

  @override
  String get onboardingLoginWithQr => 'Accedi con QR';

  @override
  String get pairingTitle => 'Collega un altro dispositivo';

  @override
  String get pairingIntro =>
      'Sull\'altro dispositivo apri Login → Accedi con QR. Un telefono legge questo codice; per un computer, scansiona tu il codice che mostra. Non creare un altro account.';

  @override
  String get pairingRegenerate => 'Nuovo codice';

  @override
  String get pairingWaiting =>
      'QR pronto. Scansionalo con il dispositivo che vuoi collegare.';

  @override
  String get pairingPreparing => 'Preparazione del codice QR…';

  @override
  String get pairingLoginFirst => 'Accedi prima su questo dispositivo.';

  @override
  String get pairingExpired =>
      'Il codice di accoppiamento è scaduto. Generane uno nuovo.';

  @override
  String get pairingInvalidUrl =>
      'Questo account non ha un relay configurato, quindi l’accesso con QR non è disponibile.';

  @override
  String pairingError(String error) {
    return 'Impossibile preparare il codice QR: $error';
  }

  @override
  String get syncTitle => 'Copio il tuo account';

  @override
  String get syncIntro =>
      'Profilo, chat e notifiche stanno arrivando su questo dispositivo. Fedi3 si apre da solo quando c\'è tutto.';

  @override
  String get syncStepAccount => 'Profilo, contatti e notifiche';

  @override
  String get syncStepChat => 'Chat e storie già viste';

  @override
  String get syncStepHistory => 'Chat più vecchie dagli altri dispositivi';

  @override
  String syncSecondsLeft(int count) {
    return 'Mancano circa $count secondi';
  }

  @override
  String syncMinutesLeft(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Mancano circa $count minuti',
      one: 'Manca circa 1 minuto',
    );
    return '$_temp0';
  }

  @override
  String get syncRelayUnreachable => 'Il relay non risponde. Riprovo da solo.';

  @override
  String get syncOpenNow => 'Apri Fedi3 adesso';

  @override
  String get syncOpenNowHint =>
      'Il resto arriva mentre lo usi, senza avvisi per le cose vecchie.';

  @override
  String get linkDeviceTitle => 'Accedi con QR';

  @override
  String get linkDeviceIntro =>
      'Scansiona il codice QR mostrato dal dispositivo già connesso a questo account.';

  @override
  String get linkDeviceExpired =>
      'Il codice è scaduto. Chiedine uno nuovo al dispositivo connesso.';

  @override
  String get linkDeviceInvalidCode =>
      'Questo non è un codice di accoppiamento Fedi3.';

  @override
  String linkDeviceError(String error) {
    return 'Impossibile accedere: $error';
  }

  @override
  String get loginOtherIdentity =>
      'Su questo dispositivo ci sono già i dati di un\'altra identità con lo stesso nome utente, per esempio di una vecchia installazione. Non è stato modificato nulla. Puoi metterli da parte e riprovare: vengono solo rinominati, mai cancellati.';

  @override
  String get loginSetAsideRetry => 'Metti da parte i vecchi dati e riprova';

  @override
  String get settingsLinkDevice => 'Collega un nuovo dispositivo';

  @override
  String get settingsLinkDeviceHint =>
      'Aggiungi questo account su un altro telefono o computer.';

  @override
  String get networkingDeviceSync => 'Sincronizza l’attività tra dispositivi';

  @override
  String get networkingDeviceSyncHint =>
      'Replica chat, conferme di lettura e segnalazione delle chiamate su ogni client collegato a questo account.';

  @override
  String get pairingAuthenticationRejected =>
      'Il relay ha rifiutato il token dell’account di questo dispositivo. Questa schermata genera un QR; per leggere quello mostrato dal PC usa Login → Accedi con QR sul telefono. Conserva i dati esistenti e genera il codice da un dispositivo già connesso.';

  @override
  String get statsTitle => 'Statistiche';

  @override
  String get statsCodec => 'Codec';

  @override
  String get statsResolution => 'Risoluzione';

  @override
  String get statsFps => 'Frame/s';

  @override
  String get statsBitrate => 'Bitrate';

  @override
  String get statsBuffer => 'Buffer';

  @override
  String get statsLatency => 'Latenza';

  @override
  String get statsJitter => 'Jitter';

  @override
  String get statsLoss => 'Pacchetti persi';

  @override
  String get statsRoute => 'Percorso';

  @override
  String get statsRouteDirect => 'P2P diretto';

  @override
  String get statsRouteNat => 'P2P via NAT';

  @override
  String get statsRouteRelay => 'Relay TURN';

  @override
  String get statsPeers => 'Peer';

  @override
  String get statsWaiting => 'In attesa di dati…';

  @override
  String get liveNoViewers => 'Ancora nessuno sta guardando.';

  @override
  String get liveChatHint => 'Aggiungi un commento…';

  @override
  String liveViewersTitle(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count spettatori',
      one: '1 spettatore',
    );
    return '$_temp0';
  }

  @override
  String get liveGoLive => 'Vai in diretta';

  @override
  String get liveBadge => 'LIVE';

  @override
  String get liveYourLive => 'La tua diretta';

  @override
  String get liveOwnThisDevice =>
      'Sei in diretta da questo dispositivo. Apri Fedi3 su un altro dispositivo per guardarla.';

  @override
  String callOnOtherDevice(String title) {
    return 'In chiamata su un altro dispositivo: $title';
  }

  @override
  String get liveTitleHint => 'Aggiungi un titolo (facoltativo)';

  @override
  String get liveFollowersOnly => 'Solo i miei follower possono guardare';

  @override
  String get liveStart => 'Inizia la diretta';

  @override
  String get liveEnd => 'Termina';

  @override
  String get liveEndConfirm => 'Terminare la diretta per tutti?';

  @override
  String get liveJoined => 'si è unito';

  @override
  String get liveConnecting => 'Connessione…';

  @override
  String get liveFull =>
      'La diretta ha raggiunto il numero massimo di spettatori.';

  @override
  String get liveForbidden =>
      'Solo i follower possono guardare questa diretta.';

  @override
  String get liveHostLost =>
      'La connessione con chi trasmette si è interrotta.';

  @override
  String get liveCameraError => 'Fotocamera o microfono non disponibili.';

  @override
  String get liveSwitchCamera => 'Cambia fotocamera';

  @override
  String get liveSourceCamera => 'Fotocamera';

  @override
  String get liveSourceScreen => 'Schermo + fotocamera';

  @override
  String get liveScreenError => 'Cattura dello schermo non disponibile.';

  @override
  String get livePipShowHide => 'Mostra o nascondi la fotocamera';

  @override
  String get livePipRound => 'Fotocamera rotonda';

  @override
  String get livePipSquare => 'Fotocamera quadrata';

  @override
  String get livePipHint => 'Trascina la fotocamera dove vuoi';

  @override
  String liveStartFailed(String error) {
    return 'Impossibile avviare la diretta: $error';
  }

  @override
  String liveIsLive(String name) {
    return '$name è in diretta';
  }

  @override
  String get liveSend => 'Invia';

  @override
  String liveWatchFailed(String error) {
    return 'Impossibile aprire la diretta: $error';
  }

  @override
  String get navReels => 'Reels';

  @override
  String get reelsTitle => 'Reels';

  @override
  String get reelsEmpty => 'Ancora nessun reel';

  @override
  String get reelsEmptyHint =>
      'Qui compaiono i reel delle persone che segui e della rete.';

  @override
  String get reelsCreate => 'Crea un reel';

  @override
  String get reelsLike => 'Mi piace';

  @override
  String get reelsComments => 'Commenti';

  @override
  String get commentsEmpty => 'Ancora nessun commento';

  @override
  String get commentsHint => 'Aggiungi un commento…';

  @override
  String get reelsPosition => 'Posizione nel video';

  @override
  String get reelsShare => 'Condividi';

  @override
  String get reelsMore => 'Altro';

  @override
  String get reelsMute => 'Disattiva audio';

  @override
  String get reelsUnmute => 'Attiva audio';

  @override
  String get reelsFollow => 'Segui';

  @override
  String get reelsCopyLink => 'Copia link';

  @override
  String get reelsViewProfile => 'Vedi profilo';

  @override
  String get reelsShowSensitive => 'Mostra';

  @override
  String get createTitle => 'Crea';

  @override
  String get createPost => 'Post';

  @override
  String get createPostHint => 'Testo, foto e video nel feed';

  @override
  String get createStory => 'Storia';

  @override
  String get createStoryHint => 'Visibile per 24 ore';

  @override
  String get createReel => 'Reel';

  @override
  String get createReelHint => 'Video verticale per la sezione Reels';

  @override
  String get createLive => 'Diretta';

  @override
  String get createLiveHint => 'Trasmetti ora ai tuoi follower';

  @override
  String get createMobileOnly =>
      'Storie e reel si pubblicano dall\'app per telefono.';

  @override
  String get storyReplyHint => 'Invia un messaggio…';

  @override
  String get storyReplySent => 'Messaggio inviato';

  @override
  String get storyLike => 'Mi piace';

  @override
  String storySeenBy(int count, String views) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Visualizzata da $views',
      zero: 'Ancora nessuna visualizzazione',
    );
    return '$_temp0';
  }

  @override
  String get storyViewers => 'Visualizzatori';

  @override
  String get storyViewersHint =>
      'Qui compaiono le persone che guardano la tua storia. Le vedi solo tu.';

  @override
  String get storyMessageViewer => 'Invia un messaggio';

  @override
  String reelsViews(int count, String views) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$views visualizzazioni',
      one: '1 visualizzazione',
    );
    return '$_temp0';
  }

  @override
  String get liveReplayBadge => 'REPLICA';

  @override
  String get liveEndedTitle => 'La tua diretta è terminata';

  @override
  String get liveReplayShare => 'Condividi nella storia';

  @override
  String get liveReplayDiscard => 'Elimina';

  @override
  String get liveReplayDone => 'Fine';

  @override
  String get liveReplaySaved => 'La diretta è nella tua storia';

  @override
  String get liveReplayNoRecording =>
      'Questo dispositivo non ha potuto registrare la diretta.';

  @override
  String storyReplyTo(String name) {
    return 'Rispondi a $name…';
  }

  @override
  String liveReplayInfo(int minutes, int megabytes) {
    return '$minutes min · $megabytes MB, con commenti e reazioni. Resta nella tua storia per 24 ore.';
  }

  @override
  String liveReplayUploading(int done, int total) {
    return 'Salvataggio nella storia… $done/$total';
  }

  @override
  String liveReplayFailed(String error) {
    return 'Impossibile salvare la diretta: $error';
  }

  @override
  String liveReplayLimit(int minutes) {
    return 'Vengono conservati solo i primi $minutes minuti.';
  }

  @override
  String liveReplayPart(int part, int parts) {
    return 'Replica della diretta · parte $part di $parts';
  }

  @override
  String get undo => 'Annulla';

  @override
  String accountMute(String name) {
    return 'Silenzia $name';
  }

  @override
  String accountUnmute(String name) {
    return 'Riattiva $name';
  }

  @override
  String accountBlock(String name) {
    return 'Blocca $name';
  }

  @override
  String accountUnblock(String name) {
    return 'Sblocca $name';
  }

  @override
  String get accountReport => 'Segnala';

  @override
  String accountMutedDone(String name) {
    return '$name è silenziato. Non vedrai più i suoi post.';
  }

  @override
  String accountUnmutedDone(String name) {
    return '$name non è più silenziato.';
  }

  @override
  String accountBlockedDone(String name) {
    return '$name è bloccato.';
  }

  @override
  String accountUnblockedDone(String name) {
    return '$name non è più bloccato.';
  }

  @override
  String accountBlockConfirm(String name) {
    return 'Bloccare $name?';
  }

  @override
  String get accountBlockHint =>
      'Non potrà seguirti, scriverti o chiamarti, e non vedrai i suoi post. Se vi seguite, smetterete di seguirvi. Non riceverà alcun avviso.';

  @override
  String get accountBlockAction => 'Blocca';

  @override
  String get accountUnblockAction => 'Sblocca';

  @override
  String get accountUnmuteAction => 'Riattiva';

  @override
  String get accountBlockedNotice => 'Hai bloccato questo account.';

  @override
  String get accountMutedNotice =>
      'Hai silenziato questo account. I suoi post non compaiono nei tuoi feed.';

  @override
  String reportTitle(String name) {
    return 'Segnala $name';
  }

  @override
  String get reportHint =>
      'La segnalazione arriva agli amministratori. L\'app non avvisa la persona segnalata.';

  @override
  String get reportReasonSpam => 'Spam o truffa';

  @override
  String get reportReasonHarassment => 'Molestie o odio';

  @override
  String get reportReasonViolence => 'Violenza o minacce';

  @override
  String get reportReasonNudity => 'Nudità o contenuti sessuali';

  @override
  String get reportReasonFalse => 'Informazioni false o identità rubata';

  @override
  String get reportReasonOther => 'Altro';

  @override
  String get reportDetailsHint => 'Aggiungi dettagli (facoltativo)';

  @override
  String get reportAlsoBlock => 'Blocca anche questo account';

  @override
  String get reportSend => 'Invia segnalazione';

  @override
  String get reportSent => 'Segnalazione inviata. Grazie.';

  @override
  String get moderationBlockedAccounts => 'Account bloccati';

  @override
  String get moderationMutedAccounts => 'Account silenziati';

  @override
  String get moderationBlockedServers => 'Server bloccati';

  @override
  String get moderationNoBlockedAccounts =>
      'Nessun account bloccato. Per bloccare qualcuno apri il menu di un post o di un profilo.';

  @override
  String get moderationNoMutedAccounts => 'Nessun account silenziato.';

  @override
  String get moderationNoBlockedServers => 'Nessun server bloccato.';

  @override
  String get moderationAddServer => 'Blocca un server';

  @override
  String get moderationAddServerHint =>
      'Non riceverai più nulla da questo server. Usa *.example.com per includere i sottodomini.';

  @override
  String get moderationServerField =>
      'Nome del server, per esempio example.com';

  @override
  String get moderationIntro =>
      'Gli account bloccati non possono contattarti. Quelli silenziati sì, ma non vedi i loro post né i loro avvisi.';

  @override
  String get moderationCoreStopped => 'Vai online per gestire i blocchi.';

  @override
  String get liveEndedViewer => 'Diretta terminata';

  @override
  String liveEndedBy(String name) {
    return 'La diretta di $name è terminata.';
  }

  @override
  String get liveEndedClose => 'Chiudi';

  @override
  String get liveUnavailable => 'Diretta non disponibile';

  @override
  String get resetAppTitle => 'Rimuovere l\'account da questo dispositivo?';

  @override
  String resetAppHint(String handle) {
    return 'Esci da $handle su questo dispositivo. Per rientrare serve la chiave di recupero o un altro dispositivo collegato: il solo backup delle impostazioni non basta.';
  }

  @override
  String get resetAppBackup => 'Vedi la chiave di recupero';

  @override
  String get resetAppAction => 'Rimuovi account';

  @override
  String get settingsLogout => 'Rimuovi l\'account da questo dispositivo';

  @override
  String get settingsLogoutHint => 'Salva prima la chiave di recupero';

  @override
  String get settingsServerConfig => 'Server e connessione';

  @override
  String get settingsDevicesSection => 'Dispositivi e sincronizzazione';

  @override
  String get pairingScanned => 'Codice letto';

  @override
  String get pairingScannedHint =>
      'L\'altro dispositivo sta entrando nel tuo account e copiando le chat. Puoi chiudere questa pagina.';

  @override
  String get relayAdminReports => 'Segnalazioni';

  @override
  String get relayAdminBlocks => 'Blocchi';

  @override
  String get relayReportsNone => 'Nessuna segnalazione da esaminare.';

  @override
  String get relayReportsNoneClosed => 'Nessuna segnalazione gestita.';

  @override
  String get relayReportsOpen => 'Da esaminare';

  @override
  String get relayReportsClosed => 'Gestite';

  @override
  String relayReportBy(String user, String time) {
    return 'Segnalato da $user, $time';
  }

  @override
  String get relayReportBlock => 'Blocca su questo relay';

  @override
  String get relayReportClose => 'Segna come gestita';

  @override
  String get relayBlocksNone => 'Nessun blocco su questo relay.';

  @override
  String get relayBlocksHint =>
      'Nessuno su questo relay riceve nulla da questi account e server.';

  @override
  String get relayBlocksField => 'Nome del server o indirizzo del profilo';

  @override
  String get feedSourceAll => 'Tutto';

  @override
  String get feedSourceAllHint => 'Tutti i post che ti arrivano, da ogni fonte';

  @override
  String get feedSourceFollowing => 'Seguiti';

  @override
  String get feedSourceFollowingHint => 'Gli account che segui e i tuoi post';

  @override
  String get feedSourceDiscover => 'Scopri';

  @override
  String get feedSourceDiscoverHint => 'Post pubblici da Fedi3 e dal fediverso';

  @override
  String get feedSourceFedi3 => 'Rete Fedi3';

  @override
  String get feedSourceFedi3Hint =>
      'Post pubblici di tutti gli utenti Fedi3, anche di chi non segui';

  @override
  String get feedSourceFediverse => 'Federata';

  @override
  String get feedSourceFediverseHint =>
      'Post pubblici da Mastodon, Misskey e altri server';

  @override
  String get feedFiltersSource => 'Fonte';

  @override
  String get feedFiltersContent => 'Mostra solo';

  @override
  String get feedFiltersReset => 'Azzera';

  @override
  String get feedFiltersRemove => 'Togli filtro';

  @override
  String get feedBackToTop => 'Torna all\'inizio';

  @override
  String get storiesYourStory => 'La tua storia';

  @override
  String get storiesAddStory => 'Aggiungi alla tua storia';

  @override
  String get chatVerifiedBadge => 'Cifrata end-to-end · Verificata';

  @override
  String get verifyTitle => 'Verifica sicurezza';

  @override
  String get verifyAction => 'Verifica';

  @override
  String get verifyDismiss => 'Ho capito';

  @override
  String verifyExplain(String name) {
    return 'Confronta questo numero con quello che vede $name, di persona o in chiamata, oppure inquadra il suo codice QR. Se sono uguali, nessuno può leggere la vostra conversazione.';
  }

  @override
  String get verifyScan => 'Inquadra il suo codice QR';

  @override
  String verifyScanHint(String name) {
    return 'Inquadra il codice che $name vede in Verifica sicurezza.';
  }

  @override
  String get verifyMark => 'Segna come verificato';

  @override
  String get verifyRemove => 'Rimuovi la verifica';

  @override
  String verifyDone(String name) {
    return '$name è un contatto verificato.';
  }

  @override
  String verifyMismatch(String name) {
    return 'I codici non corrispondono. Non condividere informazioni private con $name finché non hai capito il motivo, per esempio chiedendo di persona.';
  }

  @override
  String verifyOtherContact(String name) {
    return 'Questo codice è di un altro account, non di $name.';
  }

  @override
  String get verifyUnknownCode =>
      'Questo non è un codice di verifica di Fedi3.';

  @override
  String verifyChanged(String name) {
    return 'La chiave di sicurezza di $name è cambiata. Di solito vuol dire che ha reinstallato Fedi3. Per avere la certezza che nessuno si sia messo in mezzo, verificala.';
  }

  @override
  String verifyChangedHeld(String name) {
    return 'La chiave di sicurezza di $name, che avevi verificato, è cambiata. I tuoi messaggi restano in attesa finché non la verifichi o la accetti.';
  }

  @override
  String get verifyAccept => 'Accetta senza verificare';

  @override
  String get verifyAcceptTitle => 'Accettare la nuova chiave?';

  @override
  String verifyAcceptBody(String name) {
    return 'Fallo solo se $name ti ha detto di aver reinstallato Fedi3 o cambiato dispositivo. I messaggi in attesa verranno inviati.';
  }

  @override
  String get verifyUnavailable =>
      'La chiave di sicurezza di questo contatto non è disponibile ora. Controlla la connessione e riprova.';

  @override
  String get verifyFailed => 'Non salvato. Riprova.';

  @override
  String get appLockTitle => 'Blocco dell\'app';

  @override
  String get appLockHint =>
      'Chiedi un PIN per aprire Fedi3 su questo dispositivo.';

  @override
  String get appLockForgetWarning =>
      'Se dimentichi il PIN dovrai reinstallare Fedi3 e accedere con la chiave di recupero o da un altro dispositivo. Salva prima la chiave di recupero.';

  @override
  String get appLockBiometric => 'Sblocca con impronta o volto';

  @override
  String get appLockChange => 'Cambia PIN';

  @override
  String get appLockAfter => 'Blocca dopo l\'uscita dall\'app';

  @override
  String get appLockNow => 'Subito';

  @override
  String appLockMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Dopo $count minuti',
      one: 'Dopo 1 minuto',
    );
    return '$_temp0';
  }

  @override
  String get appLockEnter => 'Inserisci il PIN';

  @override
  String get appLockCurrent => 'Inserisci il PIN attuale';

  @override
  String get appLockChoose => 'Scegli un PIN di almeno 4 cifre';

  @override
  String get appLockRepeat => 'Inserisci di nuovo il PIN';

  @override
  String get appLockDifferent => 'I PIN non coincidono. Ricomincia.';

  @override
  String get appLockWrong => 'PIN errato';

  @override
  String appLockWait(int seconds) {
    return 'Troppi tentativi. Riprova tra $seconds s.';
  }

  @override
  String get appLockReason => 'Sblocca Fedi3';

  @override
  String get appLockForgot => 'PIN dimenticato?';

  @override
  String get appLockForgotBody =>
      'Per la tua sicurezza il PIN non si può reimpostare. Reinstalla Fedi3, poi accedi con la chiave di recupero o collega questo dispositivo da un altro.';

  @override
  String get appLockDelete => 'Cancella';

  @override
  String get appLockNext => 'Continua';

  @override
  String get feedOrder => 'Ordine';

  @override
  String get feedOrderHighlights => 'In evidenza';

  @override
  String get feedOrderHighlightsHint =>
      'I post recenti, i più popolari per primi. Le stesse regole per tutti, senza studiare quello che fai';

  @override
  String get feedOrderRecent => 'Più recenti';

  @override
  String get feedOrderRecentHint => 'Solo in ordine di tempo';

  @override
  String get rankWhy => 'Perché lo vedo';

  @override
  String get rankTime => 'Parte dall\'ora in cui è stato pubblicato';

  @override
  String get rankFollowed => 'Segui chi lo condivide';

  @override
  String get rankPopularity => 'Popolare tra i post di questi giorni';

  @override
  String get rankReply => 'È una risposta';

  @override
  String get rankBurst => 'Lo stesso account ha post più recenti';

  @override
  String get rankTrial => 'Estratto a sorte tra i reel che pochi hanno visto';

  @override
  String rankHours(String hours) {
    return '$hours h';
  }

  @override
  String get rankPrivacy =>
      'Ciò che guardi, ti piace o cerchi non cambia mai l\'ordine.';

  @override
  String get backupExportShare => 'Condividi file backup';

  @override
  String get backupPassphraseTitle => 'Passphrase del backup';

  @override
  String get backupPassphraseNew =>
      'Scegli una passphrase per questo file. La scriverai sull\'altro dispositivo: senza, il backup non si può aprire.';

  @override
  String get backupPassphraseOpen =>
      'Scrivi la passphrase che hai scelto quando hai creato questo backup.';

  @override
  String get backupPassphraseWrong =>
      'Passphrase errata, oppure il file è danneggiato. Riprova.';

  @override
  String get backupPassphraseShow => 'Mostra o nascondi';

  @override
  String get backupInvalidFile =>
      'Questo non è un backup di Fedi3, oppure viene da una versione più recente dell\'app.';

  @override
  String get backupKeysUnavailable =>
      'In questo momento non riesco a leggere le chiavi del tuo account. Aspetta che l\'app sia connessa e riprova.';

  @override
  String get backupNoKeysTitle => 'Backup senza chiavi';

  @override
  String get backupNoKeysBody =>
      'Questo backup è stato creato da una versione precedente e non contiene le chiavi del tuo account. Aggiorna Fedi3 sul dispositivo dove hai fatto l\'accesso e crea un nuovo backup. Continua solo se la cartella dati di questo account è già su questo dispositivo.';

  @override
  String get backupNoKeysAnyway => 'Importa comunque';

  @override
  String get pairingScanComputer => 'Scansiona il codice di un computer';

  @override
  String get pairingScanComputerHint =>
      'Sul computer apri Fedi3 → Login → Accedi con QR, poi inquadra il codice sullo schermo.';

  @override
  String get pairingScanWrongCode =>
      'Questo non è il codice di un computer. Lo mostra il computer che deve ancora accedere, in Login → Accedi con QR.';

  @override
  String get linkDeviceWrongCode =>
      'Questo non è il codice per accedere su questo telefono. Sul dispositivo già connesso apri Impostazioni → Collega un nuovo dispositivo e scansiona il codice mostrato lì.';

  @override
  String get pairingComputerConfirmTitle => 'Collegare questo computer?';

  @override
  String get pairingComputerConfirmBody =>
      'Avrà accesso completo al tuo account, chat comprese. Continua solo se il codice è sullo schermo del tuo computer, mai se te l\'ha mandato qualcuno.';

  @override
  String get pairingComputerConfirm => 'Collega';

  @override
  String get pairingSending => 'Invio il tuo account al computer…';

  @override
  String get pairingWaitingComputer =>
      'Inviato. Il computer entra in pochi secondi.';

  @override
  String get pairingComputerRelay =>
      'Se non succede nulla, sul computer apri «Il tuo relay non è nell\'elenco?» e inserisci questo indirizzo:';

  @override
  String get pairingCopyCode => 'Copia codice';

  @override
  String get pairingCopyCodeHint =>
      'Da incollare su un computer. Per 10 minuti dà accesso completo al tuo account: non mandarlo a nessuno.';

  @override
  String get pairingCodeCopied => 'Codice copiato';

  @override
  String get linkDeviceScanTitle => 'Scansiona questo codice con il telefono';

  @override
  String get linkDeviceScanSteps =>
      'Sul telefono dove hai già fatto l\'accesso apri Impostazioni → Collega un nuovo dispositivo → Scansiona il codice di un computer. A questo computer non serve la webcam.';

  @override
  String get linkDeviceOtherRelay => 'Il tuo relay non è nell\'elenco?';

  @override
  String get linkDeviceOtherRelayHint =>
      'Serve solo per un relay privato. Il telefono mostra l\'indirizzo dopo la scansione.';

  @override
  String linkDeviceRelayAdded(String relay) {
    return 'Cerco anche su $relay';
  }

  @override
  String get linkDevicePasteTitle => 'Oppure incolla un codice';

  @override
  String get linkDevicePasteHint =>
      'Sull\'altro dispositivo apri Impostazioni → Collega un nuovo dispositivo → Copia codice.';

  @override
  String get linkDevicePasteField => 'Codice (fedi3://pair…)';

  @override
  String get migrateTitle => 'Sposta su un altro relay';

  @override
  String get migrateSubtitle => 'Sposta il tuo account e tieni i follower';

  @override
  String get migrateAccountGroup => 'Il tuo account';

  @override
  String migrateOnRelay(String relay) {
    return 'Ora su $relay';
  }

  @override
  String get migrateChoose => 'Scegli il nuovo relay';

  @override
  String get migrateOther => 'Un altro relay…';

  @override
  String get migrateOtherField => 'Indirizzo del relay';

  @override
  String get migrateVerify => 'Verifica';

  @override
  String get migrateChecking => 'Controllo il relay…';

  @override
  String get migrateVerifyReady =>
      'Questo relay è pronto per te. Puoi spostarti.';

  @override
  String get migrateVerifyClosed =>
      'Questo relay è solo su invito. Incolla il token che ti ha dato chi lo gestisce.';

  @override
  String get migrateVerifyTaken =>
      'Il tuo nome utente è già occupato su questo relay. Scegline un altro.';

  @override
  String migrateVerifyUnreachable(String reason) {
    return 'Questo relay ora non risponde ($reason). Scegline un altro o riprova più tardi.';
  }

  @override
  String get migrateTokenField => 'Token del gestore del relay';

  @override
  String get migrateWhatHappens => 'Cosa succede';

  @override
  String get migrateStepFollowers => 'I tuoi follower ti seguono da soli.';

  @override
  String migrateStepFollowersCount(int count) {
    return 'I tuoi $count follower ti seguono da soli.';
  }

  @override
  String migrateStepHandle(String handle) {
    return 'Il tuo indirizzo diventa $handle.';
  }

  @override
  String get migrateStepHandleUnknown =>
      'Il tuo indirizzo prende il nome del nuovo relay.';

  @override
  String migrateStepHandleKept(String handle) {
    return 'Il tuo indirizzo resta $handle.';
  }

  @override
  String get migrateStepData =>
      'Post, chat e contatti restano su questo dispositivo.';

  @override
  String get migrateStepSafe =>
      'Se il nuovo relay non funziona, resti dove sei.';

  @override
  String get migrateAction => 'Sposta account';

  @override
  String get migrateInProgress => 'Spostamento…';

  @override
  String get migrateErrInvalidRelay =>
      'Inserisci un indirizzo valido, per esempio relay.example.com.';

  @override
  String get migrateErrSameRelay => 'Questo è già il tuo relay.';

  @override
  String get migrateRefused =>
      'Il relay non ha accettato il tuo account, quindi non è cambiato nulla. Controlla il token o scegli un altro relay.';

  @override
  String get migrateUnreachable =>
      'Il relay non ha risposto, quindi non è cambiato nulla. Riprova più tardi o scegli un altro relay.';

  @override
  String migrateFailed(String error) {
    return 'Lo spostamento non è riuscito e non è cambiato nulla: $error';
  }

  @override
  String migrateDone(String host) {
    return 'Fatto. Il tuo account ora è su $host.';
  }

  @override
  String get migrateConfirmTitle => 'Spostare l\'account?';

  @override
  String migrateConfirmBody(String from, String to) {
    return 'Il tuo account passa da $from a $to. L\'app si ricollega per un momento.';
  }

  @override
  String get migrateConfirmAction => 'Sposta';

  @override
  String get backupRelayTokenHint =>
      'Un relay aperto accetta questo token generato automaticamente. Per un relay a invito, incolla il token che ti ha fornito chi lo gestisce.';

  @override
  String get resilTitle => 'Se il relay sparisce';

  @override
  String get resilHint =>
      'Un relay può chiudere senza preavviso. Con un relay di riserva il tuo account continua a vivere.';

  @override
  String resilOutageTitle(String host, String time) {
    return '$host non risponde da $time';
  }

  @override
  String resilOutageBackup(String host) {
    return 'Il relay di riserva $host è pronto. Se il relay non torna, puoi spostarti lì adesso.';
  }

  @override
  String resilOutageBackupDown(String host) {
    return 'Nemmeno il relay di riserva $host risponde: potrebbe essere la tua connessione.';
  }

  @override
  String get resilOutageNoBackup =>
      'Puoi continuare a leggere e a scrivere a chi è online. Imposta un relay di riserva per avere un posto pronto la prossima volta.';

  @override
  String resilOutageSnack(String host) {
    return 'Il relay $host non risponde. Il relay di riserva è pronto.';
  }

  @override
  String get resilOutageOpen => 'Apri';

  @override
  String resilOldRelayPending(String host) {
    return '$host non era raggiungibile quando ti sei spostato. Fedi3 gli dirà dove sei andato appena torna, così potrà reindirizzare chi ti cerca lì.';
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
    return '$n g';
  }

  @override
  String get backupRelayTitle => 'Relay di riserva';

  @override
  String get backupRelayNone => 'Non impostato';

  @override
  String get backupRelayExplain =>
      'Fedi3 tiene riservato il tuo nome su un secondo relay. Se il tuo relay smette di rispondere, ti sposti lì con un tocco e conservi account, follower e post. Niente si sposta da solo.';

  @override
  String get backupRelayCurrent => 'Il tuo relay di riserva';

  @override
  String get backupRelayChoose => 'Scegli un relay di riserva';

  @override
  String get backupRelayChange => 'Cambia relay di riserva';

  @override
  String get backupRelayOther => 'Altro relay o token d\'invito';

  @override
  String get backupRelaySave => 'Verifica e salva';

  @override
  String get backupRelaySaved => 'Relay di riserva salvato.';

  @override
  String get backupRelayRemoved => 'Relay di riserva rimosso.';

  @override
  String get backupRelayRemove => 'Rimuovi relay di riserva';

  @override
  String get backupRelayStateReserved => 'Nome riservato';

  @override
  String get backupRelayStateTaken =>
      'Su quel relay questo nome è di un\'altra persona. Scegli un altro relay.';

  @override
  String get backupRelayStateClosed =>
      'Quel relay non accetta nuovi account con questo token. Chiedi un token a chi lo gestisce.';

  @override
  String get backupRelayStateUnreachable =>
      'Non raggiungibile in questo momento. Fedi3 riprova da solo.';

  @override
  String get backupRelayStateUnknown => 'Sto riservando il tuo nome…';

  @override
  String backupRelayLastCheck(String time) {
    return 'Controllato $time';
  }

  @override
  String get backupRelaySwitchNow => 'Spostati su questo relay adesso';

  @override
  String backupRelaySwitchTitle(String host) {
    return 'Spostarti su $host?';
  }

  @override
  String backupRelaySwitchBody(String handle) {
    return 'Il tuo indirizzo diventa $handle e ai tuoi follower viene chiesto di seguirti lì. Fallo quando il tuo relay è sparito davvero: per tornare indietro serve un altro spostamento.';
  }

  @override
  String backupRelaySwitchBodyOwnDomain(String handle) {
    return 'Il tuo indirizzo $handle non cambia. Subito dopo lo spostamento aggiorna il file dell\'account sul tuo dominio perché punti al nuovo relay: fino ad allora gli altri server continuano a scrivere a quello vecchio.';
  }

  @override
  String noteBoostedByMany(String name, int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'altre $count persone',
      one: 'un\'altra persona',
    );
    return 'Boost di $name e $_temp0';
  }

  @override
  String noteMuteHashtag(String word) {
    return 'Silenzia $word';
  }

  @override
  String noteUnmuteHashtag(String word) {
    return 'Riattiva $word';
  }

  @override
  String get noteMuteWords => 'Silenzia una parola…';

  @override
  String get muteWordsTitle => 'Parole e hashtag silenziati';

  @override
  String get muteWordsHint =>
      'I post con queste parole o hashtag spariscono dai tuoi feed, dalla ricerca e dalle notifiche. Nessuno viene avvisato. Una parola vale solo intera: \"gatto\" nasconde \"Gatto!\" e #gatto, non \"gattopardo\".';

  @override
  String get muteWordsInPost => 'In questo post';

  @override
  String get muteWordsField => 'Parola, frase o #hashtag';

  @override
  String get muteWordsAdd => 'Silenzia';

  @override
  String muteWordsMuted(String word) {
    return 'Hai silenziato $word';
  }

  @override
  String muteWordsUnmuted(String word) {
    return '$word non è più silenziato';
  }

  @override
  String get muteWordsInvalid => 'Scrivi una parola, una frase o un #hashtag.';

  @override
  String get muteWordsNone => 'Nessuna parola silenziata.';

  @override
  String muteWordsRemove(String word) {
    return 'Riattiva $word';
  }

  @override
  String get catchUpTitle => 'Cosa mi sono perso';

  @override
  String catchUpQuietCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count post di chi scrive di rado',
      one: '1 post di chi scrive di rado',
    );
    return '$_temp0';
  }

  @override
  String catchUpSharedCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count post condivisi da più persone',
      one: '1 post condiviso da più persone',
    );
    return '$_temp0';
  }

  @override
  String get catchUpQuietSection => 'Scrivono di rado';

  @override
  String get catchUpQuietHint =>
      'Persone che segui e che questo mese hanno pubblicato pochissimo.';

  @override
  String get catchUpSharedSection => 'Condivisi da più persone';

  @override
  String get catchUpSharedHint =>
      'Ogni post una volta sola, con chi l\'ha condiviso.';

  @override
  String get catchUpPrivacy =>
      'Scelti in base a chi segui e a quanto pubblicano. Quello che leggi, apprezzi o cerchi non viene mai usato.';

  @override
  String get catchUpDismiss => 'Nascondi fino alla prossima volta';

  @override
  String get catchUpDone => 'Ho recuperato tutto';

  @override
  String get catchUpEmpty => 'Non c\'è altro da recuperare.';

  @override
  String get pollTitle => 'Sondaggio';

  @override
  String get pollRemove => 'Togli il sondaggio';

  @override
  String pollOptionLabel(int number) {
    return 'Opzione $number';
  }

  @override
  String get pollOptionRemove => 'Togli questa opzione';

  @override
  String get pollAddOption => 'Aggiungi opzione';

  @override
  String get pollMultiple => 'Più risposte';

  @override
  String get pollMultipleHint => 'Puoi scegliere più di una risposta.';

  @override
  String get pollDurationTitle => 'Quanto dura il sondaggio';

  @override
  String pollLasts(String duration) {
    return 'Dura $duration';
  }

  @override
  String pollDurationMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minuti',
      one: '1 minuto',
    );
    return '$_temp0';
  }

  @override
  String pollDurationHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count ore',
      one: '1 ora',
    );
    return '$_temp0';
  }

  @override
  String pollDurationDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count giorni',
      one: '1 giorno',
    );
    return '$_temp0';
  }

  @override
  String get pollNoMedia => 'Un post ha i media oppure un sondaggio';

  @override
  String get pollVote => 'Vota';

  @override
  String get pollShowResults => 'Vedi risultati';

  @override
  String get pollBackToVote => 'Torna al voto';

  @override
  String get pollRefresh => 'Aggiorna i risultati';

  @override
  String get pollYourVote => 'il tuo voto';

  @override
  String pollVotes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count voti',
      one: '1 voto',
      zero: 'Nessun voto',
    );
    return '$_temp0';
  }

  @override
  String get pollEnded => 'Chiuso';

  @override
  String get pollOpen => 'Aperto';

  @override
  String pollEndsInMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'mancano $count minuti',
      one: 'manca 1 minuto',
    );
    return '$_temp0';
  }

  @override
  String pollEndsInHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'mancano $count ore',
      one: 'manca 1 ora',
    );
    return '$_temp0';
  }

  @override
  String pollEndsInDays(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'mancano $count giorni',
      one: 'manca 1 giorno',
    );
    return '$_temp0';
  }

  @override
  String get pollVoteFailed => 'Il voto non è partito. Riprova.';

  @override
  String get pollRefreshFailed =>
      'Non è stato possibile aggiornare i risultati.';

  @override
  String get scheduleTitle => 'Programma';

  @override
  String get scheduleAction => 'Programma';

  @override
  String scheduleAt(String day, String time) {
    return '$day, $time';
  }

  @override
  String get scheduleRemove => 'Pubblica subito';

  @override
  String get scheduleHint =>
      'Un post programmato resta su questo dispositivo e parte alla sua ora se Fedi3 è attivo qui. Se il dispositivo è spento, parte appena Fedi3 riparte.';

  @override
  String get schedulePast => 'Scegli un orario nel futuro.';

  @override
  String get scheduleDone => 'Post programmato';

  @override
  String get scheduledTitle => 'Post programmati';

  @override
  String get scheduledEditTitle => 'Post programmato';

  @override
  String get scheduledEmptyTitle => 'Nessun post programmato';

  @override
  String get scheduledEmptyHint =>
      'Mentre scrivi un post, scegli Programma per pubblicarlo più tardi.';

  @override
  String get scheduledLoadFailed =>
      'Non è stato possibile leggere i post programmati';

  @override
  String get scheduledActionFailed => 'Non ha funzionato. Riprova.';

  @override
  String get scheduledActions => 'Azioni';

  @override
  String get scheduledEdit => 'Modifica';

  @override
  String get scheduledPublishNow => 'Pubblica ora';

  @override
  String get scheduledDeleteTitle => 'Eliminare questo post programmato?';

  @override
  String get scheduledDeleteHint => 'Non verrà pubblicato.';

  @override
  String get scheduledFailed =>
      'Non è stato pubblicato. Aprilo per controllarlo, oppure pubblicalo ora.';

  @override
  String get scheduledLate => 'L\'orario è passato: parte tra poco.';

  @override
  String scheduledAttachments(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count allegati',
      one: '1 allegato',
    );
    return '$_temp0';
  }

  @override
  String scheduledPollOptions(int count) {
    return 'Sondaggio, $count opzioni';
  }

  @override
  String get quoteAction => 'Cita';

  @override
  String get quoteRemove => 'Togli la citazione';

  @override
  String quoteMediaCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count allegati',
      one: '1 allegato',
    );
    return '$_temp0';
  }

  @override
  String get composeInteractions => 'Risposte e citazioni';

  @override
  String get interactionEveryone => 'Tutti';

  @override
  String get interactionFollowers => 'Solo i follower';

  @override
  String get interactionMentioned => 'Solo chi menzioni';

  @override
  String get interactionNobody => 'Nessuno';

  @override
  String get interactionReplyTitle => 'Chi può rispondere';

  @override
  String get interactionQuoteTitle => 'Chi può citare il post';

  @override
  String get interactionReplyEveryoneHint => 'Chiunque veda il post';

  @override
  String get interactionReplyFollowersHint => 'Chi ti segue e chi menzioni';

  @override
  String get interactionReplyMentionedHint =>
      'Solo le persone nominate nel post';

  @override
  String get interactionQuoteEveryoneHint =>
      'Chiunque può citarlo in un suo post';

  @override
  String get interactionQuoteFollowersHint => 'Solo chi ti segue';

  @override
  String get interactionQuoteNobodyHint => 'Il post non si può citare';

  @override
  String get interactionLimitsNote =>
      'Fedi3, Mastodon e GoToSocial rispettano queste scelte. Altre piattaforme possono ignorarle: in quel caso Fedi3 non ti mostra quelle risposte e non ti notifica quelle citazioni.';

  @override
  String interactionReplySummary(String who) {
    return 'Risposte: $who';
  }

  @override
  String interactionQuoteSummary(String who) {
    return 'Citazioni: $who';
  }

  @override
  String get interactionRefused =>
      'L\'autore ha limitato chi può rispondere a questo post o citarlo.';

  @override
  String get noteRepliesFollowersOnly =>
      'Possono rispondere solo i follower dell\'autore';

  @override
  String get noteRepliesMentionedOnly => 'Può rispondere solo chi è menzionato';

  @override
  String get notificationsQuote => 'Ha citato un tuo post';

  @override
  String get privacyNewPostsTitle => 'Nuovi post';

  @override
  String get privacyNewPostsHint =>
      'La scelta con cui parte un nuovo post. Puoi cambiarla per ogni post mentre scrivi.';

  @override
  String get feedTabHome => 'Home';

  @override
  String get feedsTitle => 'Hashtag e liste';

  @override
  String get feedsIntro =>
      'Ogni hashtag che segui e ogni lista ha la sua scheda in cima alla Home. I post sono in ordine di tempo: qui niente viene scelto in base a quello che leggi.';

  @override
  String get feedsManage => 'Gestisci hashtag e liste';

  @override
  String get feedsTagsTitle => 'Hashtag seguiti';

  @override
  String get feedsTagsEmpty => 'Non segui ancora nessun hashtag.';

  @override
  String get feedsTagField => 'Segui un hashtag';

  @override
  String get feedsTagFollow => 'Segui';

  @override
  String get feedsTagFollowing => 'Lo segui';

  @override
  String get feedsTagUnfollow => 'Non seguire più';

  @override
  String get feedsTagInvalid =>
      'Non è un hashtag: usa lettere, numeri e _ senza spazi.';

  @override
  String feedsTagTooMany(int max) {
    return 'Segui già $max hashtag. Smetti di seguirne uno per aggiungerne un altro.';
  }

  @override
  String feedsTagFollowed(String tag) {
    return 'Ora segui #$tag: ha la sua scheda nella Home.';
  }

  @override
  String feedsTagUnfollowed(String tag) {
    return 'Non segui più #$tag.';
  }

  @override
  String get feedsListsTitle => 'Liste';

  @override
  String get feedsListsEmpty =>
      'Ancora nessuna lista. Creane una per leggere solo le persone che scegli.';

  @override
  String get feedsListNew => 'Nuova lista';

  @override
  String get feedsListName => 'Nome della lista';

  @override
  String get feedsListCreate => 'Crea';

  @override
  String get feedsListRename => 'Rinomina';

  @override
  String get feedsListDelete => 'Elimina lista';

  @override
  String feedsListDeleteTitle(String name) {
    return 'Eliminare «$name»?';
  }

  @override
  String get feedsListDeleteBody =>
      'La lista e la sua scheda spariscono. Non cambia nulla su chi segui.';

  @override
  String feedsListMembers(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count persone',
      one: '1 persona',
      zero: 'Ancora nessuno',
    );
    return '$_temp0';
  }

  @override
  String feedsListTooMany(int max) {
    return 'Hai già $max liste.';
  }

  @override
  String feedsListFull(int max) {
    return 'Questa lista è piena: contiene $max persone.';
  }

  @override
  String get feedsListPeople => 'Persone della lista';

  @override
  String get feedsListSearch => 'Aggiungi qualcuno: nome o indirizzo';

  @override
  String get feedsListNoMembers => 'Qui non c\'è ancora nessuno';

  @override
  String get feedsListNoMembersHint =>
      'Cerca qualcuno qui sopra, oppure scegli «Aggiungi a una lista» da un profilo. Puoi aggiungere anche chi non segui: i suoi post pubblici compaiono in questa lista, non nella Home.';

  @override
  String get feedsListNoResults => 'Nessuno trovato con quel nome.';

  @override
  String get feedsListAdd => 'Aggiungi';

  @override
  String get feedsListRemove => 'Togli';

  @override
  String get feedsAddToList => 'Aggiungi a una lista';

  @override
  String feedsAddToListTitle(String name) {
    return 'Liste con $name';
  }

  @override
  String feedsEmptyTagTitle(String tag) {
    return 'Ancora nessun post con #$tag';
  }

  @override
  String get feedsEmptyTagHint =>
      'I post pubblici con questo hashtag compaiono qui man mano che arrivano al tuo dispositivo o al tuo relay.';

  @override
  String get feedsEmptyListTitle => 'Ancora nessun post da questa lista';

  @override
  String get feedsEmptyListHint =>
      'I post delle sue persone compaiono qui man mano che arrivano.';

  @override
  String get accountsTitle => 'Account su questo dispositivo';

  @override
  String get accountsHint =>
      'È aperto un account alla volta: notifiche e chiamate arrivano solo per quello aperto.';

  @override
  String get accountsAdd => 'Aggiungi un account';

  @override
  String get accountsAddHint =>
      'Nuovo o già esistente. Quello di adesso resta su questo dispositivo.';

  @override
  String accountsSwitchTo(String handle) {
    return 'Passa a $handle';
  }

  @override
  String get accountsSwitching => 'Cambio account…';

  @override
  String get accountsBusyCall =>
      'Chiudi la chiamata prima di cambiare account.';

  @override
  String accountsSwitchFailed(String error) {
    return 'Non riesco a cambiare account: $error';
  }

  @override
  String get accountsBackTitle => 'Torna a un tuo account';

  @override
  String get followImportTitle => 'Importa chi segui';

  @override
  String get followImportTileHint =>
      'Da Mastodon o da un altro server del fediverso.';

  @override
  String get followImportHint =>
      'Porta qui le persone che segui su Mastodon o su un altro server, così la tua Home non parte vuota. Loro ricevono una normale richiesta di follow.';

  @override
  String get followImportStepsTitle => 'Come si fa';

  @override
  String get followImportSteps =>
      '1. Su Mastodon apri Preferenze, poi Importa ed esporta, poi Esporta dati.\n2. Scarica il file CSV dei seguiti.\n3. Scegli quel file qui sotto.';

  @override
  String get followImportPick => 'Scegli il file CSV';

  @override
  String get followImportPasteLabel => 'Oppure incolla gli indirizzi';

  @override
  String get followImportPasteHint =>
      'Uno per riga, per esempio nome@mastodon.social';

  @override
  String followImportFound(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count account trovati',
      one: '1 account trovato',
      zero: 'Nessun account trovato',
    );
    return '$_temp0';
  }

  @override
  String get followImportEmpty =>
      'Qui non ci sono indirizzi di account. Serve il file CSV dei seguiti, oppure un indirizzo per riga.';

  @override
  String get followImportTooBig =>
      'Questo file è troppo grande per essere un elenco di seguiti.';

  @override
  String get followImportUnreadable => 'Non riesco a leggere questo file.';

  @override
  String followImportStart(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Segui $count account',
      one: 'Segui 1 account',
    );
    return '$_temp0';
  }

  @override
  String followImportRunning(int done, int total) {
    return 'Sto seguendo: $done di $total';
  }

  @override
  String get followImportRunningHint =>
      'Puoi continuare a usare Fedi3, l\'importazione va avanti da sola.';

  @override
  String followImportPaused(int count) {
    return 'In pausa: ne mancano $count';
  }

  @override
  String get followImportDone => 'Importazione finita';

  @override
  String get followImportFollowed => 'Seguiti ora';

  @override
  String get followImportAlready => 'Li seguivi già';

  @override
  String get followImportFailed => 'Non raggiunti';

  @override
  String get followImportFailedHint =>
      'Il loro server non ha risposto o l\'account non esiste più.';

  @override
  String get followImportStop => 'Ferma';

  @override
  String get followImportResume => 'Riprendi';

  @override
  String get followImportRetry => 'Riprova i non raggiunti';

  @override
  String get followImportAgain => 'Importa un altro elenco';

  @override
  String get followImportCoreOff =>
      'Fedi3 non è connesso in questo momento. Riprova tra poco.';

  @override
  String get newsCoreStopped =>
      'Fedi3 non è connesso in questo momento. Le notizie tornano appena è online.';

  @override
  String get newsTitle => 'Notizie';

  @override
  String get newsAllFeeds => 'Tutte';

  @override
  String get newsFilterAll => 'Tutte';

  @override
  String get newsFilterUnread => 'Non lette';

  @override
  String get newsFilterSaved => 'Salvate';

  @override
  String get newsMarkAllRead => 'Segna tutte queste come lette';

  @override
  String get newsManage => 'Gestisci le fonti';

  @override
  String get newsRefresh => 'Cerca nuovi articoli';

  @override
  String get newsYourFeeds => 'Le tue fonti';

  @override
  String get newsAddFeed => 'Aggiungi una fonte';

  @override
  String get newsAdd => 'Aggiungi';

  @override
  String get newsAddField => 'Indirizzo del sito o del suo feed';

  @override
  String get newsAddHint =>
      'Scrivi l\'indirizzo di un sito, per esempio ansa.it: Fedi3 trova da solo il suo feed. Va bene anche l\'indirizzo di un feed (RSS, Atom o JSON Feed).';

  @override
  String get newsAddInvalid => 'Non sembra l\'indirizzo di un sito.';

  @override
  String get newsAddNoFeed =>
      'Nessun feed trovato a quell\'indirizzo. Cerca sul sito un link chiamato RSS o Feed e incollalo qui.';

  @override
  String get newsAddUnreachable =>
      'Il sito non ha risposto. Controlla l\'indirizzo o riprova più tardi.';

  @override
  String newsAddTooMany(int count) {
    return 'Segui già $count fonti. Toglierne una per aggiungerne un\'altra.';
  }

  @override
  String newsFeedAdded(String title) {
    return 'Ora segui $title.';
  }

  @override
  String get newsNameInvalid =>
      'Quel nome non va bene: per una cartella usa da 1 a 40 caratteri.';

  @override
  String get newsSourcesTitle => 'Fonti delle notizie';

  @override
  String get newsSourcesIntro =>
      'Segui siti, blog e giornali e leggi i loro articoli dentro Fedi3, dal più recente. Le tue fonti, ciò che hai letto e ciò che hai salvato sono uguali su tutti i tuoi dispositivi. Ogni dispositivo scarica gli articoli direttamente dai siti: il relay non sa che cosa leggi.';

  @override
  String get newsFollowedTitle => 'Fonti seguite';

  @override
  String get newsFollowedEmpty => 'Non segui ancora nessuna fonte.';

  @override
  String newsToRead(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count da leggere',
      one: '1 da leggere',
    );
    return '$_temp0';
  }

  @override
  String get newsFeedRename => 'Rinomina';

  @override
  String get newsFeedName => 'Nome della fonte';

  @override
  String get newsFeedMove => 'Sposta in una cartella';

  @override
  String get newsFeedRemove => 'Smetti di seguire';

  @override
  String newsFeedRemoveTitle(String title) {
    return 'Smettere di seguire $title?';
  }

  @override
  String get newsFeedRemoveBody =>
      'I suoi articoli escono dal lettore su tutti i tuoi dispositivi. Quelli che hai salvato restano.';

  @override
  String get newsFolderNone => 'Nessuna cartella';

  @override
  String get newsFolderNew => 'Nuova cartella';

  @override
  String get newsFolderName => 'Nome della cartella';

  @override
  String get newsFolderRename => 'Rinomina la cartella';

  @override
  String get newsFeedProblemFormat => 'Il sito non risponde più con un feed.';

  @override
  String newsFeedProblemHttp(String code) {
    return 'Il sito ha rifiutato l\'ultima richiesta (errore $code).';
  }

  @override
  String get newsFeedProblemUnreachable =>
      'Il sito non ha risposto l\'ultima volta.';

  @override
  String get newsOtherReaders => 'Altri lettori';

  @override
  String get newsOtherReadersHint =>
      'OPML è il file con cui i lettori di feed si scambiano l\'elenco delle fonti.';

  @override
  String get newsImport => 'Importa da un altro lettore';

  @override
  String get newsImportHint =>
      'Scegli il file OPML esportato dall\'altro lettore.';

  @override
  String get newsImportFileType => 'File OPML';

  @override
  String get newsImportInvalid => 'Quel file non è un elenco di fonti (OPML).';

  @override
  String newsImportDone(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count fonti aggiunte',
      one: '1 fonte aggiunta',
      zero: 'Nessuna fonte nuova: le segui già tutte',
    );
    return '$_temp0';
  }

  @override
  String newsImportSkipped(int count, int max) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count fonti sono rimaste fuori',
      one: '1 fonte è rimasta fuori',
    );
    return '$_temp0: se ne possono seguire al massimo $max.';
  }

  @override
  String get newsExport => 'Esporta le tue fonti';

  @override
  String get newsExportDone => 'Elenco delle fonti salvato.';

  @override
  String get newsEmptyTitle => 'Le tue notizie, in un posto solo';

  @override
  String get newsEmptyHint =>
      'Segui siti, blog e giornali: i loro articoli arrivano qui, dal più recente, su tutti i tuoi dispositivi.';

  @override
  String get newsEmptySavedTitle => 'Ancora niente di salvato';

  @override
  String get newsEmptySavedHint =>
      'Tocca il segnalibro su un articolo per tenerlo qui, su tutti i tuoi dispositivi.';

  @override
  String get newsEmptyUnreadTitle => 'Hai letto tutto';

  @override
  String get newsEmptyUnreadHint =>
      'I nuovi articoli compaiono qui man mano che i siti li pubblicano.';

  @override
  String get newsEmptyFeedTitle => 'Nessun articolo qui';

  @override
  String get newsEmptyFeedHint => 'Trascina in basso per cercarne di nuovi.';

  @override
  String get newsLoading => 'Cerco gli articoli…';

  @override
  String newsReadingTime(int minutes) {
    return '$minutes min di lettura';
  }

  @override
  String get newsUnreadMark => 'Da leggere';

  @override
  String get newsSave => 'Salva';

  @override
  String get newsUnsave => 'Togli dai salvati';

  @override
  String get newsShare => 'Condividi';

  @override
  String get newsShareOther => 'Condividi con un\'altra app';

  @override
  String get newsPublish => 'Pubblica su Fedi3';

  @override
  String get newsPublishShort => 'Pubblica';

  @override
  String get newsMarkRead => 'Segna come letto';

  @override
  String get newsMarkUnread => 'Segna come da leggere';

  @override
  String get newsOpenOriginal => 'Apri sul sito';

  @override
  String get newsOpenFailed => 'Non è stato possibile aprire l\'articolo.';

  @override
  String get newsCopyLink => 'Copia il link';

  @override
  String get newsLinkCopied => 'Link copiato.';

  @override
  String get newsSendToChat => 'Invia in chat';

  @override
  String newsSentToChat(String name) {
    return 'Inviato a $name.';
  }

  @override
  String get newsChatNone =>
      'Non hai ancora conversazioni. Aprine una dalla sezione Chat.';

  @override
  String newsByAuthor(String author) {
    return 'Di $author';
  }

  @override
  String get newsOnlyStart =>
      'Questo sito mette nel feed solo l\'inizio dei suoi articoli.';

  @override
  String get newsReadOnSite => 'Leggi tutto';

  @override
  String newsMoreFrom(String title) {
    return 'Altro da $title';
  }

  @override
  String get newsReadingOptions => 'Lettura';

  @override
  String get newsTextSize => 'Dimensione del testo';

  @override
  String get newsLoadImages => 'Mostra le immagini';

  @override
  String chatNoticeCreated(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai creato il gruppo',
        'other': '$who ha creato il gruppo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRenamed(String self, String who, String title) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai rinominato il gruppo in “$title”',
        'other': '$who ha rinominato il gruppo in “$title”',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeAdded(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai aggiunto $names',
        'other': '$who ha aggiunto $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRemoved(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai rimosso $names',
        'other': '$who ha rimosso $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeLeft(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Sei uscito dal gruppo',
        'other': '$who ha lasciato il gruppo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeAbout(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai cambiato la descrizione del gruppo',
        'other': '$who ha cambiato la descrizione del gruppo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticePhoto(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai cambiato la foto del gruppo',
        'other': '$who ha cambiato la foto del gruppo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeRules(String self, String who) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai cambiato i permessi del gruppo',
        'other': '$who ha cambiato i permessi del gruppo',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticePromoted(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai nominato amministratore $names',
        'other': '$who ha nominato amministratore $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeDemoted(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai tolto il ruolo di amministratore a $names',
        'other': '$who ha tolto il ruolo di amministratore a $names',
      },
    );
    return '$_temp0';
  }

  @override
  String chatNoticeTransferred(String self, String who, String names) {
    String _temp0 = intl.Intl.selectLogic(
      self,
      {
        'true': 'Hai ceduto il gruppo a $names',
        'other': '$who ha ceduto il gruppo a $names',
      },
    );
    return '$_temp0';
  }

  @override
  String get chatGroupAboutChanged => 'Descrizione del gruppo cambiata';

  @override
  String get chatGroupPhotoChanged => 'Foto del gruppo cambiata';

  @override
  String get chatGroupRulesChanged => 'Permessi del gruppo cambiati';

  @override
  String get chatGroupPromoted => 'Nuovo amministratore';

  @override
  String get chatGroupDemoted => 'Amministratore rimosso';

  @override
  String get chatGroupTransferred => 'Il gruppo ha un nuovo proprietario';

  @override
  String get chatYou => 'te';

  @override
  String chatPreviewBy(String name, String text) {
    return '$name: $text';
  }

  @override
  String get chatPreviewYou => 'Tu';

  @override
  String chatDraft(String text) {
    return 'Bozza: $text';
  }

  @override
  String get chatMute => 'Silenzia';

  @override
  String get chatUnmute => 'Riattiva notifiche';

  @override
  String get chatMuted => 'Silenziata';

  @override
  String get chatMarkRead => 'Segna come letta';

  @override
  String get chatMarkUnread => 'Segna come non letta';

  @override
  String get chatClear => 'Svuota chat';

  @override
  String get chatClearHint =>
      'I messaggi spariscono dai tuoi dispositivi. Agli altri restano.';

  @override
  String get chatDeleteForMe => 'Elimina per me';

  @override
  String get chatDeleteForAll => 'Elimina per tutti';

  @override
  String get chatDeleteChoice =>
      'Se lo elimini per tutti, il messaggio sparisce dalla chat di tutti. Se lo elimini per te, agli altri resta.';

  @override
  String get chatDeleteForMeHint =>
      'Il messaggio sparisce dai tuoi dispositivi. Agli altri resta.';

  @override
  String get chatNotMember => 'Non fai più parte di questo gruppo.';

  @override
  String get chatOnlyAdmins => 'Qui possono scrivere solo gli amministratori.';

  @override
  String get chatMessageNotFound => 'Il messaggio non è più in questa chat.';

  @override
  String get chatJoinConfirm => 'Vuoi chiedere di entrare in questo gruppo?';

  @override
  String get chatJoinSent =>
      'Richiesta inviata. Il gruppo appare qui appena un dispositivo di chi ti ha invitato è online.';

  @override
  String get chatJoinOldLink =>
      'Questo link è di una versione precedente e non funziona più. Fattene mandare uno nuovo.';

  @override
  String get groupInfo => 'Info gruppo';

  @override
  String groupMembersCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count membri',
      one: '1 membro',
    );
    return '$_temp0';
  }

  @override
  String get groupEdit => 'Modifica gruppo';

  @override
  String get groupAbout => 'Descrizione';

  @override
  String get groupAboutHint => 'Di cosa parla il gruppo';

  @override
  String get groupPhotoChange => 'Cambia foto';

  @override
  String get groupPhotoRemove => 'Rimuovi foto';

  @override
  String get groupPhotoNotImage => 'Scegli un\'immagine.';

  @override
  String get groupAddPeople => 'Aggiungi persone';

  @override
  String get groupAddSearch => 'Cerca per nome o @utente@server';

  @override
  String get groupAddNobody => 'Nessuna persona trovata.';

  @override
  String get groupPermissions => 'Cosa possono fare i membri';

  @override
  String get groupPermissionsHint =>
      'Il proprietario e gli amministratori possono sempre fare tutto.';

  @override
  String get groupCanSend => 'Scrivere messaggi';

  @override
  String get groupCanAdd => 'Aggiungere persone';

  @override
  String get groupCanEdit => 'Cambiare nome, foto e descrizione';

  @override
  String get groupCanPin => 'Fissare messaggi';

  @override
  String get groupInvite => 'Link di invito';

  @override
  String get groupInviteHint =>
      'Chi ha il link può entrare nel gruppo. L\'ingresso avviene quando è online il tuo dispositivo o quello del proprietario.';

  @override
  String get groupInviteCopy => 'Copia link di invito';

  @override
  String get groupInviteReset => 'Crea un nuovo link';

  @override
  String get groupInviteResetHint => 'Il link attuale smette di funzionare.';

  @override
  String get groupPromote => 'Nomina amministratore';

  @override
  String get groupDemote => 'Togli da amministratore';

  @override
  String get groupTransfer => 'Cedi il gruppo';

  @override
  String groupTransferHint(String name) {
    return '$name diventa proprietario e tu resti amministratore. Solo $name può restituirti il gruppo.';
  }

  @override
  String get groupRemove => 'Rimuovi dal gruppo';

  @override
  String groupRemoveHint(String name) {
    return '$name non riceverà più i messaggi del gruppo.';
  }

  @override
  String get groupLeaveOwnerHint =>
      'Sei il proprietario. Il gruppo passa al primo amministratore o al primo membro.';

  @override
  String get groupOwnerUnknown =>
      'Non si sa ancora chi è il proprietario di questo gruppo. Apparirà quando sarà online, con l\'ultima versione, un membro che lo conosce.';

  @override
  String get chatCamera => 'Fotocamera';

  @override
  String get chatGallery => 'Foto e video';

  @override
  String get chatFile => 'File';

  @override
  String get chatCameraPhoto => 'Foto';

  @override
  String get chatCameraVideo => 'Video';

  @override
  String get chatCameraSend => 'Invia';
}
