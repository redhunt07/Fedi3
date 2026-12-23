/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! End-to-end encryption of the files sent in chat.
//!
//! A file is encrypted with a key of its own before it leaves the device; the relay
//! stores bytes it cannot read. The key travels in the fragment of the attachment URL,
//! which is inside the encrypted message and which HTTP clients never send. Clients
//! that predate this format keep the URL as it is, so they can show the file after an
//! update.
//!
//! Version 2 packs the file with [`pq::pack`] before encryption, so that documents are
//! smaller. It is used only when it saves space: 0.12.11 and earlier cannot open it, and
//! photos and videos are already compressed.

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce};
use anyhow::{anyhow, bail, ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use hkdf::hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore as _};
use sha2::{Digest, Sha256};

use crate::pq;

const FRAGMENT: &str = "fedi3-e2e=";

/// Format of an encrypted file, written in its reference.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Version {
    Plain,
    Packed,
}

impl Version {
    fn tag(self) -> &'static str {
        match self {
            Self::Plain => "1.",
            Self::Packed => "2.",
        }
    }

    /// Starts every stored file. It also keeps ciphertext from looking like a known format.
    fn magic(self) -> &'static [u8; 8] {
        match self {
            Self::Plain => b"F3E2EM\x00\x01",
            Self::Packed => b"F3E2EM\x00\x02",
        }
    }
}

const NONCE_LEN: usize = 12;

/// Location and key of an encrypted file.
#[derive(Clone, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    version: Version,
    key: [u8; 32],
}

impl Source {
    pub fn parse(reference: &str) -> Result<Self> {
        let (url, fragment) = reference.split_once('#').context("missing file key")?;
        let value = fragment
            .strip_prefix(FRAGMENT)
            .context("missing file key")?;
        let (version, key) = [Version::Plain, Version::Packed]
            .into_iter()
            .find_map(|v| Some((v, value.strip_prefix(v.tag())?)))
            .context("this file needs a newer version of Fedi3")?;
        ensure!(
            url.starts_with("https://") || url.starts_with("http://"),
            "invalid file address"
        );
        Ok(Self {
            url: url.to_string(),
            version,
            key: B64URL
                .decode(key)?
                .try_into()
                .map_err(|_| anyhow!("invalid file key"))?,
        })
    }

    /// Account that uploaded the file and the id of the file there, for addresses of
    /// Fedi3 relays and cores.
    pub fn owner(&self) -> Option<(&str, &str)> {
        let (actor, id) = self.url.rsplit_once("/media/")?;
        (actor.contains("/users/") && crate::media_backend::is_valid_media_id(id))
            .then_some((actor, id))
    }

    /// Name of the local copy. It cannot collide with the account's own files, whatever
    /// address a contact sends.
    pub fn cache_id(&self) -> String {
        format!(
            "e2e-{}.bin",
            hex::encode(&Sha256::digest(self.url.as_bytes())[..20])
        )
    }

    pub fn open(&self, stored: &[u8]) -> Result<Vec<u8>> {
        let magic = self.version.magic();
        let sealed = stored
            .strip_prefix(magic.as_slice())
            .context("not an encrypted chat file")?;
        ensure!(sealed.len() > NONCE_LEN, "encrypted chat file truncated");
        let (nonce, msg) = sealed.split_at(NONCE_LEN);
        let plain = Aes256Gcm::new_from_slice(&self.key)?
            .decrypt(Nonce::from_slice(nonce), Payload { msg, aad: magic })
            .map_err(|_| anyhow!("the chat file was altered or the key is wrong"))?;
        match self.version {
            Version::Plain => Ok(plain),
            Version::Packed => pq::unpack(&plain, pq::MAX_UNPACKED),
        }
    }
}

/// A file ready to be stored, and the key that only the recipients receive.
pub struct Sealed {
    pub bytes: Vec<u8>,
    version: Version,
    key: [u8; 32],
}

