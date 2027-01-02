# Aggiornamenti del client

Fedi3 può controllare le release GitHub per una versione stabile più recente e
verificarne il SHA256 prima di installarla.

Configurazioni → Aggiornamenti del client controlla l’ultima release stabile
GitHub di `redhunt07/Fedi3`. Le build release controllano anche dopo l’avvio e
ogni sei ore mentre l’app è in primo piano, con un avviso per versione a
sessione. Le build debug controllano solo aprendo la schermata aggiornamenti.
Le richieste HTTPS sono in sola lettura: non inviano token, log o telemetria.

La versione locale proviene dai metadati dell’app installata. Sono proposte
solo release stabili `vX.Y.Z` strettamente più recenti. Bozze, prerelease,
metadati invalidi, URL esterni e pacchetti per altre architetture sono esclusi.
Il sistema di aggiornamento è stato introdotto nella `0.10.0+1`; la
versione dei sorgenti è `1.0.5+6060` (vedi `app/pubspec.yaml`). I client precedenti alla `0.10.0` richiedono un
primo aggiornamento manuale.

## Installazione

- **Linux x86_64 AppImage:** scarica, verifica e scegli Installa aggiornamento
  AppImage. Il file indicato da `APPIMAGE` viene sostituito atomicamente sullo
  stesso filesystem. La versione precedente resta in `<percorso>.previous`.
  Chiudi e riapri Fedi3. Per ripristinare, chiudi l’app e rimetti il file
  precedente al nome originale. Errori di download o verifica lasciano intatta
  l’app installata. La cartella dell’AppImage deve essere scrivibile.
- **Windows x64:** scarica lo ZIP verificato e apri la cartella download. Chiudi
  Fedi3, estrai tutto il pacchetto nella cartella dell’applicazione (o in una
  nuova cartella), quindi riaprila. Sostituisci la DLL del core insieme alla UI.
  La release portabile non richiede privilegi amministrativi, compilazione
  locale o esecuzione di script PowerShell remoti.
- **Windows dal Microsoft Store:** la aggiorna lo Store. Quella versione non controlla le release di GitHub
  e non ne offre i file. Tiene l'account nelle stesse cartelle dello ZIP.
- **Linux da sorgenti/pacchetti, macOS e mobile:** usa la pagina della release e
  la fonte di installazione, il gestore pacchetti o lo store di provenienza.
  Il client non sovrascrive file gestiti dal sistema né propone pacchetti x64
  ad altre architetture. La CI produce anche APK Android e un pacchetto Debian, ma non asset macOS.

Configurazione del profilo, credenziali nel portachiavi, chiavi private e database
restano nelle cartelle dati esistenti: non cancellarle durante l’aggiornamento.

## Verifica dei download

I pacchetti sono scaricati in streaming in una cartella temporanea privata,
con limiti di dimensione, timeout e indicatore di avanzamento. Il SHA256 deve
coincidere con l’unica riga del pacchetto in `checksums.txt`, e con il digest
`sha256:` dell’asset della release quando GitHub lo fornisce. Download parziali e
falliti vengono rimossi. L’installazione AppImage verifica nuovamente il file
preparato.

Dopo la 0.12.13 il client richiede anche `checksums.txt.sig`, una firma Ed25519
della riga `fedi3-release vX.Y.Z` seguita dal contenuto di `checksums.txt`. Deve
averla fatta una delle due chiavi pubbliche in
`app/lib/services/release_keys.dart`. Chi riesce a sostituire i file di una
release, ma non ha una chiave privata, non può farli installare all’app, né
offrire una vecchia release come nuova. I pacchetti Android hanno una firma
propria, controllata da Android.

| Piattaforma | Asset |
| --- | --- |
| Linux x86_64 | `Fedi3-linux-x86_64.AppImage` |
| Windows x64 | `Fedi3-windows-x64.zip` |
| Checksum | `checksums.txt` |
| Firma | `checksums.txt.sig` |

Ogni riga di checksum usa `<64 caratteri esadecimali>  <nome esatto dell’asset>`.

## Preparazione di una release

Segui la [procedura ripetibile di rilascio](release_checklist.md) per tutti i controlli.

1. Imposta `app/pubspec.yaml` a `X.Y.Z+N`, incrementando versione e build.
2. Esegui test Rust/Flutter e controlli di deploy. Fai commit del codice revisionato.
3. Fai push del branch `release/vX.Y.Z`. Deve puntare al commit corrente di
   `main` e coincidere con la versione del pubspec. Gli stessi controlli Rust,
   Flutter, operativi, compatibilità, audit e piattaforme precedono i pacchetti.
4. La CI compila core e client per Linux, Windows e Android, calcola i checksum
   di quei pacchetti e crea una release GitHub **in bozza**. La CI non può
   pubblicarla: non ha una chiave con cui firmare.
5. Prova i pacchetti sui rispettivi sistemi, poi firma e pubblica dal computer che
   ha la chiave, con `gh` autenticato e OpenSSL 3:

   ```sh
   python3 scripts/sign_release.py publish vX.Y.Z
   ```

   Lo script confronta la bozza con i checksum conservati dall’esecuzione della CI
   che l’ha costruita, li firma, carica `checksums.txt.sig` e rende pubblica la
   release. Se qualcosa non coincide si ferma senza pubblicare. Il client vede
   l’aggiornamento solo dopo la pubblicazione come stabile.

La chiave di firma principale viene letta da
`~/.local/share/fedi3-release/update-signing-main.pem` (un altro file con
`--key`). Non copiare mai una chiave privata su GitHub o nel repository. La
seconda chiave serve se la prima viene persa o rubata: si firma con quella e si
sostituisce nell’app la chiave compromessa. Se si perdono entrambe, le app
installate non accettano altri aggiornamenti e la nuova versione va installata a
mano. Per controllare una release a mano, esegui
`python3 scripts/sign_release.py verify vX.Y.Z checksums.txt` con il file `.sig`
accanto.

Il token della CI è in sola lettura per impostazione predefinita. Solo il job
che crea la bozza riceve `contents: write`. La CI non fa commit di log o push
di telemetria nel repository.

Per creare i pacchetti localmente:

```sh
NO_BUMP=1 bash scripts/release_full_linux.sh
```

```powershell
./scripts/release_full_windows.ps1 -NoBump
```

Le dipendenze di compilazione servono sulla macchina di build, non su quella
degli utenti. Entrambi i percorsi includono il core nativo e i checksum SHA256.

Le release richiedono anche un audit RustSec superato. I blocchi RSA/WebRTC
sono stati rimossi l’8 novembre 2026 con test di compatibilità contro le
implementazioni precedenti. Vedi [SECURITY.md](../../SECURITY.md) e la
[verifica della migrazione](audit/crypto_compatibility_2026-11-08.md).
Il controllo resta obbligatorio: nessun advisory è ignorato.

### Controlli sulla bozza

Le release già pubblicate non vengono sovrascritte; una bozza esistente deve
puntare allo stesso commit. Il push di un tag `vX.Y.Z` non costruisce nulla: è
GitHub a creare il tag quando la bozza viene pubblicata.

Prima della pubblicazione i pacchetti Linux richiedono anche l’avvio reale della
GUI con display virtuale su Ubuntu 22.04 e 24.04. La finestra deve diventare
visibile dopo il primo frame Flutter: compilazione e caricamento della sola
libreria del core non bastano. Il controllo copre la regressione ABI della 0.10.0.
