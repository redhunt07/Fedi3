// SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
// SPDX-License-Identifier: AGPL-3.0-only

// Every text of the panel: [English, Italian].
const TEXTS = {
  title: ['Relay administration', 'Amministrazione del relay'],
  token: ['Admin token', 'Token admin'],
  tokenHelp: ['It is FEDI3_RELAY_ADMIN_TOKEN in the .env file of the server. The session lasts 12 hours.', 'È FEDI3_RELAY_ADMIN_TOKEN nel file .env del server. La sessione dura 12 ore.'],
  login: ['Log in', 'Accedi'],
  logout: ['Log out', 'Esci'],
  wrongToken: ['Wrong token.', 'Token sbagliato.'],
  menu: ['Menu', 'Menu'],
  theme: ['Change theme', 'Cambia tema'],
  language: ['Italiano', 'English'],

  groupStatus: ['Status', 'Stato'],
  groupModeration: ['Moderation', 'Moderazione'],
  groupNetwork: ['Network', 'Rete'],
  groupSystem: ['System', 'Sistema'],
  overview: ['Overview', 'Panoramica'],
  analytics: ['Analytics', 'Statistiche'],
  reports: ['Reports', 'Segnalazioni'],
  users: ['Accounts', 'Account'],
  notes: ['Posts', 'Post'],
  media: ['Media', 'Media'],
  blocks: ['Blocks', 'Blocchi'],
  changes: ['Moderation log', 'Registro moderazione'],
  federation: ['Federation', 'Federazione'],
  queues: ['Delivery queues', 'Code di consegna'],
  diagnostics: ['Diagnosis', 'Diagnosi'],
  logs: ['Logs', 'Log'],
  settings: ['Settings', 'Impostazioni'],

  loading: ['Loading…', 'Caricamento…'],
  retry: ['Try again', 'Riprova'],
  offline: ['The relay does not answer.', 'Il relay non risponde.'],
  limited: ['Too many requests: wait a minute.', 'Troppe richieste: aspetta un minuto.'],
  search: ['Search', 'Cerca'],
  cancel: ['Cancel', 'Annulla'],
  close: ['Close', 'Chiudi'],
  previous: ['Previous', 'Precedenti'],
  next: ['Next', 'Successivi'],
  range: ['{from}–{to} of {total}', '{from}–{to} di {total}'],
  never: ['never', 'mai'],
  now: ['now', 'adesso'],
  yes: ['yes', 'sì'],
  no: ['no', 'no'],
  none: ['none', 'nessuno'],
  copy: ['Copy', 'Copia'],
  copied: ['Copied.', 'Copiato.'],
  done: ['Done.', 'Fatto.'],
  online: ['Online', 'Online'],
  offlineState: ['Offline', 'Offline'],
  actions: ['Actions', 'Azioni'],

  onlineUsers: ['Accounts online', 'Account online'],
  ofTotal: ['of {n}', 'su {n}'],
  newWeek: ['{n} new in 7 days', '{n} nuovi in 7 giorni'],
  requestsPerSecond: ['Requests per second', 'Richieste al secondo'],
  sinceStart: ['{n} since the start', '{n} dall’avvio'],
  fromStart: ['since the start', 'dall’avvio'],
  waiting: ['Messages waiting', 'Messaggi in attesa'],
  openReports: ['Open reports', 'Segnalazioni aperte'],
  relaysOnline: ['Relays online', 'Relay online'],
  serverErrors: ['Server errors', 'Errori del server'],
  mediaUsed: ['Media stored', 'Media salvati'],
  files: ['{n} files', '{n} file'],
  indexedPosts: ['Indexed posts', 'Post indicizzati'],
  server: ['Server', 'Server'],
  version: ['Version', 'Versione'],
  uptime: ['Running for', 'Attivo da'],
  memory: ['Memory of the relay', 'Memoria del relay'],
  database: ['Database', 'Database'],
  disk: ['Free disk space', 'Spazio libero sul disco'],
  diskOf: ['{free} of {total}', '{free} su {total}'],
  mediaBackend: ['Media storage', 'Archivio dei media'],
  registrations: ['Registrations', 'Registrazioni'],
  open: ['open', 'aperte'],
  closed: ['closed', 'chiuse'],
  last24: ['Last 24 hours', 'Ultime 24 ore'],

  period: ['Period', 'Periodo'],
  h24: ['24 hours', '24 ore'],
  d7: ['7 days', '7 giorni'],
  d30: ['30 days', '30 giorni'],
  d90: ['90 days', '90 giorni'],
  d365: ['1 year', '1 anno'],
  hourly: ['One value per hour.', 'Un valore per ogni ora.'],
  daily: ['One value per day (UTC).', 'Un valore per ogni giorno (UTC).'],
  historyNote: ['The history starts when the relay is updated to this version, and keeps 400 days. It counts the whole relay, never a single account.', 'Lo storico inizia quando il relay è aggiornato a questa versione e conserva 400 giorni. Conta il relay intero, mai il singolo account.'],
  noData: ['No data yet', 'Ancora nessun dato'],
  asTable: ['Table', 'Tabella'],
  asChart: ['Chart', 'Grafico'],
  time: ['Time', 'Ora'],
  c_requests: ['Requests', 'Richieste'],
  c_online: ['Accounts online, peak', 'Account online, massimo'],
  c_inbox: ['Activities received', 'Attività ricevute'],
  c_spool: ['Message delivery', 'Consegna dei messaggi'],
  c_queued: ['Queued', 'In coda'],
  c_delivered: ['Delivered', 'Consegnati'],
  c_problems: ['Errors and refused requests', 'Errori e richieste rifiutate'],
  c_refused: ['Refused requests', 'Richieste rifiutate'],
  c_spoolRefused: ['Queue full', 'Coda piena'],
  c_uploadsRefused: ['Uploads refused', 'Caricamenti rifiutati'],
  c_backend: ['Backend problems', 'Problemi dei servizi'],
  c_dbBusy: ['Database busy', 'Database occupato'],
  c_redisFailures: ['Redis failures', 'Errori di Redis'],
  c_errors: ['Server errors (5xx)', 'Errori del server (5xx)'],
  c_limited: ['Over the limit (429)', 'Oltre il limite (429)'],
  c_latency: ['Average response time', 'Tempo medio di risposta'],
  c_traffic: ['Traffic with the devices', 'Traffico con i dispositivi'],
  c_to: ['To the devices', 'Verso i dispositivi'],
  c_from: ['From the devices', 'Dai dispositivi'],
  c_queue: ['Messages waiting, peak', 'Messaggi in attesa, massimo'],
  c_users: ['Accounts', 'Account'],
  c_notes: ['Indexed posts', 'Post indicizzati'],
  c_media: ['Media stored', 'Media salvati'],
  c_memory: ['Memory of the relay, peak', 'Memoria del relay, massimo'],

  toHandle: ['Open', 'Aperte'],
  handled: ['Handled', 'Gestite'],
  noReports: ['No reports.', 'Nessuna segnalazione.'],
  reportedBy: ['Reported by {who}, {when}', 'Segnalato da {who}, {when}'],
  noComment: ['No comment.', 'Nessun commento.'],
  reportedPosts: ['Reported posts', 'Post segnalati'],
  resolve: ['Mark as handled', 'Segna come gestita'],
  blockAccount: ['Block account', 'Blocca account'],
  blockServer: ['Block server', 'Blocca server'],
  openAccount: ['Account details', 'Dettagli account'],

  all: ['All', 'Tutti'],
  disabledState: ['Disabled', 'Disabilitati'],
  disabledOne: ['Disabled', 'Disabilitato'],
  status: ['Status', 'Stato'],
  sort: ['Sort by', 'Ordina per'],
  sortNew: ['Newest', 'Più recenti'],
  sortQueue: ['Messages waiting', 'Messaggi in attesa'],
  sortMedia: ['Media space', 'Spazio dei media'],
  sortName: ['Name', 'Nome'],
  sortSize: ['Largest', 'Più grandi'],
  newAccount: ['New account', 'Nuovo account'],
  username: ['User name', 'Nome utente'],
  usernameHelp: ['Lowercase letters, digits, - and _.', 'Lettere minuscole, cifre, - e _.'],
  create: ['Create', 'Crea'],
  created: ['Created', 'Creato'],
  noUsers: ['No account found.', 'Nessun account trovato.'],
  tokenFor: ['Relay token of {user}', 'Token relay di {user}'],
  tokenOnce: ['It is shown only now. Give it to the owner over a private channel.', 'Si vede solo adesso. Dallo al proprietario su un canale privato.'],
  device: ['Device', 'Dispositivo'],
  connections: ['{n} connections, core {version}', '{n} connessioni, core {version}'],
  movedTo: ['Moved to', 'Trasferito a'],
  deliveryErrors: ['Failed deliveries', 'Consegne fallite'],
  disconnect: ['Disconnect', 'Disconnetti'],
  disconnectText: ['The devices of {user} connect again by themselves after a few seconds.', 'I dispositivi di {user} si ricollegano da soli dopo qualche secondo.'],
  retryQueue: ['Deliver again now', 'Riprova la consegna'],
  retryDone: ['{n} messages are due now.', '{n} messaggi pronti per la consegna.'],
  rotate: ['New token', 'Nuovo token'],
  rotateText: ['{user} is disconnected and cannot come back until the new token is in the app.', '{user} viene disconnesso e non può rientrare finché il nuovo token non è nell’app.'],
  disable: ['Disable', 'Disabilita'],
  disableText: ['{user} is disconnected and can no longer use this relay. Nothing is deleted and you can undo it.', '{user} viene disconnesso e non può più usare questo relay. Non si cancella nulla e si può annullare.'],
  enable: ['Enable', 'Riabilita'],
  deleteUser: ['Delete account', 'Elimina account'],
  deleteUserText: ['This deletes the account, its waiting messages, its media and its indexed posts from the relay. It cannot be undone. Write {user} to confirm.', 'Cancella dal relay l’account, i suoi messaggi in attesa, i media e i post indicizzati. Non si può annullare. Scrivi {user} per confermare.'],

  author: ['Author', 'Autore'],
  text: ['Text', 'Testo'],
  published: ['Published', 'Pubblicato'],
  noNotes: ['No post found.', 'Nessun post trovato.'],
  notesHelp: ['Public posts that this relay indexes for search and timelines.', 'I post pubblici che questo relay indicizza per ricerca e timeline.'],
  remove: ['Remove', 'Rimuovi'],
  removeNote: ['Remove the post', 'Rimuovi il post'],
  removeNoteText: ['The post disappears from search and timelines of this relay and does not come back. The copy on the device of its author stays.', 'Il post sparisce da ricerca e timeline di questo relay e non ritorna. Resta la copia sul dispositivo dell’autore.'],
  removed: ['Removed.', 'Rimosso.'],
  noMedia: ['No files.', 'Nessun file.'],
  type: ['Type', 'Tipo'],
  size: ['Size', 'Dimensione'],
  uploaded: ['Uploaded', 'Caricato'],
  openFile: ['Open', 'Apri'],
  removeMedia: ['Delete the file', 'Elimina il file'],
  removeMediaText: ['The file of {user} is deleted from the relay. It cannot be undone.', 'Il file di {user} viene cancellato dal relay. Non si può annullare.'],
  account: ['Account', 'Account'],

  noBlocks: ['No blocks.', 'Nessun blocco.'],
  addBlock: ['Add a block', 'Aggiungi un blocco'],
  blocksHelp: ['What a blocked server or account sends to the accounts of this relay is discarded. A server also covers its subdomains.', 'Ciò che un server o un account bloccato invia agli account di questo relay viene scartato. Un server comprende i suoi sottodomini.'],
  kind: ['Kind', 'Tipo'],
  k_domain: ['Server', 'Server'],
  k_actor: ['Account', 'Account'],
  value: ['Address', 'Indirizzo'],
  valueDomain: ['spam.example', 'spam.example'],
  valueActor: ['https://spam.example/users/name', 'https://spam.example/users/nome'],
  reason: ['Reason', 'Motivo'],
  optional: ['optional', 'facoltativo'],
  duration: ['Duration', 'Durata'],
  forever: ['No end', 'Senza fine'],
  expires: ['Ends', 'Fine'],
  expired: ['ended', 'terminato'],
  added: ['Added', 'Aggiunto'],
  block: ['Block', 'Blocca'],
  unblock: ['Unblock', 'Sblocca'],
  unblockText: ['{value} can write to the accounts of this relay again.', '{value} può scrivere di nuovo agli account di questo relay.'],

  noChanges: ['Nothing yet.', 'Ancora niente.'],
  when: ['When', 'Quando'],
  what: ['What', 'Cosa'],
  subject: ['Subject', 'Oggetto'],
  from: ['From', 'Da'],
  outcome: ['Outcome', 'Esito'],
  succeeded: ['Done', 'Riuscito'],
  failed: ['Refused', 'Rifiutato'],
  a_admin_login: ['Logged in to the panel', 'Accesso al pannello'],
  a_admin_create_user: ['Created an account', 'Account creato'],
  a_admin_disable_user: ['Disabled an account', 'Account disabilitato'],
  a_admin_enable_user: ['Enabled an account', 'Account riabilitato'],
  a_admin_rotate_token: ['New token for an account', 'Nuovo token per un account'],
  a_admin_delete_user: ['Deleted an account', 'Account eliminato'],
  a_admin_disconnect_user: ['Disconnected an account', 'Account disconnesso'],
  a_admin_retry_queue: ['Delivered a queue again', 'Coda riprovata'],
  a_admin_delete_media: ['Deleted a file', 'File eliminato'],
  a_admin_delete_note: ['Removed a post', 'Post rimosso'],
  a_admin_resolve_report: ['Handled a report', 'Segnalazione gestita'],
  a_admin_add_block: ['Added a block', 'Blocco aggiunto'],
  a_admin_delete_block: ['Removed a block', 'Blocco tolto'],
  a_admin_add_peer: ['Added a relay', 'Relay aggiunto'],
  a_admin_delete_peer: ['Removed a relay', 'Relay tolto'],
  a_admin_set_registrations: ['Changed registrations', 'Registrazioni cambiate'],
  a_admin_set_log_level: ['Changed the detail of the logs', 'Dettaglio dei log cambiato'],
  a_admin_reindex: ['Rebuilt the search index', 'Indice di ricerca rifatto'],

  relays: ['Relays of the mesh', 'Relay della rete'],
  addRelay: ['Add a relay', 'Aggiungi un relay'],
  relayAddress: ['Address of the relay', 'Indirizzo del relay'],
  add: ['Add', 'Aggiungi'],
  origin: ['Origin', 'Origine'],
  byYou: ['added here', 'aggiunto qui'],
  seed: ['from .env', 'dal file .env'],
  discovered: ['discovered', 'scoperto'],
  lastSeen: ['Last seen', 'Ultimo contatto'],
  noRelays: ['No other relay is known.', 'Nessun altro relay conosciuto.'],
  removeRelay: ['Remove the relay', 'Togli il relay'],
  removeRelayText: ['{value} is no longer asked for its accounts. It can still be discovered through other relays.', 'A {value} non si chiedono più i suoi account. Può essere ancora scoperto tramite altri relay.'],
  instances: ['Servers that write most', 'Server che scrivono di più'],
  instancesHelp: ['Activities accepted in the last {time}.', 'Attività accettate negli ultimi {time}.'],
  domain: ['Server', 'Server'],
  activities: ['Activities', 'Attività'],
  lastActivity: ['Last one', 'Ultima'],
  noInstances: ['No activity received.', 'Nessuna attività ricevuta.'],
  blockedState: ['Blocked', 'Bloccato'],

  noQueues: ['No message is waiting.', 'Nessun messaggio in attesa.'],
  queuesHelp: ['Messages kept for accounts whose device is offline. The relay never deletes one that was not delivered. Limit per account: {rows} messages, {bytes}.', 'Messaggi tenuti per gli account con il dispositivo spento. Il relay non cancella mai quelli non consegnati. Limite per account: {rows} messaggi, {bytes}.'],
  oldest: ['Oldest', 'Più vecchio'],
  filled: ['Filled', 'Riempimento'],
  attempts: ['Attempts', 'Tentativi'],
  lastAttempt: ['Last attempt', 'Ultimo tentativo'],
  errorsTitle: ['Why deliveries fail', 'Perché le consegne falliscono'],
  error: ['Error', 'Errore'],
  answer: ['Answer', 'Risposta'],
  count: ['Messages', 'Messaggi'],
  noErrors: ['No failed delivery.', 'Nessuna consegna fallita.'],

  runAgain: ['Check again', 'Ricontrolla'],
  allGood: ['No problems found.', 'Nessun problema trovato.'],
  problems: ['{n} to look at.', '{n} da guardare.'],
  s_ok: ['OK', 'OK'],
  s_info: ['Info', 'Nota'],
  s_warn: ['Warning', 'Attenzione'],
  s_fail: ['Problem', 'Problema'],

  level: ['Level', 'Livello'],
  l_error: ['Errors', 'Errori'],
  l_warn: ['Warnings and errors', 'Avvisi ed errori'],
  l_info: ['Info', 'Informazioni'],
  l_trace: ['Everything', 'Tutto'],
  follow: ['Follow', 'Segui'],
  logsHelp: ['The last 2,000 lines since the start of the relay.', 'Le ultime 2.000 righe dall’avvio del relay.'],
  noLogs: ['No lines.', 'Nessuna riga.'],
  moreDetail: ['More detail for 15 minutes', 'Più dettagli per 15 minuti'],
  lessDetail: ['Back to normal', 'Torna alla normalità'],
  detailUntil: ['Detail “{level}” until {time}.', 'Dettaglio «{level}» fino alle {time}.'],

  selfRegister: ['Anyone can create an account', 'Chiunque può creare un account'],
  selfRegisterHelp: ['It works at once, without a restart. The value in .env is: {value}.', 'Ha effetto subito, senza riavvio. Il valore nel file .env è: {value}.'],
  backToEnv: ['Use the value of .env', 'Usa il valore del file .env'],
  reindex: ['Rebuild the search index', 'Rifai l’indice di ricerca'],
  reindexHelp: ['Reads the public posts of the accounts again. Use it when search does not find what it should.', 'Rilegge i post pubblici degli account. Usalo se la ricerca non trova quello che dovrebbe.'],
  start: ['Start', 'Avvia'],
  environment: ['Set in the .env file', 'Impostati nel file .env'],
  environmentHelp: ['To change them edit .env on the server and recreate the relay container. Secrets are never shown.', 'Per cambiarli modifica .env sul server e ricrea il container del relay. I segreti non sono mai mostrati.'],
  e_general: ['General', 'Generali'],
  e_storage: ['Storage', 'Archiviazione'],
  e_limits: ['Limits', 'Limiti'],
  e_network: ['Network', 'Rete'],
  set: ['set', 'impostato'],
  notSet: ['not set', 'non impostato'],
};

