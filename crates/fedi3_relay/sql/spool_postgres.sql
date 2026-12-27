-- Backward-compatible auxiliary tables: retain opaque originals across retries.
BEGIN;
SET LOCAL statement_timeout=0;
CREATE TABLE IF NOT EXISTS inbox_spool_ledger (
 id BIGINT PRIMARY KEY, username TEXT NOT NULL, created_at_ms BIGINT NOT NULL,
 method TEXT NOT NULL, path TEXT NOT NULL, query TEXT NOT NULL,
 headers_json TEXT NOT NULL, body_b64 TEXT NOT NULL, body_len BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS spool_ledger_user ON inbox_spool_ledger(username);
CREATE TABLE IF NOT EXISTS inbox_spool_delivery (
 id BIGINT PRIMARY KEY, attempts BIGINT NOT NULL DEFAULT 0,
 next_attempt_ms BIGINT NOT NULL DEFAULT 0, last_attempt_ms BIGINT NULL,
 last_status BIGINT NULL, last_error TEXT NULL, delivered_at_ms BIGINT NULL
);
CREATE INDEX IF NOT EXISTS spool_delivery_due ON inbox_spool_delivery(delivered_at_ms,next_attempt_ms,id);
-- Owner and size, so that a queue is read without its delivered history.
ALTER TABLE inbox_spool_delivery ADD COLUMN IF NOT EXISTS username TEXT NULL;
ALTER TABLE inbox_spool_delivery ADD COLUMN IF NOT EXISTS body_len BIGINT NULL;
CREATE INDEX IF NOT EXISTS spool_delivery_pending ON inbox_spool_delivery(username,next_attempt_ms,id,body_len) WHERE delivered_at_ms IS NULL;
CREATE OR REPLACE FUNCTION spool_preserve_row() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF TG_OP='DELETE' THEN
  INSERT INTO inbox_spool_ledger VALUES(OLD.id,OLD.username,OLD.created_at_ms,OLD.method,OLD.path,OLD.query,OLD.headers_json,OLD.body_b64,OLD.body_len) ON CONFLICT(id) DO NOTHING;
  RETURN OLD;
 END IF;
 INSERT INTO inbox_spool_ledger VALUES(NEW.id,NEW.username,NEW.created_at_ms,NEW.method,NEW.path,NEW.query,NEW.headers_json,NEW.body_b64,NEW.body_len) ON CONFLICT(id) DO NOTHING;
 INSERT INTO inbox_spool_delivery(id,next_attempt_ms,username,body_len) VALUES(NEW.id,NEW.created_at_ms,NEW.username,NEW.body_len) ON CONFLICT(id) DO NOTHING;
 RETURN NEW;
END $$;
DO $$ BEGIN
 IF NOT EXISTS(SELECT 1 FROM pg_trigger WHERE tgname='spool_preserve_insert' AND tgrelid='inbox_spool'::regclass) THEN
  CREATE TRIGGER spool_preserve_insert AFTER INSERT ON inbox_spool FOR EACH ROW EXECUTE FUNCTION spool_preserve_row();
 END IF;
 IF NOT EXISTS(SELECT 1 FROM pg_trigger WHERE tgname='spool_preserve_delete' AND tgrelid='inbox_spool'::regclass) THEN
  CREATE TRIGGER spool_preserve_delete BEFORE DELETE ON inbox_spool FOR EACH ROW EXECUTE FUNCTION spool_preserve_row();
 END IF;
END $$;
CREATE OR REPLACE FUNCTION spool_erase_owner() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 DELETE FROM inbox_spool_delivery WHERE id IN (SELECT id FROM inbox_spool_ledger WHERE username=OLD.username);
 DELETE FROM inbox_spool WHERE username=OLD.username;
 DELETE FROM inbox_spool_ledger WHERE username=OLD.username;
 RETURN OLD;
END $$;
DO $$ BEGIN
 IF NOT EXISTS(SELECT 1 FROM pg_trigger WHERE tgname='spool_owner_erasure' AND tgrelid='users'::regclass) THEN
  CREATE TRIGGER spool_owner_erasure BEFORE DELETE ON users FOR EACH ROW EXECUTE FUNCTION spool_erase_owner();
 END IF;
END $$;
-- Only what is missing: copying whole queues again would slow down every start.
INSERT INTO inbox_spool_ledger SELECT * FROM inbox_spool s
 WHERE NOT EXISTS(SELECT 1 FROM inbox_spool_ledger l WHERE l.id=s.id);
INSERT INTO inbox_spool SELECT l.* FROM inbox_spool_ledger l JOIN users u ON u.username=l.username
 WHERE NOT EXISTS(SELECT 1 FROM inbox_spool s WHERE s.id=l.id);
INSERT INTO inbox_spool_delivery(id,next_attempt_ms,username,body_len) SELECT id,created_at_ms,username,body_len FROM inbox_spool s
 WHERE NOT EXISTS(SELECT 1 FROM inbox_spool_delivery d WHERE d.id=s.id);
-- Rows written by an earlier version, also after a rollback to it.
UPDATE inbox_spool_delivery SET
 username=(SELECT l.username FROM inbox_spool_ledger l WHERE l.id=inbox_spool_delivery.id),
 body_len=(SELECT l.body_len FROM inbox_spool_ledger l WHERE l.id=inbox_spool_delivery.id)
 WHERE username IS NULL;
COMMIT;
