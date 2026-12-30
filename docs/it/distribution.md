# Pacchetti di distribuzione

La versione sta in `app/pubspec.yaml` come `<versione>+<build>`. Gli APK separati
ricavano il codice versione dal numero di build: `1000 + build` per armeabi-v7a,
`2000 + build` per arm64-v8a e `4000 + build` per x86_64. Nei comandi seguenti
sostituisci `<versione>` con la release da pacchettizzare. Gli aggiornamenti mantengono la firma già fidata dai
dispositivi. Le chiavi sono conservate privatamente e nei secret di GitHub Actions;
non vanno inserite in Git. La CI richiede la firma configurata, verifica Rust,
Flutter e PostgreSQL e produce AppImage, Windows, APK e .deb con checksum.

## F-Droid

La scansione QR (abbinamento dispositivi, verifica dei contatti e inviti) usa
`flutter_zxing` (zxing-cpp compilato dai sorgenti via FFI) in ogni build: niente
Google ML Kit né Play Services, quindi l’APK normale non ha già alcuna
dipendenza Google per lo scanner della fotocamera. `scripts/prepare_fdroid.py`
è perciò un no-op, mantenuto solo per compatibilità con la ricetta.
`scripts/build_android_fdroid.sh` compila una sola ABI per il percorso di build
dai sorgenti.

Il push tramite Google (`embedded-fcm-distributor`, Apache-2.0) non contiene librerie
Google: parla con i Play Services del telefono quando ci sono. Senza, l'app usa la
propria connessione al relay.

Lo scanner della fotocamera è mostrato solo su Android e iOS (ogni punto di uso
controlla la piattaforma). Da `flutter_zxing` 4 il suo zxing-cpp viene compilato
su ogni piattaforma, Linux compreso: si compila con la libreria GCC 12 di Ubuntu 22.04 (clang 16 o successivo) e
collega libstdc++ in modo statico, quindi l’AppImage resta sul runtime C++
dell’host.

La ricetta `packaging/fdroiddata/org.fedi3.client.yml` resta intenzionalmente
**disabilitata**: occorre ancora verificare la provenienza delle dipendenze native. media_kit
scarica JAR nativi da GitHub e richiede una strategia approvata o una build dai
sorgenti. WebRTC usa artefatti Maven, potenzialmente ammessi dall’eccezione
per repository fidati, da verificare per provenienza e licenze. Un APK compilato o un lint
pulito non dimostrano l’idoneità a F-Droid. Prima della proposta a fdroiddata
servono scanner, verifica licenze e build isolata offline. Metadati, screenshot
e changelog sono in `fastlane/metadata/android`.

F-Droid normalmente firma con una propria chiave. Prima di cambiare canale
esportare identità e dati cifrati e verificare il ripristino: non disinstallare
per aggirare una firma diversa. Vedere la [politica di inclusione](https://f-droid.org/en/docs/Inclusion_Policy/).

## Arch/AUR e derivate

`packaging/aur/PKGBUILD` e `.SRCINFO` preparano `fedi3-bin`, verificando il
checksum dell’AppImage pubblicata. Il launcher usa AppRun, conservandone la
configurazione di librerie e rendering. Per compilare: `makepkg -f` nella
cartella della ricetta; per installare: `sudo pacman -U ./fedi3-bin-<versione>-1-x86_64.pkg.tar.zst`.

AUR riceve ricette, non pacchetti binari. Per inviare la ricetta occorrono
account e chiave SSH registrati, verifica di eventuali manutentori esistenti,
commit e push nel repository `aur@aur.archlinux.org:fedi3-bin.git`.
Non equivale all’inclusione nei repository ufficiali Arch o delle derivate.
[Regole AUR](https://wiki.archlinux.org/title/AUR_submission_guidelines).

## Debian/Ubuntu e derivate

`scripts/build_deb.sh` genera un .deb amd64 dall’AppImage verificata; la CI lo
costruisce su Ubuntu 22.04. Include dipendenze, icona e voce del menu, senza
script che cancellino dati utente. Installazione: `sudo apt install ./fedi3_<versione>-1_amd64.deb`.

`packaging/debian` è una **base per il pacchetto sorgente**, non un caricamento
PPA pronto. Mancano un archivio sorgente offline revisionato con dipendenze
Rust/Dart e SDK Flutter, e la disponibilità di Rust >=1.100 nel builder della
suite scelta. Le regole falliscono esplicitamente se quei sorgenti mancano.

Un PPA Launchpad accetta pacchetti sorgente, non .deb precompilati: dopo aver
risolto i prerequisiti occorrono test sbuild, suite Ubuntu nel changelog,
firma OpenPGP e caricamento dput. Un repository APT indipendente può distribuire
prima i .deb, ma richiede hosting e identità di firma scelti dal manutentore.
[Requisiti PPA](https://ubuntu.com/docs/launchpad/user/reference/packaging/ppas/ppa/).

## Flatpak e menu del PC

La voce del menu avvia `org.fedi3.client`: bisogna aggiornare quel Flatpak,
conservando `~/.var/app/org.fedi3.client` e Secret Service. Flatpak e AppImage
usano directory dati separate; sostituire il collegamento non migra gli account.

Il manifest sorgente usa GNOME SDK 50 e compila core Rust, Flutter e mpv.
Il bundle locale può riutilizzare core già verificato e dipendenze mpv già
installate, compilando Flutter nello SDK per compatibilità ABI. Un bundle
su GitHub non significa che il programma sia stato pubblicato su Flathub.

I dettagli completi, le procedure e i limiti della preparazione si trovano in
[Distribution packages](../distribution.md).

### Preparazione di un repository APT indipendente

`scripts/build_apt_repo.py --output /percorso/repo --unsigned-preview dist/fedi3_<versione>-1_amd64.deb`
prepara pool, Packages, Packages.gz e Release. Per pubblicare sostituire
`--unsigned-preview` con `--signing-key CHIAVE_OPENPGP_ESISTENTE`: vengono generati
InRelease, Release.gpg e chiave pubblica. I client devono usare `signed-by=`;
non disattivare le verifiche di firma. L’archivio preparatorio non è un URL APT
attivo e richiede ancora hosting e identità di firma del manutentore.

L’archivio preparatorio contiene anche l’indice pacman generato con `repo-add`.
Affiancare il pacchetto `.pkg.tar.zst` pubblicato separatamente, firmare pacchetto
e database con la chiave del manutentore e scegliere l’hosting prima di attivare
un repository pubblico. Non equivale a un invio su AUR o nei repository ufficiali.
