/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::http_retry::send_with_retry;
use anyhow::{Context, Result};
use async_trait::async_trait;
use rand::{rngs::SysRng, Rng};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct MediaConfig {
    /// "local" (default), "relay" oppure "webdav"
    pub backend: Option<String>,
    pub max_local_cache_bytes: Option<u64>,

    // WebDAV (S3-like support can be added later).
    pub webdav_base_url: Option<String>,
    pub webdav_username: Option<String>,
    pub webdav_password: Option<String>,
    pub webdav_bearer_token: Option<String>,

    // Relay media backend.
    pub relay_base_url: Option<String>,
    pub relay_token: Option<String>,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            backend: Some("local".to_string()),
            max_local_cache_bytes: Some(2 * 1024 * 1024 * 1024),
            webdav_base_url: None,
            webdav_username: None,
            webdav_password: None,
            webdav_bearer_token: None,
            relay_base_url: None,
            relay_token: None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MediaUploadResponse {
    pub id: String,
    pub url: String,
    #[serde(rename = "mediaType")]
    pub media_type: String,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blurhash: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MediaSaved {
    pub response: MediaUploadResponse,
    /// Nome file locale salvato in `data_dir/media/` (se presente).
    pub local_name: Option<String>,
}

#[async_trait]
pub trait MediaBackend: Send + Sync {
    async fn save_upload(
        &self,
        username: &str,
        public_base_url: &str,
        filename: &str,
        content_type: Option<&str>,
        bytes: &[u8],
    ) -> Result<MediaSaved>;
}

pub fn media_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("media")
}

/// M-18/M-10: relay-controlled media ids must stay inside the media directory.
pub fn is_valid_media_id(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
}

/// Resolve the persisted filename before the public ID: uploads and restored
/// caches can retain their original filename after their public ID changes.
pub fn load_cached_media(
    data_dir: &Path,
    id: &str,
    local_name: Option<&str>,
) -> Result<(Vec<u8>, String)> {
    if let Some(local) = local_name {
        if let Ok(media) = load_media(data_dir, local) {
            return Ok(media);
        }
    }
    load_media(data_dir, id)
}

pub fn load_media(data_dir: &Path, stored_name: &str) -> Result<(Vec<u8>, String)> {
    if !is_valid_media_id(stored_name) {
        anyhow::bail!("invalid media id: {stored_name}");
    }
    let path = media_dir(data_dir).join(stored_name);
    let bytes = std::fs::read(&path).with_context(|| format!("read media {path:?}"))?;
    let mime = mime_guess::from_path(&path)
        .first()
        .map(|m| m.to_string())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    Ok((bytes, mime))
}

fn sanitized_ext(filename: &str) -> String {
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    ext.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// H-05: image validation and bounded decoding live in the shared media
/// codec crate so the core and the relay apply the same limits.
pub use fedi3_media::image_codec::{decode_image_limited, MAX_IMAGE_ALLOC_BYTES, MAX_IMAGE_DIM};

/// H-05: validate image magic bytes before handing the buffer to the decoder.
pub fn is_supported_image(bytes: &[u8]) -> bool {
    fedi3_media::sniff(bytes, None).kind == fedi3_media::MediaKind::Image
}

pub fn probe_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    fedi3_media::image_dimensions(bytes)
}

pub struct LocalFsMediaBackend {
    data_dir: PathBuf,
}

impl LocalFsMediaBackend {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }
}

