/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! HTTP signatures of ActivityPub and of the relays.
use super::*;
use fedi3_protocol::message_signature::{self, MessageSignature, SignedRequest};

#[derive(Debug)]
pub(super) struct SignatureParams {
    pub(super) key_id: String,
    pub(super) algorithm: Option<String>,
    pub(super) headers: Vec<String>,
    pub(super) signature: Vec<u8>,
}

/// Parse a `Signature` header with quoted-string support and case-insensitive
/// parameter names. Splitting on commas broke quoted values and `keyId=` was
/// case-sensitive before (H-15).
pub(super) fn parse_signature_header(value: &str) -> Result<SignatureParams> {
    let mut key_id: Option<String> = None;
    let mut algorithm: Option<String> = None;
    let mut headers_raw: Option<String> = None;
    let mut signature_b64: Option<String> = None;
    let bytes = value.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            anyhow::bail!("malformed Signature parameter");
        }
        let key = value[key_start..i].trim().to_ascii_lowercase();
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut out = String::new();
            let mut closed = false;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => {
                        i += 1;
                        if i < bytes.len() {
                            out.push(bytes[i] as char);
                            i += 1;
                        }
                    }
                    b'"' => {
                        i += 1;
                        closed = true;
                        break;
                    }
                    b => {
                        out.push(b as char);
                        i += 1;
                    }
                }
            }
            if !closed {
                anyhow::bail!("unterminated quoted string in Signature header");
            }
            out
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            value[start..i].trim().to_string()
        };
        match key.as_str() {
            "keyid" => key_id = Some(val),
            "algorithm" => algorithm = Some(val.to_ascii_lowercase()),
            "headers" => headers_raw = Some(val),
            "signature" => signature_b64 = Some(val),
            _ => {}
        }
    }

    let key_id = key_id
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Signature missing keyId"))?;
    let headers_raw = headers_raw.ok_or_else(|| anyhow::anyhow!("Signature missing headers"))?;
    let headers: Vec<String> = headers_raw
        .split_whitespace()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if headers.is_empty() {
        anyhow::bail!("Signature headers empty");
    }
    let signature_b64 =
        signature_b64.ok_or_else(|| anyhow::anyhow!("Signature missing signature"))?;
    let signature = B64.decode(signature_b64.trim().as_bytes())?;
    if signature.is_empty() {
        anyhow::bail!("Signature empty");
    }
    Ok(SignatureParams {
        key_id,
        algorithm,
        headers,
        signature,
    })
}

/// Minimum signed-header set. Without these an attacker can rewrite the body,
/// the path or the Date while the signature still verifies (H-01 / H-15).
pub(super) fn require_signed_headers(params: &SignatureParams, has_body: bool) -> Result<()> {
    let mut required = vec!["(request-target)", "host", "date"];
    if has_body {
        required.push("digest");
    }
    for name in required {
        if !params.headers.iter().any(|h| h == name) {
            anyhow::bail!("signed headers missing {name}");
        }
    }
    Ok(())
}

pub(super) fn build_signing_string(
    method: &Method,
    uri: &http::Uri,
    headers: &HeaderMap,
    signed_headers: &[String],
) -> Result<String> {
    let mut out = String::new();
    for (i, name) in signed_headers.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if name == "(request-target)" {
            let path = uri.path();
            let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
            out.push_str("(request-target): ");
            out.push_str(&method.as_str().to_ascii_lowercase());
            out.push(' ');
            out.push_str(path);
            out.push_str(&query);
            continue;
        }
        let header_name = HeaderName::from_bytes(name.as_bytes())?;
        let value = headers
            .get(&header_name)
            .ok_or_else(|| anyhow::anyhow!("missing signed header: {name}"))?
            .to_str()?;
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value.trim());
    }
    Ok(out)
}

/// Verify a `Digest` header. For requests with a body the digest is mandatory
/// and SHA-256 is the only accepted algorithm (H-01 / B4).
pub(super) fn verify_digest_header(
    headers: &HeaderMap,
    body: Option<&[u8]>,
    required: bool,
) -> Result<()> {
    let digest = headers
        .get("Digest")
        .or_else(|| headers.get("digest"))
        .and_then(|v| v.to_str().ok());
    match (body, digest) {
        (Some(body), Some(raw)) => {
            let mut sha256: Option<&str> = None;
            for part in raw.split(',') {
                if let Some((alg, val)) = part.split_once('=') {
                    if alg.trim().eq_ignore_ascii_case("SHA-256") {
                        sha256 = Some(val.trim());
                    }
                }
            }
            let Some(value) = sha256 else {
                anyhow::bail!("unsupported Digest algorithm (SHA-256 required)");
            };
            let expected = B64.decode(value.as_bytes()).unwrap_or_default();
            let actual = Sha256::digest(body);
            if !ct_eq_bytes(&expected, &actual) {
                anyhow::bail!("Digest mismatch");
            }
        }
        (Some(_), None) if required => anyhow::bail!("missing Digest"),
        _ => {}
    }
    Ok(())
}

