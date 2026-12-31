/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reading of HTTP Message Signatures (RFC 9421) with the `Content-Digest` of RFC 9530.
//!
//! Loops signs only this way, and Mastodon from 4.7 tries it when the older scheme is
//! refused. This rebuilds what the sender signed; the caller finds the key and verifies.
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A request as its sender saw it.
pub struct SignedRequest<'a> {
    pub method: &'a str,
    pub scheme: &'a str,
    /// Path and query.
    pub target: &'a str,
    /// Value of a header by lower-case name, several values joined by `, `.
    pub header: &'a dyn Fn(&str) -> Option<String>,
}

/// What the key named by `key_id` must have signed, with RSASSA-PKCS1-v1_5 and SHA-256.
#[derive(Debug)]
pub struct MessageSignature {
    pub key_id: String,
    pub base: String,
    pub signature: Vec<u8>,
    created: i64,
    expires: Option<i64>,
}

/// Whether the request is signed as RFC 9421 says. A `Signature` header alone belongs to
/// the older scheme, and wins when a request carries both.
pub fn is_present(header: &dyn Fn(&str) -> Option<String>) -> bool {
    header("signature-input").is_some()
        && !header("signature").is_some_and(|v| v.to_ascii_lowercase().contains("keyid="))
}

impl MessageSignature {
    /// Reads the signature and checks that it covers the method, the address and, with
    /// `has_body`, the digest of the body.
    pub fn read(request: &SignedRequest, has_body: bool) -> Result<Self> {
        let input = (request.header)("signature-input").context("missing Signature-Input")?;
        let signatures = (request.header)("signature").context("missing Signature")?;
        let mut signatures = split_outside_quotes(&signatures, ',')
            .into_iter()
            .filter_map(|member| member.split_once('='))
            .map(|(label, value)| (label.trim(), value.trim()));

        let inputs = split_outside_quotes(&input, ',');
        ensure!(inputs.len() == 1, "only one signature is supported");
        let (label, params) = inputs[0]
            .split_once('=')
            .context("malformed Signature-Input")?;
        let (label, params) = (label.trim(), params.trim());
        let signature = signatures
            .find(|(name, _)| *name == label)
            .context("no signature for the signed input")?
            .1;
        let signature = B64.decode(byte_sequence(signature).context("malformed Signature")?)?;

        let (covered, rest) = params
            .strip_prefix('(')
            .and_then(|v| v.split_once(')'))
            .context("malformed list of signed components")?;
        let mut names = Vec::new();
        for item in covered.split_ascii_whitespace() {
            // A component with parameters asks for a treatment that is not implemented.
            let name = quoted(item).context("unsupported signed component")?;
            ensure!(!names.contains(&name), "component signed twice");
            names.push(name);
        }

        let (mut key_id, mut created, mut expires) = (None, None, None);
        for param in split_outside_quotes(rest, ';') {
            let Some((name, value)) = param.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match name.trim() {
                "keyid" => key_id = quoted(value),
                "created" => created = Some(value.parse().context("created")?),
                "expires" => expires = Some(value.parse().context("expires")?),
                "alg" if quoted(value).as_deref() != Some("rsa-v1_5-sha256") => {
                    bail!("unsupported signature algorithm {value}")
                }
                _ => {}
            }
        }

        let covers = |name: &str| names.iter().any(|n| n == name);
        ensure!(covers("@method"), "signature does not cover the method");
        ensure!(
            covers("@target-uri")
                || ((covers("@authority") || covers("host"))
                    && (covers("@request-target") || (covers("@path") && covers("@query")))),
            "signature does not cover the address"
        );
        ensure!(
            !has_body || covers("content-digest"),
            "signature does not cover the body"
        );

        let mut base = String::new();
        for name in &names {
            let value = component(request, name)?;
            base.push_str(&format!("\"{name}\": {value}\n"));
        }
        base.push_str(&format!("\"@signature-params\": {params}"));
        Ok(Self {
            key_id: key_id.context("signature without keyid")?,
            base,
            signature,
            created: created.context("signature without created")?,
            expires,
        })
    }

    /// The signature was made at most `max_skew` ago, or by a clock that far ahead.
    pub fn check_age(&self, max_skew: Duration) -> Result<()> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let now = i64::try_from(now).unwrap_or(i64::MAX);
        let skew = now.abs_diff(self.created);
        ensure!(skew <= max_skew.as_secs(), "created {skew}s away");
        if let Some(expires) = self.expires {
            let late = now.saturating_sub(expires);
            ensure!(
                late <= i64::try_from(max_skew.as_secs()).unwrap_or(i64::MAX),
                "expired {late}s ago"
            );
        }
        Ok(())
    }
}