const stored = localStorage.getItem('fedi3-admin-lang');
export const lang = stored || (navigator.language.toLowerCase().startsWith('it') ? 'it' : 'en');

export function switchLanguage() {
  localStorage.setItem('fedi3-admin-lang', lang === 'it' ? 'en' : 'it');
  location.reload();
}

/** The text of a key, with `{name}` replaced. An unknown key is shown as it is. */
export function t(key, values = {}) {
  const pair = TEXTS[key];
  const text = pair ? pair[lang === 'it' ? 1 : 0] : key;
  return text.replace(/\{(\w+)\}/g, (all, name) => values[name] ?? all);
}

export const has = (key) => key in TEXTS;

const locale = lang === 'it' ? 'it-IT' : 'en-GB';
const plain = new Intl.NumberFormat(locale, { useGrouping: 'always', maximumFractionDigits: 1 });
const short = new Intl.NumberFormat(locale, { notation: 'compact', maximumFractionDigits: 1 });
const ago = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });

export const number = (n) => plain.format(n);
export const compact = (n) => (Math.abs(n) < 10000 ? plain.format(n) : short.format(n));

export function bytes(n) {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i += 1;
  }
  return `${plain.format(n)} ${units[i]}`;
}

export function duration(secs) {
  const [d, h, m] = [Math.floor(secs / 86400), Math.floor(secs / 3600) % 24, Math.floor(secs / 60) % 60];
  const day = lang === 'it' ? 'g' : 'd';
  if (d > 0) return h > 0 ? `${d} ${day} ${h} h` : `${d} ${day}`;
  if (h > 0) return m > 0 ? `${h} h ${m} min` : `${h} h`;
  return m > 0 ? `${m} min` : `${Math.floor(secs)} s`;
}

export function when(ms) {
  if (!ms) return t('never');
  const secs = (ms - Date.now()) / 1000;
  for (const [unit, size] of [['day', 86400], ['hour', 3600], ['minute', 60]]) {
    if (Math.abs(secs) >= size) return ago.format(Math.trunc(secs / size), unit);
  }
  return t('now');
}

export const dateTime = (ms) =>
  new Date(ms).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
export const clock = (ms, seconds = false) =>
  new Date(ms).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit', second: seconds ? '2-digit' : undefined });
export const day = (ms, utc = false) =>
  new Date(ms).toLocaleDateString(locale, { day: 'numeric', month: 'short', timeZone: utc ? 'UTC' : undefined });