impl Sealed {
    pub fn new(plain: &[u8]) -> Result<Self> {
        let packed = pq::pack(plain)?;
        if packed.len() <= plain.len() / 10 * 9 {
            Self::seal(Version::Packed, &packed)
        } else {
            Self::seal(Version::Plain, plain)
        }
    }

    fn seal(version: Version, content: &[u8]) -> Result<Self> {
        let magic = version.magic();
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        let mut nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let sealed = Aes256Gcm::new_from_slice(&key)?
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: content,
                    aad: magic,
                },
            )
            .map_err(|_| anyhow!("encryption failed"))?;
        Ok(Self {
            bytes: [magic.as_slice(), &nonce, &sealed].concat(),
            version,
            key,
        })
    }

    /// Address that goes into the message once the file is stored at `url`.
    pub fn reference(&self, url: &str) -> Result<String> {
        if url.contains('#') {
            bail!("unexpected fragment in the file address");
        }
        Ok(format!(
            "{url}#{FRAGMENT}{}{}",
            self.version.tag(),
            B64URL.encode(self.key)
        ))
    }
}

/// Only media the app plays or shows is served with its own type. Everything else is a
/// plain download, so that a received page or script never runs on the local origin.
pub fn served_type(media_type: &str) -> &str {
    let base = media_type.split(';').next().unwrap_or("").trim();
    let known = base.split_once('/').is_some_and(|(kind, name)| {
        matches!(kind, "image" | "audio" | "video")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'+'))
    });
    if known && !base.contains("svg") && !base.contains("xml") {
        base
    } else {
        "application/octet-stream"
    }
}