pub(super) fn verify_signature_rsa_sha256(
    public_key_pem: &str,
    signing_string: &str,
    signature: &[u8],
) -> bool {
    fedi3_protocol::crypto::rsa_verify_sha256(public_key_pem, signing_string.as_bytes(), signature)
        .is_ok()
}

/// Carries the ML-DSA-65 signature of a relay on the signing string of `Signature`.
pub(super) const PQ_SIGNATURE_HEADER: &str = "X-Fedi3-PQ-Signature";

/// Ed25519 verification for modern ActivityPub implementations and for the
/// relay's own signed move-notice fan-out. Accepts an SPKI PEM or a raw
/// base64-encoded 32-byte public key (the format used by relay telemetry).
pub(super) fn verify_signature_ed25519(
    key_material: &str,
    signing_string: &str,
    signature: &[u8],
) -> bool {
    let key_material = key_material.trim();
    if key_material.is_empty() {
        return false;
    }
    let Ok(sig) = ed25519_dalek::Signature::from_slice(signature) else {
        return false;
    };
    if key_material.contains("BEGIN") {
        use ed25519_dalek::pkcs8::DecodePublicKey as _;
        let Ok(vk) = ed25519_dalek::VerifyingKey::from_public_key_pem(key_material) else {
            return false;
        };
        return vk.verify(signing_string.as_bytes(), &sig).is_ok();
    }
    let Ok(bytes) = B64.decode(key_material.as_bytes()) else {
        return false;
    };
    if bytes.len() != 32 {
        return false;
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(&arr) else {
        return false;
    };
    vk.verify(signing_string.as_bytes(), &sig).is_ok()
}

pub(super) fn verify_signature_with_algorithm(
    key_material: &str,
    signing_string: &str,
    signature: &[u8],
    algorithm: Option<&str>,
) -> bool {
    match algorithm.unwrap_or("rsa-sha256") {
        "ed25519" => verify_signature_ed25519(key_material, signing_string, signature),
        // hs2019 does not pin the algorithm; accept either RSA or Ed25519.
        "hs2019" | "rsa-sha256" => {
            verify_signature_rsa_sha256(key_material, signing_string, signature)
                || verify_signature_ed25519(key_material, signing_string, signature)
        }
        _ => {
            verify_signature_rsa_sha256(key_material, signing_string, signature)
                || verify_signature_ed25519(key_material, signing_string, signature)
        }
    }
}

pub(super) fn extract_public_key_pem_from_actor_json(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let pk = v.get("publicKey")?;
    let pem = pk
        .get("publicKeyPem")
        .or_else(|| pk.get("publicKeyBase64"))
        .and_then(|v| v.as_str())?;
    let pem = pem.trim();
    if pem.is_empty() {
        None
    } else {
        Some(pem.to_string())
    }
}

pub(super) fn extract_peer_id_from_actor_json(actor_json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(actor_json).ok()?;
    let endpoints = v.get("endpoints")?;
    let pid = endpoints.get("fedi3PeerId")?.as_str()?;
    let pid = pid.trim();
    if pid.is_empty() {
        None
    } else {
        Some(pid.to_string())
    }
}

pub(super) fn actor_from_key_id(key_id: &str) -> Option<String> {
    let k = key_id.trim();
    if k.is_empty() {
        return None;
    }
    // Typical ActivityPub `keyId` is `https://host/users/alice#main-key`.
    let actor = k.split('#').next().unwrap_or("").trim();
    if actor.starts_with("http://") || actor.starts_with("https://") {
        Some(actor.to_string())
    } else {
        None
    }
}

/// Origin (`scheme://authority`) of a keyId, used to look up a relay's pinned
/// Ed25519 key in the registry.
pub(super) fn relay_origin_from_key_id(key_id: &str) -> Option<String> {
    let k = key_id.split('#').next().unwrap_or("").trim();
    let uri: http::Uri = k.parse().ok()?;
    let scheme = uri.scheme_str()?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = uri.authority()?.as_str();
    Some(format!("{scheme}://{authority}"))
}

pub(super) async fn verify_actor_signature_for_request(
    state: &AppState,
    method: &Method,
    uri: &http::Uri,
    headers: &HeaderMap,
    body: Option<&[u8]>,
) -> Result<(String, Arc<str>)> {
    let sig = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if sig.trim().is_empty() {
        anyhow::bail!("missing Signature");
    }
    if let Some(read) = read_message_signature(state, method, uri, headers, body)? {
        return check_signer(state, &read.key_id, &read.base, &read.signature, None).await;
    }
    let params = parse_signature_header(sig)?;
    require_signed_headers(&params, body.is_some())?;

    // Date skew (5 minutes).
    let date = headers
        .get("Date")
        .or_else(|| headers.get("date"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if date.is_empty() {
        anyhow::bail!("missing Date");
    }
    let ts = parse_http_date(date)?;
    let now = std::time::SystemTime::now();
    let diff = if now > ts {
        now.duration_since(ts).unwrap_or_default()
    } else {
        ts.duration_since(now).unwrap_or_default()
    };
    if diff > Duration::from_secs(300) {
        anyhow::bail!("Date skew too large");
    }

    // POST bodies must carry a valid Digest (H-01).
    verify_digest_header(headers, body, body.is_some())?;

    let signing_string = build_signing_string(method, uri, headers, &params.headers)?;

    check_signer(
        state,
        &params.key_id,
        &signing_string,
        &params.signature,
        params.algorithm.as_deref(),
    )
    .await
}

/// The signature of a request signed as RFC 9421 says, checked in all but its key.
fn read_message_signature(
    state: &AppState,
    method: &Method,
    uri: &http::Uri,
    headers: &HeaderMap,
    body: Option<&[u8]>,
) -> Result<Option<MessageSignature>> {
    let header = |name: &str| {
        let values = headers.get_all(name).iter().map(|v| v.to_str());
        let values = values.collect::<Result<Vec<_>, _>>().ok()?;
        (!values.is_empty()).then(|| values.join(", "))
    };
    if !message_signature::is_present(&header) {
        return Ok(None);
    }
    if let Some(body) = body {
        message_signature::check_content_digest(header("content-digest").as_deref(), body)?;
    }
    let base = relay_self_base(&state.cfg);
    let request = SignedRequest {
        method: method.as_str(),
        scheme: base.split_once("://").map_or("https", |(scheme, _)| scheme),
        target: uri.path_and_query().map_or("/", |target| target.as_str()),
        header: &header,
    };
    let read = MessageSignature::read(&request, body.is_some())?;
    read.check_age(Duration::from_secs(300))?;
    Ok(Some(read))
}

/// Verifies `signature` with the key of the actor that `key_id` names.
async fn check_signer(
    state: &AppState,
    key_id: &str,
    signing_string: &str,
    signature: &[u8],
    algorithm: Option<&str>,
) -> Result<(String, Arc<str>)> {
    let actor =
        actor_from_key_id(key_id).ok_or_else(|| anyhow::anyhow!("invalid keyId {:?}", key_id))?;
    let actor_json = signer_document(state, &actor, |doc| {
        let pem = extract_public_key_pem_from_actor_json(doc)
            .ok_or_else(|| anyhow::anyhow!("actor missing publicKeyPem"))?;
        Ok(verify_signature_with_algorithm(
            &pem,
            signing_string,
            signature,
            algorithm,
        ))
    })
    .await?
    .ok_or_else(|| anyhow::anyhow!("signature invalid"))?;
    Ok((actor, actor_json))
}

/// Sign an outgoing request with the relay's Ed25519 key and return the
/// headers needed by the receiver (Signature, Date, Digest, Host).
pub(super) async fn signed_relay_headers(
    state: &AppState,
    method: &str,
    path_and_query: &str,
    host: &str,
    body: &[u8],
) -> Result<Vec<(String, String)>> {
    let (_, sk_b64) = {
        let db = state.db.clone();
        db.load_or_create_signing_keypair_b64().await?
    };
    let date = httpdate::fmt_http_date(std::time::SystemTime::now());
    let digest = format!("SHA-256={}", B64.encode(Sha256::digest(body)));
    let signing_string = format!(
        "(request-target): {} {}\nhost: {}\ndate: {}\ndigest: {}",
        method.to_ascii_lowercase(),
        path_and_query,
        host,
        date,
        digest
    );
    let sk_bytes = B64.decode(sk_b64.as_bytes())?;
    if sk_bytes.len() != 32 {
        anyhow::bail!("bad relay signing key length");
    }
    let mut sk = [0u8; 32];
    sk.copy_from_slice(&sk_bytes);
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&sk);
    let signature: ed25519_dalek::Signature = signing_key.sign(signing_string.as_bytes());

    let public_url = state
        .cfg
        .public_url
        .clone()
        .ok_or_else(|| anyhow::anyhow!("FEDI3_RELAY_PUBLIC_URL required for signed fan-out"))?;
    let key_id = format!(
        "{}/_fedi3/relay/move_notice",
        public_url.trim_end_matches('/')
    );
    let signature_header = format!(
        "keyId=\"{}\",algorithm=\"ed25519\",headers=\"(request-target) host date digest\",signature=\"{}\"",
        key_id,
        B64.encode(signature.to_bytes())
    );
    // The same signing string, signed with the post-quantum key of the relay.
    let pq_signature =
        relay_pq::RelayPqKey::of_secret_b64(&sk_b64)?.sign_b64(signing_string.as_bytes())?;
    Ok(vec![
        (PQ_SIGNATURE_HEADER.to_string(), pq_signature),
        ("Signature".to_string(), signature_header),
        ("Date".to_string(), date),
        ("Digest".to_string(), digest),
        ("Host".to_string(), host.to_string()),
    ])
}
