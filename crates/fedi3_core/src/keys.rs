/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use anyhow::{Context, Result};
use directories::ProjectDirs;
use fedi3_protocol::crypto::{self, PrivateDecryptingKey, PublicEncryptingKey};
use sha2::Digest as _;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Identity {
    pub private_key: PrivateDecryptingKey,
    pub public_key: PublicEncryptingKey,
    pub public_key_pem: String,
    pub private_key_pem: String,
}

pub fn default_data_dir() -> Result<PathBuf> {
    if let Ok(v) = std::env::var("FEDI3_DATA_DIR") {
        return Ok(PathBuf::from(v));
    }
    let proj = ProjectDirs::from("net", "fedi3", "Fedi3")
        .context("unable to determine platform data dir")?;
    Ok(proj.data_local_dir().to_path_buf())
}

/// Restrict a directory to the owner (0700) on Unix. Best-effort on other platforms.
pub fn secure_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let perms = fs::Permissions::from_mode(0o700);
        fs::set_permissions(path, perms)
            .with_context(|| format!("chmod 0700 {}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Restrict a file to the owner (0600) on Unix. Best-effort on other platforms.
pub fn secure_file(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(path, perms)
            .with_context(|| format!("chmod 0600 {}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Write a secret file atomically (temp file + rename) and with 0600 permissions.
pub fn write_secret_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).with_context(|| format!("create dir {}", dir.display()))?;
    secure_dir(dir)?;
    let tmp = dir.join(format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("secret"),
        std::process::id()
    ));
    fs::write(&tmp, bytes).with_context(|| format!("write {}", tmp.display()))?;
    secure_file(&tmp)?;
    fs::rename(&tmp, path)
        .with_context(|| format!("rename {} -> {}", tmp.display(), path.display()))?;
    secure_file(path)?;
    Ok(())
}

/// Key that encrypts the account's secret files at rest. The app keeps it in
/// the operating system's credential store and hands it over at every start,
/// so a copy of the data directory alone no longer holds a usable account key.
#[derive(Clone)]
pub struct StorageKey([u8; 32]);

impl StorageKey {
    /// Parses the base64 value of `storage_key_b64`. Absent or blank means the
    /// caller has no credential store: files stay as they are.
    pub fn from_config(value: Option<&str>) -> Result<Option<Self>> {
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        let bytes = B64.decode(value).context("decode storage_key_b64")?;
        let key: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow::anyhow!("storage_key_b64 must hold 32 bytes"))?;
        Ok(Some(Self(key)))
    }

    fn seal(&self, label: &str, plain: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::{aead::Aead, aead::Payload, Aes256Gcm, KeyInit as _, Nonce};
        use rand::Rng as _;
        let mut nonce = [0u8; 12];
        rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut nonce);
        let sealed = Aes256Gcm::new_from_slice(&self.0)?
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plain,
                    aad: label.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("encrypt {label}"))?;
        let mut out = Vec::with_capacity(SEALED_MAGIC.len() + nonce.len() + sealed.len());
        out.extend_from_slice(SEALED_MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    fn open(&self, label: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::{aead::Aead, aead::Payload, Aes256Gcm, KeyInit as _, Nonce};
        let body = sealed
            .strip_prefix(SEALED_MAGIC)
            .filter(|body| body.len() > 12)
            .with_context(|| format!("{label}: not an encrypted Fedi3 key file"))?;
        let (nonce, msg) = body.split_at(12);
        Aes256Gcm::new_from_slice(&self.0)?
            .decrypt(
                &Nonce::try_from(nonce)?,
                Payload {
                    msg,
                    aad: label.as_bytes(),
                },
            )
            .map_err(|_| {
                anyhow::anyhow!(
                    "{label} cannot be decrypted with this device's key: restore a backup or recovery package; existing data retained"
                )
            })
    }
}

const SEALED_MAGIC: &[u8] = b"FEDI3-SEALED-1\n";

/// A secret that lives in the data directory either in the clear (`plain`,
/// written by clients without a credential store) or encrypted (`sealed`).
pub struct SecretFile {
    pub plain: &'static str,
    pub sealed: &'static str,
}

pub const IDENTITY_FILE: SecretFile = SecretFile {
    plain: "identity_private_key.pem",
    sealed: "identity_private_key.enc",
};

pub const P2P_KEYPAIR_FILE: SecretFile = SecretFile {
    plain: "p2p_keypair.pb",
    sealed: "p2p_keypair.enc",
};

impl SecretFile {
    /// True when only the encrypted file is on disk.
    pub fn is_sealed(&self, dir: &Path) -> bool {
        dir.join(self.sealed).exists() && !dir.join(self.plain).exists()
    }

    pub fn exists(&self, dir: &Path) -> bool {
        dir.join(self.plain).exists() || dir.join(self.sealed).exists()
    }

    /// Reads the secret, or `None` when it was never written.
    ///
    /// With a storage key, a file still in the clear is encrypted here: the
    /// encrypted copy is written, read back and compared before the clear file
    /// is removed, so an interrupted run never leaves the account without a
    /// readable key. `validate` runs on clear content first, so a damaged file
    /// is reported and left untouched instead of being encrypted.
    pub fn load(
        &self,
        dir: &Path,
        key: Option<&StorageKey>,
        validate: impl Fn(&[u8]) -> Result<()>,
    ) -> Result<Option<Vec<u8>>> {
        let plain_path = dir.join(self.plain);
        let sealed_path = dir.join(self.sealed);
        if sealed_path.exists() {
            let key = key.with_context(|| {
                format!(
                    "{} is encrypted but this device's key is unavailable: unlock the system keyring and restart; existing data retained",
                    self.sealed
                )
            })?;
            let sealed = fs::read(&sealed_path)
                .with_context(|| format!("read {}", sealed_path.display()))?;
            let bytes = key.open(self.sealed, &sealed)?;
            secure_file(&sealed_path)?;
            // Left behind when a previous migration stopped after writing the
            // encrypted copy. Only an identical clear copy is removed.
            if let Ok(leftover) = fs::read(&plain_path) {
                if leftover == bytes {
                    let _ = fs::remove_file(&plain_path);
                }
            }
            return Ok(Some(bytes));
        }
        if !plain_path.exists() {
            return Ok(None);
        }
        let bytes =
            fs::read(&plain_path).with_context(|| format!("read {}", plain_path.display()))?;
        validate(&bytes).with_context(|| format!("parse {}", plain_path.display()))?;
        secure_file(&plain_path)?;
        if let Some(key) = key {
            self.write_sealed(dir, key, &bytes)?;
            fs::remove_file(&plain_path)
                .with_context(|| format!("remove {}", plain_path.display()))?;
        }
        Ok(Some(bytes))
    }

    /// Writes a new secret: encrypted with a storage key, in the clear without.
    pub fn store(&self, dir: &Path, key: Option<&StorageKey>, bytes: &[u8]) -> Result<()> {
        match key {
            Some(key) => self.write_sealed(dir, key, bytes),
            None => write_secret_atomic(&dir.join(self.plain), bytes),
        }
    }

    fn write_sealed(&self, dir: &Path, key: &StorageKey, bytes: &[u8]) -> Result<()> {
        let path = dir.join(self.sealed);
        write_secret_atomic(&path, &key.seal(self.sealed, bytes)?)?;
        let written = fs::read(&path).with_context(|| format!("read back {}", path.display()))?;
        anyhow::ensure!(
            key.open(self.sealed, &written)? == bytes,
            "{} failed verification after writing",
            self.sealed
        );
        Ok(())
    }
}

fn validate_identity_pem(bytes: &[u8]) -> Result<()> {
    let pem = std::str::from_utf8(bytes).context("identity key is not text")?;
    crypto::rsa_private_key(pem)?;
    Ok(())
}

/// The stored account key, or `None` on a data directory without one.
pub fn read_identity_pem(dir: &Path, key: Option<&StorageKey>) -> Result<Option<String>> {
    IDENTITY_FILE
        .load(dir, key, validate_identity_pem)?
        .map(|bytes| String::from_utf8(bytes).context("identity key is not text"))
        .transpose()
}

pub fn load_or_generate_identity(dir: impl AsRef<Path>) -> Result<Identity> {
    load_or_generate_identity_with(dir, None)
}

pub fn load_or_generate_identity_with(
    dir: impl AsRef<Path>,
    storage_key: Option<&StorageKey>,
) -> Result<Identity> {
    let dir = dir.as_ref();
    fs::create_dir_all(dir).with_context(|| format!("create data dir: {}", dir.display()))?;
    secure_dir(dir)?;

    // A corrupted or undecryptable file must fail loudly instead of silently
    // regenerating a new identity (which would change the actor DID and break
    // federation).
    let priv_pem = match read_identity_pem(dir, storage_key)? {
        Some(pem) => pem,
        None => {
            let priv_pem = crypto::rsa_generate_private_pem()?;
            IDENTITY_FILE.store(dir, storage_key, priv_pem.as_bytes())?;
            priv_pem
        }
    };

    let private_key = crypto::rsa_private_key(&priv_pem).context("parse private key pem")?;
    let public_key = private_key.public_key();
    let public_key_pem = crypto::rsa_public_pem(&priv_pem)?;

    Ok(Identity {
        private_key,
        public_key,
        public_key_pem,
        private_key_pem: priv_pem,
    })
}

/// Normalize a PEM document so that whitespace/newline differences do not change the DID.
pub fn normalize_pem(pem: &str) -> String {
    let normalized = pem.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

pub fn did_from_public_key_pem(public_key_pem: &str) -> String {
    let mut h = sha2::Sha256::new();
    h.update(normalize_pem(public_key_pem).as_bytes());
    let hex = hex::encode(h.finalize());
    // 128-bit (32 hex) identifier is enough for UX and avoids huge strings.
    format!("did:fedi3:{}", &hex[..32])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn did_is_stable_across_whitespace() {
        let pem = "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----";
        let padded = "-----BEGIN PUBLIC KEY-----\r\n  AAAA  \r\n\r\n-----END PUBLIC KEY-----\n";
        assert_eq!(
            did_from_public_key_pem(pem),
            did_from_public_key_pem(padded)
        );
    }

    #[test]
    fn identity_files_have_restricted_permissions() {
        let dir = TempDir::new("keys");
        let path = dir.path().join("app");
        let identity = load_or_generate_identity(&path).unwrap();
        assert!(!identity.private_key_pem.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(path.join("identity_private_key.pem"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
            let dir_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
        }
    }

    #[test]
    fn corrupted_key_file_is_an_error_not_a_regeneration() {
        let dir = TempDir::new("keys");
        let path = dir.path().join("app");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("identity_private_key.pem"), "not a pem").unwrap();
        assert!(load_or_generate_identity(&path).is_err());
    }
}

#[cfg(test)]
mod sealed_storage {
    use super::*;
    use crate::test_support::TempDir;
    use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

    fn key(byte: u8) -> StorageKey {
        StorageKey::from_config(Some(&B64.encode([byte; 32])))
            .unwrap()
            .unwrap()
    }

    #[test]
    fn storage_key_must_be_32_bytes_and_blank_means_none() {
        assert!(StorageKey::from_config(None).unwrap().is_none());
        assert!(StorageKey::from_config(Some("  ")).unwrap().is_none());
        assert!(StorageKey::from_config(Some(&B64.encode([1u8; 16]))).is_err());
        assert!(StorageKey::from_config(Some("not base64!")).is_err());
    }

    #[test]
    fn new_identity_is_written_encrypted_only() {
        let dir = TempDir::new("sealed-new");
        let identity = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        assert!(!dir.path().join(IDENTITY_FILE.plain).exists());
        let sealed = fs::read(dir.path().join(IDENTITY_FILE.sealed)).unwrap();
        assert!(sealed.starts_with(SEALED_MAGIC));
        let needle = b"PRIVATE KEY";
        assert!(!sealed.windows(needle.len()).any(|w| w == needle));
        let again = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        assert_eq!(again.private_key_pem, identity.private_key_pem);
    }

    #[test]
    fn existing_clear_identity_is_migrated_without_changing_it() {
        let dir = TempDir::new("sealed-migrate");
        let original = load_or_generate_identity(dir.path()).unwrap();
        assert!(dir.path().join(IDENTITY_FILE.plain).exists());
        let migrated = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        assert_eq!(migrated.private_key_pem, original.private_key_pem);
        assert_eq!(migrated.public_key_pem, original.public_key_pem);
        assert!(!dir.path().join(IDENTITY_FILE.plain).exists());
        assert!(dir.path().join(IDENTITY_FILE.sealed).exists());
    }

    #[test]
    fn missing_or_wrong_key_is_an_error_and_never_a_new_identity() {
        let dir = TempDir::new("sealed-locked");
        let original = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        let sealed = fs::read(dir.path().join(IDENTITY_FILE.sealed)).unwrap();
        assert!(load_or_generate_identity(dir.path()).is_err());
        assert!(load_or_generate_identity_with(dir.path(), Some(&key(8))).is_err());
        assert!(!dir.path().join(IDENTITY_FILE.plain).exists());
        assert_eq!(
            fs::read(dir.path().join(IDENTITY_FILE.sealed)).unwrap(),
            sealed
        );
        let again = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        assert_eq!(again.private_key_pem, original.private_key_pem);
    }

    #[test]
    fn damaged_clear_file_is_left_untouched_instead_of_encrypted() {
        let dir = TempDir::new("sealed-damaged");
        fs::write(dir.path().join(IDENTITY_FILE.plain), "not a pem").unwrap();
        assert!(load_or_generate_identity_with(dir.path(), Some(&key(7))).is_err());
        assert_eq!(
            fs::read(dir.path().join(IDENTITY_FILE.plain)).unwrap(),
            b"not a pem"
        );
        assert!(!dir.path().join(IDENTITY_FILE.sealed).exists());
    }

    #[test]
    fn interrupted_migration_resumes_and_removes_the_clear_copy() {
        let dir = TempDir::new("sealed-interrupted");
        let original = load_or_generate_identity(dir.path()).unwrap();
        // Encrypted copy written, clear copy not yet removed.
        IDENTITY_FILE
            .store(
                dir.path(),
                Some(&key(7)),
                original.private_key_pem.as_bytes(),
            )
            .unwrap();
        assert!(dir.path().join(IDENTITY_FILE.plain).exists());
        let resumed = load_or_generate_identity_with(dir.path(), Some(&key(7))).unwrap();
        assert_eq!(resumed.private_key_pem, original.private_key_pem);
        assert!(!dir.path().join(IDENTITY_FILE.plain).exists());
    }

    #[test]
    fn a_file_sealed_under_one_name_does_not_open_under_another() {
        let dir = TempDir::new("sealed-label");
        P2P_KEYPAIR_FILE
            .store(dir.path(), Some(&key(7)), b"peer")
            .unwrap();
        fs::rename(
            dir.path().join(P2P_KEYPAIR_FILE.sealed),
            dir.path().join(IDENTITY_FILE.sealed),
        )
        .unwrap();
        assert!(IDENTITY_FILE
            .load(dir.path(), Some(&key(7)), |_| Ok(()))
            .is_err());
    }
}

#[cfg(test)]
mod legacy_compatibility {
    #[test]
    fn loading_old_profile_keeps_private_file_public_key_and_did_identical() {
        let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let public = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../fedi3_protocol/tests/fixtures/legacy_rsa/vectors.json"
        ))
        .unwrap();
        let dir = crate::test_support::TempDir::new("legacy-profile-crypto");
        let path = dir.path().join("identity_private_key.pem");
        super::write_secret_atomic(&path, private.as_bytes()).unwrap();
        for _ in 0..2 {
            let identity = super::load_or_generate_identity(dir.path()).unwrap();
            assert_eq!(identity.private_key_pem, private);
            assert_eq!(identity.public_key_pem, public);
            assert_eq!(
                super::did_from_public_key_pem(public),
                vectors["did"].as_str().unwrap()
            );
            assert_eq!(std::fs::read(&path).unwrap(), private.as_bytes());
        }
        super::write_secret_atomic(&path, b"corrupt old identity").unwrap();
        assert!(super::load_or_generate_identity(dir.path()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"corrupt old identity");
    }
}

#[cfg(test)]
mod old_provider_interoperability {
    #[test]
    #[ignore = "requires the isolated legacy oracle built by scripts/verify_legacy_webrtc.py"]
    fn legacy_rsa_09_reads_new_envelopes_and_signatures() {
        use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
        use fedi3_protocol::crypto;
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let private = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/private.pem");
        let public = include_str!("../../fedi3_protocol/tests/fixtures/legacy_rsa/public.pem");
        let message = b"new client to existing profile: UTF-8 e contenuto precedente";
        let mut child = Command::new(std::env::var("FEDI3_LEGACY_WEBRTC_PEER").unwrap())
            .arg("rsa")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = serde_json::json!({"private": private, "public": public,
            "message": B64.encode(message),
            "encrypted": B64.encode(crypto::rsa_oaep_encrypt(public, message).unwrap()),
            "signature": B64.encode(crypto::rsa_sign_sha256(private, message).unwrap())});
        writeln!(child.stdin.take().unwrap(), "{payload}").unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "old RSA rejected new envelope/signature"
        );
        let result: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(result["signature_valid"], true);
        assert_eq!(
            B64.decode(result["decrypted"].as_str().unwrap()).unwrap(),
            message
        );
    }
}