/// Players and image widgets cannot send headers everywhere, so the app signs the local
/// address of a file with the internal token.
pub fn address_signature(internal_token: &str, src: &str, media_type: &str, thumb: &str) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(internal_token.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(format!("fedi3-chat-media/v1\n{src}\n{media_type}\n{thumb}").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn address_signature_matches(
    internal_token: &str,
    src: &str,
    media_type: &str,
    thumb: &str,
    signature: &str,
) -> bool {
    use subtle::ConstantTimeEq as _;
    !internal_token.is_empty()
        && bool::from(
            address_signature(internal_token, src, media_type, thumb)
                .as_bytes()
                .ct_eq(signature.as_bytes()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://relay.example/users/bob/media/0123.bin";

    #[test]
    fn only_the_reference_opens_the_file() {
        let plain = b"\xff\xd8\xff\xe0 a private photo".repeat(50);
        let sealed = Sealed::new(&plain).unwrap();
        assert!(!sealed.bytes.windows(15).any(|w| w == b"a private photo"));
        let source = Source::parse(&sealed.reference(URL).unwrap()).unwrap();
        assert_eq!(source.url, URL);
        assert_eq!(source.open(&sealed.bytes).unwrap(), plain);

        let other = Sealed::new(&plain).unwrap();
        assert_ne!(other.bytes, sealed.bytes);
        assert!(source.open(&other.bytes).is_err());
        for index in [0, 9, sealed.bytes.len() - 1] {
            let mut altered = sealed.bytes.clone();
            altered[index] ^= 1;
            assert!(source.open(&altered).is_err(), "byte {index}");
        }
        assert!(source.open(&sealed.bytes[..10]).is_err());
    }

    #[test]
    fn packed_files_are_smaller_and_open() {
        let plain = b"name;city;amount\nAda;Turin;12\n".repeat(400);
        let sealed = Sealed::new(&plain).unwrap();
        assert!(sealed.bytes.len() * 5 < plain.len());
        let reference = sealed.reference(URL).unwrap();
        assert!(reference.starts_with(&format!("{URL}#fedi3-e2e=2.")));
        let source = Source::parse(&reference).unwrap();
        assert_eq!(source.open(&sealed.bytes).unwrap(), plain);

        // The version is authenticated: neither side can be read as the other.
        let mut relabelled = sealed.bytes.clone();
        relabelled[7] = 1;
        let as_plain = Source::parse(&reference.replace("=2.", "=1.")).unwrap();
        assert!(as_plain.open(&sealed.bytes).is_err());
        assert!(as_plain.open(&relabelled).is_err());

        let bomb = pq::pack(&vec![0; pq::MAX_UNPACKED + 1]).unwrap();
        let sealed = Sealed::seal(Version::Packed, &bomb).unwrap();
        let source = Source::parse(&sealed.reference(URL).unwrap()).unwrap();
        assert!(source.open(&sealed.bytes).is_err());
    }

    /// 0.12.11 and earlier open only version 1.
    #[test]
    fn files_that_do_not_shrink_are_sent_as_version_1() {
        let mut photo = vec![0; 50_000];
        OsRng.fill_bytes(&mut photo);
        for plain in [&b""[..], b"short", &photo] {
            let sealed = Sealed::new(plain).unwrap();
            let reference = sealed.reference(URL).unwrap();
            assert!(reference.starts_with(&format!("{URL}#fedi3-e2e=1.")));
            let source = Source::parse(&reference).unwrap();
            assert_eq!(source.open(&sealed.bytes).unwrap(), plain);
        }
    }

    #[test]
    fn addresses_without_a_key_are_not_encrypted_files() {
        for bad in [
            URL.to_string(),
            format!("{URL}#t=10"),
            format!("{URL}#{FRAGMENT}1.AAAA"),
            format!("{URL}#{FRAGMENT}3.{}", B64URL.encode([1; 32])),
            format!("file:///etc/passwd#{FRAGMENT}1.{}", B64URL.encode([1; 32])),
        ] {
            assert!(Source::parse(&bad).is_err(), "{bad}");
        }
        assert!(Sealed::new(b"x")
            .unwrap()
            .reference(&format!("{URL}#a"))
            .is_err());
    }

    #[test]
    fn a_contact_cannot_choose_the_name_of_the_local_copy() {
        let key = B64URL.encode([1; 32]);
        let source = |url: &str| Source::parse(&format!("{url}#{FRAGMENT}1.{key}")).unwrap();
        let own = source(URL);
        assert_eq!(
            own.owner(),
            Some(("https://relay.example/users/bob", "0123.bin"))
        );
        assert!(crate::media_backend::is_valid_media_id(&own.cache_id()));
        assert_ne!(own.cache_id(), source("https://x.example/a").cache_id());
        assert_eq!(source("https://x.example/a").owner(), None);
        assert_eq!(source("https://x.example/users/a/media/../b").owner(), None);
    }

    #[test]
    fn active_content_is_served_as_a_download() {
        assert_eq!(served_type("image/webp"), "image/webp");
        assert_eq!(served_type("audio/mp4; codecs=x"), "audio/mp4");
        for bad in ["text/html", "image/svg+xml", "image/a\r\nX: y", "", "video"] {
            assert_eq!(served_type(bad), "application/octet-stream", "{bad}");
        }
    }

    /// The app computes the same value (`app/test/unit/chat_media_test.dart`).
    #[test]
    fn the_address_signature_is_stable_and_bound_to_every_part() {
        let sign = |t: &str, s: &str, m: &str, p: &str| address_signature(t, s, m, p);
        let good = sign("token", URL, "image/png", "");
        assert_eq!(
            good,
            "f8e45b0a713e52c57df91a4f22df86a98337bc40ecd5a97d5d7439636fb1f31f"
        );
        assert!(address_signature_matches(
            "token",
            URL,
            "image/png",
            "",
            &good
        ));
        for other in [
            sign("other", URL, "image/png", ""),
            sign("token", "x", "image/png", ""),
            sign("token", URL, "text/html", ""),
            sign("token", URL, "image/png", "x"),
        ] {
            assert!(!address_signature_matches(
                "token",
                URL,
                "image/png",
                "",
                &other
            ));
        }
        assert!(!address_signature_matches(
            "",
            URL,
            "",
            "",
            &sign("", URL, "", "")
        ));
    }
}