#[async_trait]
impl MediaBackend for LocalFsMediaBackend {
    async fn save_upload(
        &self,
        username: &str,
        public_base_url: &str,
        filename: &str,
        content_type: Option<&str>,
        bytes: &[u8],
    ) -> Result<MediaSaved> {
        let dir = media_dir(&self.data_dir);
        std::fs::create_dir_all(&dir).context("create media dir")?;

        let id = new_id();
        let ext = sanitized_ext(filename);
        let media_type = content_type
            .map(|s| s.to_string())
            .or_else(|| {
                mime_guess::from_path(filename)
                    .first()
                    .map(|m| m.to_string())
            })
            .unwrap_or_else(|| "application/octet-stream".to_string());

        let stored_name = if ext.is_empty() {
            id.clone()
        } else {
            format!("{id}.{ext}")
        };
        let path = dir.join(&stored_name);
        std::fs::write(&path, bytes).context("write media file")?;

        let base = public_base_url.trim_end_matches('/');
        let url = format!("{base}/users/{username}/media/{stored_name}");

        Ok(MediaSaved {
            response: MediaUploadResponse {
                id: stored_name.clone(),
                url,
                media_type,
                size: bytes.len() as u64,
                width: None,
                height: None,
                blurhash: None,
            },
            local_name: Some(stored_name),
        })
    }
}

pub struct WebDavMediaBackend {
    base_url: String,
    username: Option<String>,
    password: Option<String>,
    bearer_token: Option<String>,
    http: reqwest::Client,
}

impl WebDavMediaBackend {
    pub fn new(
        base_url: String,
        username: Option<String>,
        password: Option<String>,
        bearer_token: Option<String>,
        http: reqwest::Client,
    ) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            username,
            password,
            bearer_token,
            http,
        }
    }
}

#[async_trait]
impl MediaBackend for WebDavMediaBackend {
    async fn save_upload(
        &self,
        _username: &str,
        _public_base_url: &str,
        filename: &str,
        content_type: Option<&str>,
        bytes: &[u8],
    ) -> Result<MediaSaved> {
        let id = new_id();
        let ext = sanitized_ext(filename);
        let stored_name = if ext.is_empty() {
            id.clone()
        } else {
            format!("{id}.{ext}")
        };

        let media_type = content_type
            .map(|s| s.to_string())
            .or_else(|| {
                mime_guess::from_path(filename)
                    .first()
                    .map(|m| m.to_string())
            })
            .unwrap_or_else(|| "application/octet-stream".to_string());

        let url = format!("{}/{}", self.base_url, stored_name);
        let mut req = self.http.put(&url).body(bytes.to_vec());
        req = req.header("Content-Type", &media_type);
        if let Some(tok) = &self.bearer_token {
            req = req.header("Authorization", format!("Bearer {}", tok));
        } else if let (Some(u), Some(p)) = (&self.username, &self.password) {
            req = req.basic_auth(u, Some(p));
        }

        let resp = send_with_retry(|| req.try_clone().unwrap(), 3)
            .await
            .context("webdav put")?;
        let status = resp.status();
        if !status.is_success() && status.as_u16() != 201 && status.as_u16() != 204 {
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("webdav upload failed: {} {}", status, text);
        }

        Ok(MediaSaved {
            response: MediaUploadResponse {
                id: stored_name.clone(),
                url: url.clone(),
                media_type,
                size: bytes.len() as u64,
                width: None,
                height: None,
                blurhash: None,
            },
            local_name: None,
        })
    }
}

pub struct RelayMediaBackend {
    data_dir: PathBuf,
    http: reqwest::Client,
    relay_base_url: String,
    relay_token: String,
}

impl RelayMediaBackend {
    pub fn new(
        data_dir: PathBuf,
        http: reqwest::Client,
        relay_base_url: String,
        relay_token: String,
    ) -> Self {
        Self {
            data_dir,
            http,
            relay_base_url: relay_base_url.trim_end_matches('/').to_string(),
            relay_token: relay_token.trim().to_string(),
        }
    }
}

