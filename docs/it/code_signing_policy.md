# Politica di firma del codice (Code signing policy)

Firma del codice gratuita fornita da [SignPath.io](https://about.signpath.io), certificato di
[SignPath Foundation](https://signpath.org).

> **Stato al 2 gennaio 2027:** il progetto sta facendo richiesta a SignPath Foundation. Finché la
> richiesta non è accettata i file di Fedi3 per Windows **non** sono firmati; le note di rilascio
> diranno da quale versione lo sono. Windows può avvisare che un file non è firmato oppure, con
> Controllo intelligente delle app attivo, bloccarlo.

## Che cosa viene firmato

- Solo i programmi compilati da questo repository: `fedi3.exe` e `fedi3_core.dll`. Le librerie di
  altri progetti presenti nel pacchetto (Flutter, libmpv, WebRTC e i plugin) mantengono la firma dei
  loro autori, dove c'è.
- Solo file compilati da [GitHub Actions](https://github.com/redhunt07/Fedi3/actions) a partire da
  un commit pubblico di `main`. Un file compilato sul computer di qualcuno non viene mai firmato.
- Ogni richiesta di firma è approvata a mano, una release alla volta.

## Ruoli

Fedi3 ha un solo maintainer.

| Ruolo | Chi |
| --- | --- |
| Committer e revisori | [RedHunt07](https://github.com/redhunt07) |
| Approvatori | [RedHunt07](https://github.com/redhunt07) |

Le modifiche proposte da altri sono riviste dal maintainer prima di essere unite, come descritto in
[CONTRIBUTING.md](../../CONTRIBUTING.md) e [GOVERNANCE.md](../../GOVERNANCE.md).

## Privacy

Vedi [Privacy](privacy.md): che cosa esce dal dispositivo, verso chi e quando.

## Controllare un file

- Su Windows: tasto destro su `fedi3.exe`, **Proprietà**, **Firme digitali**. Una versione firmata
  mostra `SignPath Foundation`.
- Su ogni sistema: confronta lo SHA256 con `checksums.txt` della
  [release](https://github.com/redhunt07/Fedi3/releases/latest). Quell'elenco ha una firma del
  progetto, che l'app controlla prima di installare un aggiornamento: vedi
  [Aggiornamenti del client](updates.md).

## Togliere Fedi3 da Windows

Il pacchetto per Windows non ha un programma di installazione e non cambia le impostazioni del
sistema. Chiudi Fedi3 ed elimina la sua cartella. L'account, le sue chiavi, le impostazioni e la cache
sono in altre tre cartelle: `%LOCALAPPDATA%\Fedi3`, `%APPDATA%\Fedi3` e
`%APPDATA%\FEDI3 Project\fedi3`. Elimina anche quelle solo se hai la chiave di recupero o se l'account
non ti serve più. La chiave del dispositivo in Gestione credenziali di Windows non apre nulla senza
quelle cartelle. Il player di YouTube tiene i propri dati, come i cookie di quel sito, in
`%LOCALAPPDATA%\webview_all_windows\fedi3`.

## Segnalare un problema

Un file firmato che fa qualcosa che non dovrebbe è un problema di sicurezza: segnalalo come descritto
in [SECURITY.md](../../SECURITY.md).
