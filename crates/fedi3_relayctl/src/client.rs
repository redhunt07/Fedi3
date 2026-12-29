/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Which relay to talk to, and the requests to its administration.
use anyhow::{bail, ensure, Context, Result};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

/// The relays saved by `relayctl login`.
#[derive(Default, Serialize, Deserialize)]
pub struct Saved(pub BTreeMap<String, Profile>);

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub url: String,
    token: String,
}

fn saved_path() -> Result<PathBuf> {
    let dir = if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        PathBuf::from(dir)
    } else if let Some(dir) = std::env::var_os("APPDATA") {
        PathBuf::from(dir)
    } else {
        let home = std::env::var_os("HOME").context("no home folder to keep the relays in")?;
        PathBuf::from(home).join(".config")
    };
    Ok(dir.join("fedi3").join("relayctl.json"))
}

impl Saved {
    pub fn load() -> Result<Self> {
        let Ok(path) = saved_path() else {
            return Ok(Self::default());
        };
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("{} is not readable", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| path.display().to_string()),
        }
    }

    /// The file holds admin tokens: only its owner may read it.
    pub fn store(&self) -> Result<PathBuf> {
        use std::io::Write as _;
        let path = saved_path()?;
        std::fs::create_dir_all(path.parent().context("no folder")?)?;
        let new = path.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&new)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.sync_all()?;
        std::fs::rename(&new, &path)?;
        Ok(path)
    }
}