#[async_trait]
impl MediaBackend for RelayMediaBackend {
    async fn save_upload(
        &self,
        username: &str,
        _public_base_url: &str,
        filename: &str,
        content_type: Option<&str>,
        bytes: &[u8],
    ) -> Result<MediaSaved> {
        let dir = media_dir(&self.data_dir);
        std::fs::create_dir_all(&dir).context("create media dir")?;
        let ext = sanitized_ext(filename);
        let ext = if ext.is_empty() {
            "bin".to_string()
        } else {
            ext
        };
        let media_type = content_type
            .map(|s| s.to_string())
            .or_else(|| {
                mime_guess::from_path(filename)
                    .first()
                    .map(|m| m.to_string())
            })
            .unwrap_or_else(|| "application/octet-stream".to_string());
        let id = new_id();
        let stored_name = format!("{id}.{ext}");
        let path = dir.join(&stored_name);
        std::fs::write(&path, bytes).context("write media file")?;

        let url = format!("{}/users/{}/media", self.relay_base_url, username);
        let req = self
            .http
            .post(url)
            .header("Authorization", format!("Bearer {}", self.relay_token))
            .header("X-Filename", filename)
            .header("Content-Type", &media_type)
            .body(bytes.to_vec());
        let resp = send_with_retry(|| req.try_clone().unwrap(), 3)
            .await
            .context("relay upload request failed")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("relay upload failed: {} {}", status, text);
        }
        let response = resp
            .json::<MediaUploadResponse>()
            .await
            .context("relay upload json")?;
        Ok(MediaSaved {
            response,
            local_name: Some(stored_name),
        })
    }
}

pub fn build_media_backend(
    cfg: MediaConfig,
    data_dir: PathBuf,
    http: reqwest::Client,
) -> Result<(MediaConfig, Box<dyn MediaBackend>)> {
    let backend = cfg
        .backend
        .clone()
        .unwrap_or_else(|| "local".to_string())
        .to_lowercase();
    match backend.as_str() {
        "local" => Ok((cfg, Box::new(LocalFsMediaBackend::new(data_dir)))),
        "webdav" => {
            let base = cfg.webdav_base_url.clone().ok_or_else(|| {
                anyhow::anyhow!("media.backend=webdav requires media.webdav_base_url")
            })?;
            Ok((
                cfg.clone(),
                Box::new(WebDavMediaBackend::new(
                    base,
                    cfg.webdav_username.clone(),
                    cfg.webdav_password.clone(),
                    cfg.webdav_bearer_token.clone(),
                    http,
                )),
            ))
        }
        "relay" => {
            let base = cfg.relay_base_url.clone().ok_or_else(|| {
                anyhow::anyhow!("media.backend=relay requires media.relay_base_url")
            })?;
            let token = cfg
                .relay_token
                .clone()
                .ok_or_else(|| anyhow::anyhow!("media.backend=relay requires media.relay_token"))?;
            Ok((
                cfg.clone(),
                Box::new(RelayMediaBackend::new(data_dir, http, base, token)),
            ))
        }
        _ => anyhow::bail!("unsupported media.backend: {backend}"),
    }
}

fn new_id() -> String {
    let mut b = [0u8; 16];
    rand::rand_core::UnwrapErr(SysRng).fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn restored_media_uses_persisted_name_and_survives_reopen() {
        let dir = crate::test_support::TempDir::new("restored-media-cache");
        std::fs::create_dir_all(media_dir(dir.path())).unwrap();
        let old = "0123456789abcdef0123456789abcdef.png";
        let public = "abcdef0123456789abcdef0123456789.png";
        std::fs::write(media_dir(dir.path()).join(old), b"cached-image").unwrap();
        let (bytes, _) = load_cached_media(dir.path(), public, Some(old)).unwrap();
        assert_eq!(bytes, b"cached-image");
        assert!(load_cached_media(dir.path(), public, Some("../../private")).is_err());
        std::fs::write(media_dir(dir.path()).join(public), b"fallback-image").unwrap();
        assert_eq!(
            load_cached_media(dir.path(), public, Some("missing.png"))
                .unwrap()
                .0,
            b"fallback-image"
        );
    }
}