/// Checks a `Content-Digest` against the body.
pub fn check_content_digest(value: Option<&str>, body: &[u8]) -> Result<()> {
    let value = value.context("missing Content-Digest header")?;
    let digest = value
        .split(',')
        .filter_map(|member| member.split_once('='))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("sha-256"))
        .context("Content-Digest has no sha-256 entry")?
        .1;
    let expected = B64.decode(byte_sequence(digest.trim()).context("malformed Content-Digest")?)?;
    ensure!(
        expected.as_slice() == Sha256::digest(body).as_slice(),
        "digest mismatch"
    );
    Ok(())
}

fn component(request: &SignedRequest, name: &str) -> Result<String> {
    let authority = || {
        (request.header)("host")
            .map(|host| host.trim().to_ascii_lowercase())
            .context("missing Host")
    };
    let (path, query) = match request.target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (request.target, ""),
    };
    Ok(match name {
        "@method" => request.method.to_string(),
        "@target-uri" => format!("{}://{}{}", request.scheme, authority()?, request.target),
        "@authority" => authority()?,
        "@scheme" => request.scheme.to_string(),
        "@request-target" => request.target.to_string(),
        "@path" => path.to_string(),
        "@query" => format!("?{query}"),
        name if name.starts_with('@') => bail!("unsupported signed component {name}"),
        name => (request.header)(name)
            .with_context(|| format!("missing signed header: {name}"))?
            .trim()
            .to_string(),
    })
}

/// The text of a quoted string, which must be all of `value`.
fn quoted(value: &str) -> Option<String> {
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// The base64 of `:base64:`.
fn byte_sequence(value: &str) -> Option<&str> {
    value.strip_prefix(':')?.split_once(':').map(|(b64, _)| b64)
}

fn split_outside_quotes(value: &str, separator: char) -> Vec<&str> {
    let (mut out, mut from) = (Vec::new(), 0);
    let (mut in_quotes, mut escaped) = (false, false);
    for (at, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            c if c == separator && !in_quotes => {
                out.push(&value[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    out.push(&value[from..]);
    out.retain(|part| !part.trim().is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = r#"sig1=("@method" "@target-uri" "content-digest");created=1700000000;keyid="https://far.example/users/a,b#main-key""#;

    fn read(input: &str, has_body: bool) -> Result<MessageSignature> {
        let header = |name: &str| {
            Some(match name {
                "signature-input" => input.to_string(),
                "signature" => "sig1=:c2lnbmVk:".to_string(),
                "host" => "Home.example".to_string(),
                "content-digest" => "sha-256=:AAAA:".to_string(),
                _ => return None,
            })
        };
        assert!(is_present(&header));
        let request = SignedRequest {
            method: "POST",
            scheme: "https",
            target: "/users/alice/inbox?x=1",
            header: &header,
        };
        MessageSignature::read(&request, has_body)
    }

    #[test]
    fn the_signed_text_is_rebuilt() {
        let read = read(INPUT, true).unwrap();
        assert_eq!(read.key_id, "https://far.example/users/a,b#main-key");
        assert_eq!(read.signature, b"signed");
        assert_eq!(
            read.base,
            "\"@method\": POST\n\
             \"@target-uri\": https://home.example/users/alice/inbox?x=1\n\
             \"content-digest\": sha-256=:AAAA:\n\
             \"@signature-params\": (\"@method\" \"@target-uri\" \"content-digest\");created=1700000000;keyid=\"https://far.example/users/a,b#main-key\""
        );
        assert!(read.check_age(Duration::from_secs(300)).is_err());
    }

    #[test]
    fn a_signature_that_leaves_something_out_is_refused() {
        for (without, with) in [
            ("\"@method\" ", ""),
            ("\"@target-uri\"", "\"@authority\""),
            (" \"content-digest\"", ""),
            ("created=1700000000;", ""),
            ("\"content-digest\"", "\"content-digest\";req"),
            ("created=", "alg=\"hmac-sha256\";created="),
            ("\"@method\"", "\"@method\" \"@status\""),
        ] {
            assert!(read(&INPUT.replace(without, with), true).is_err(), "{with}");
        }
        assert!(read(&INPUT.replace(" \"content-digest\"", ""), false).is_ok());
    }

    #[test]
    fn the_digest_is_the_one_of_the_body() {
        let value = format!(
            "sha-512=:AAAA:, sha-256=:{}:",
            B64.encode(Sha256::digest(b"x"))
        );
        assert!(check_content_digest(Some(&value), b"x").is_ok());
        assert!(check_content_digest(Some(&value), b"y").is_err());
        assert!(check_content_digest(Some("sha-512=:AAAA:"), b"x").is_err());
        assert!(check_content_digest(None, b"x").is_err());
    }
}