pub struct Target<'a> {
    pub relay: Option<&'a str>,
    pub url: Option<&'a str>,
    pub token_file: Option<&'a std::path::Path>,
    pub allow_http: bool,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn clean_url(url: &str) -> Result<String> {
    let url = url.trim().trim_end_matches('/');
    let url = if url.contains("://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    let parsed = reqwest::Url::parse(&url).with_context(|| format!("{url} is not an address"))?;
    ensure!(
        matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some(),
        "{url} is not a web address"
    );
    Ok(url)
}

fn is_loopback(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .is_some_and(|host| matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]"))
}

impl Target<'_> {
    /// Options first, then the environment, then the saved relays. In the container of a
    /// relay its own variables are enough.
    fn resolve(&self, saved: &Saved) -> Result<Profile> {
        let given = match self.token_file {
            Some(path) => Some(
                std::fs::read_to_string(path)
                    .with_context(|| path.display().to_string())?
                    .trim()
                    .to_string(),
            ),
            None => env("RELAYCTL_TOKEN"),
        };
        if let Some(name) = self.relay {
            let profile = saved.0.get(name).with_context(|| {
                format!("no relay is saved as {name}: run `relayctl login {name} <address>`")
            })?;
            return Ok(profile.clone());
        }
        let url = self.url.map(str::to_string).or_else(|| env("RELAYCTL_URL"));
        if let Some(url) = url {
            let url = clean_url(&url)?;
            let known = || saved.0.values().find(|p| p.url == url);
            let token = given
                .or_else(|| known().map(|p| p.token.clone()))
                .context("no token: use --token-file or RELAYCTL_TOKEN")?;
            return Ok(Profile { url, token });
        }
        if let Some(token) = given.or_else(|| env("FEDI3_RELAY_ADMIN_TOKEN")) {
            let bind = env("FEDI3_RELAY_BIND").unwrap_or_default();
            let port = bind.rsplit(':').next().and_then(|p| p.parse::<u16>().ok());
            return Ok(Profile {
                url: format!("http://127.0.0.1:{}", port.unwrap_or(8787)),
                token,
            });
        }
        let mut all = saved.0.iter();
        match (all.next(), all.next()) {
            (Some((_, only)), None) => Ok(only.clone()),
            (None, _) => bail!(
                "which relay? Run `relayctl login <name> <address>` once, or run relayctl \
                 inside the container of the relay"
            ),
            _ => bail!(
                "which relay? Add --relay with one of: {}",
                saved.0.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        }
    }
}

pub struct Client {
    http: reqwest::Client,
    pub url: String,
    token: String,
}

impl Client {
    pub fn new(target: &Target<'_>) -> Result<Self> {
        Self::connect(target.resolve(&Saved::load()?)?, target.allow_http)
    }

    fn connect(profile: Profile, allow_http: bool) -> Result<Self> {
        ensure!(
            profile.url.starts_with("https://") || is_loopback(&profile.url) || allow_http,
            "{} has no encryption and the admin token could be read on the way: \
             use https, or --allow-http in a network you trust",
            profile.url
        );
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .connect_timeout(Duration::from_secs(10))
                // A redirect must not take the token elsewhere.
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("relayctl/", env!("CARGO_PKG_VERSION")))
                .build()?,
            url: profile.url,
            token: profile.token,
        })
    }

    pub async fn login(url: &str, token: String, allow_http: bool) -> Result<Profile> {
        let profile = Profile {
            url: clean_url(url)?,
            token,
        };
        Self::connect(profile.clone(), allow_http)?
            .get("settings", &[])
            .await?;
        Ok(profile)
    }

    /// The answer, and how many rows there are in all when it is only a part of them.
    pub async fn send(
        &self,
        method: Method,
        path: &[&str],
        query: &[(&str, String)],
        body: Option<Value>,
    ) -> Result<(Value, Option<u64>)> {
        let mut url = reqwest::Url::parse(&self.url)?;
        url.path_segments_mut()
            .map_err(|_| anyhow::anyhow!("{} is not a web address", self.url))?
            .pop_if_empty()
            .push("admin")
            .extend(path);
        let mut request = self.http.request(method, url).bearer_auth(&self.token);
        if !query.is_empty() {
            request = request.query(query);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let resp = request
            .send()
            .await
            .with_context(|| format!("{} does not answer", self.url))?;
        let status = resp.status();
        let total = resp
            .headers()
            .get("x-total-count")
            .and_then(|v| v.to_str().ok()?.parse().ok());
        let text = resp.text().await?;
        match status.as_u16() {
            200..=299 => Ok((
                serde_json::from_str(&text).unwrap_or(Value::String(text)),
                total,
            )),
            401 => bail!("the relay refuses the admin token"),
            429 => bail!("too many requests: wait a minute"),
            404 if text.is_empty() || text.contains('<') => {
                bail!("this relay does not know the command: it needs an update")
            }
            code => bail!("the relay answered {code}: {}", crate::output::clean(&text)),
        }
    }

    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        let path: Vec<&str> = path.split('/').collect();
        Ok(self.send(Method::GET, &path, query, None).await?.0)
    }

    /// Status, milliseconds and clock of a public page of the relay.
    pub async fn probe(&self, path: &str) -> Result<(u16, u128, Option<i64>)> {
        let started = std::time::Instant::now();
        let resp = self.http.get(format!("{}{path}", self.url)).send().await?;
        let clock = resp
            .headers()
            .get("date")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| httpdate::parse_http_date(v).ok())
            .and_then(|v| v.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|v| v.as_secs() as i64);
        Ok((resp.status().as_u16(), started.elapsed().as_millis(), clock))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(names: &[&str]) -> Saved {
        let profile = |name: &str| Profile {
            url: format!("https://{name}.example"),
            token: format!("token-{name}"),
        };
        Saved(
            names
                .iter()
                .map(|name| (name.to_string(), profile(name)))
                .collect(),
        )
    }

    const NONE: Target<'static> = Target {
        relay: None,
        url: None,
        token_file: None,
        allow_http: false,
    };

    #[test]
    fn the_relay_is_never_guessed() {
        assert_eq!(
            NONE.resolve(&saved(&["home"])).unwrap().url,
            "https://home.example"
        );
        let several = NONE.resolve(&saved(&["home", "vps"])).err().unwrap();
        assert!(several.to_string().contains("home, vps"));
        assert!(NONE.resolve(&saved(&[])).is_err());
        let vps = Target {
            relay: Some("vps"),
            ..NONE
        };
        let chosen = vps.resolve(&saved(&["home", "vps"])).unwrap();
        assert_eq!(chosen.token, "token-vps");
        let by_url = Target {
            url: Some("home.example/"),
            ..NONE
        };
        let chosen = by_url.resolve(&saved(&["home", "vps"])).unwrap();
        assert_eq!(chosen.token, "token-home");
    }

    #[test]
    fn the_token_is_not_sent_without_encryption() {
        let connect = |url: &str, allow| {
            let profile = Profile {
                url: url.into(),
                token: "t".into(),
            };
            Client::connect(profile, allow).is_ok()
        };
        assert!(connect("https://relay.example", false));
        assert!(connect("http://127.0.0.1:8787", false));
        assert!(!connect("http://relay.example", false));
        assert!(!connect("http://localhost.example", false));
        assert!(connect("http://relay.example", true));
    }
}
