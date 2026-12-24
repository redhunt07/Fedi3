# Backup e ripristino

Questi script eseguono il backup e il ripristino del database PostgreSQL del
relay e dei media locali. Leggono la configurazione da `.env` (utente e database
PostgreSQL inclusi), verificano l'integrità dell'archivio e applicano una
retention (`BACKUP_KEEP`, default 7 copie). Non richiedono che l'utente o il
database si chiamino `fedi3`. Vedi [deploy_server.md](deploy_server.md) per la
struttura del deployment.

Il file `.env` viene letto come dati, senza `source` o `eval`: sono supportate
assegnazioni letterali `KEY=VALUE`, anche con virgolette esterne. Comandi shell
e sostituzioni `$(...)` non vengono eseguiti. Le variabili già definite
nell'ambiente hanno precedenza. Docker Compose continua a leggere e interpolare
il proprio `.env`; il parser degli script non esporta valori letterali che
potrebbero sovrascrivere quell'interpolazione.

## PostgreSQL (relay)

```bash
scripts/backup_relay_pg.sh [dir_destinazione]
scripts/restore_relay_pg.sh <file.sql.gz> [--yes]
```

Il backup usa `pg_dump -U "$FEDI3_RELAY_PG_USER" -d "$FEDI3_RELAY_PG_DB" --no-owner --no-privileges`, controlla che il file non sia vuoto e che l'archivio gzip sia integro.

Il restore:

1. verifica l'archivio;
2. chiede conferma (salvo `--yes`) perché sovrascrive schema e dati;
3. ferma il relay per evitare scritture concorrenti;
4. esegue `psql -v ON_ERROR_STOP=1`;
5. riavvia il relay solo se il restore è andato a buon fine.

Se `psql` fallisce, il relay resta fermo: è intenzionale, così non riparte su un database a metà.

## Media (storage locale)

```bash
scripts/backup_relay_media.sh [dir_destinazione]
scripts/restore_relay_media.sh <file.tar.gz> [--yes]
```

L'archivio contiene i percorsi relativi alla directory media (`media/...`), quindi il restore non crea il tipico annidamento `/data/media/data/media/...`. Il restore riconosce anche gli archivi legacy con percorsi assoluti (`/data/media/...`) e li estrae alla radice corretta.

## Verifica di un backup

```bash
gzip -t backups/relay_pg_<ts>.sql.gz
gzip -t backups/relay_media_<ts>.tar.gz
tar -tzf backups/relay_media_<ts>.tar.gz | head
```

Un backup non verificato non è un backup.

## Migrazioni dello schema

Lo schema viene applicato automaticamente dal relay all'avvio, con migrazioni numerate e idempotenti. Per applicarlo a mano (di solito non serve):

```bash
cat crates/fedi3_relay/sql/postgres_schema.sql | \
  docker compose exec -T postgres psql -U "$FEDI3_RELAY_PG_USER" -d "$FEDI3_RELAY_PG_DB"
```

## Backup delle impostazioni del client

La schermata **Backup** dell'app esporta le impostazioni, le preferenze
dell'interfaccia e le chiavi dell'account (chiave di firma RSA e identità chat),
quindi il file permette di entrare da un altro dispositivo: **Login → Importa un
file di backup**. Il formato v2 cifra il JSON con AES-GCM e PBKDF2-SHA256; la
passphrase deve essere di almeno 12 caratteri e non viene salvata nel file, quindi
va conservata separatamente. Chi ha entrambi può usare l'account. Un file
modificato o una passphrase errata impediscono l'importazione. I vecchi JSON v1
sono ancora importabili e devono essere trattati come segreti in chiaro.

L'export non contiene chiavi libp2p, database dei messaggi o media: un nuovo
dispositivo li riceve dal relay e dagli altri dispositivi dell'account. Per una
copia completa, arrestare il client e conservare anche una copia cifrata della
directory dati del core (`FEDI3_DATA_DIR`).

I backup creati fino alla 0.12.14 non contengono le chiavi dell'account. L'app
avvisa prima di importarne uno dove le chiavi mancano; serve solo insieme alla
directory dati del core.

## Media su S3/WebDAV

Con `FEDI3_RELAY_MEDIA_BACKEND=s3` o `webdav`, il backup dei media è a carico del
provider: `backup_relay_media.sh` archivia solo la directory locale. Verifica che
la retention e la replica del bucket siano configurate.

## Documentazione correlata

- [deploy_server.md](deploy_server.md) — installazione automatica del server
- [deploy_relay.md](deploy_relay.md) — configurazione e monitoraggio del relay
- [troubleshooting.md](troubleshooting.md) — diagnosi
