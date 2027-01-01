/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::ap;
use crate::delivery::Delivery;
use crate::object_fetch::SignedFetchConfig;
use crate::social_db::SocialDb;
use anyhow::{Context, Result};
use reqwest::header::ACCEPT;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tracing::{debug, warn};

#[derive(Debug, Deserialize)]
struct ActorDoc {
    id: Option<String>,
    outbox: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OrderedCollection {
    first: Option<Value>,
    next: Option<Value>,
    #[serde(rename = "orderedItems", alias = "items")]
    ordered_items: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
struct OrderedCollectionPage {
    next: Option<Value>,
    #[serde(rename = "orderedItems", alias = "items")]
    ordered_items: Option<Vec<Value>>,
}

fn collection_link(value: &Value) -> Option<String> {
    value
        .as_str()
        .or_else(|| value.get("id").and_then(Value::as_str))
        .or_else(|| value.get("href").and_then(Value::as_str))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

pub fn start_legacy_sync_worker(
    state: ap::ApState,
    delivery: Arc<Delivery>,
    social: Arc<SocialDb>,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        // The first round recovers the posts missed while the core was down. After that
        // the instance keeps pulling what it follows, Misskey-like, even if it missed
        // inbox deliveries while offline.
        while !*shutdown.borrow() {
            let last = last_run(&social);
            let now = crate::ap::now_ms();
            if crate::power::elapsed(last, now, MIN_PAUSE) && crate::power::catch_up_allowed() {
                let in_view = crate::power::is_foreground();
                let (pages, items) = if crate::power::elapsed(last, now, LONG_ABSENCE) {
                    (10, 400)
                } else {
                    (2, 200)
                };
                let last_deep = mark(&social, LAST_DEEP_KEY);
                let depth = if crate::power::elapsed(last_deep, now, DEEP_PAUSE) {
                    Depth::AllPages
                } else {
                    Depth::UntilKnown
                };
                set_last_run(&social, now);
                // A round asks many servers and can last minutes: a stop must not wait for
                // it, or closing the app and switching account hang until the deadline.
                tokio::select! {
                    done = run_once_with_limits(&state, &delivery, &social, pages, items, depth) => {
                        match done {
                            Ok(()) if depth == Depth::AllPages && pages > 2 => {
                                set_mark(&social, LAST_DEEP_KEY, now);
                            }
                            Ok(()) => {}
                            Err(e) => warn!("legacy sync error: {e:#}"),
                        }
                    }
                    _ = shutdown.changed() => {
                        // The app was closed half way: the next opening reads the rest.
                        if in_view {
                            set_last_run(&social, last);
                        }
                        return;
                    }
                }
            }
            tokio::select! {
                _ = crate::power::sleep(300, 900, 1800) => {}
                _ = shutdown.changed() => break,
            }
        }
    })
}

/// The core restarts often on a phone: rounds closer than this find nothing new.
const MIN_PAUSE: Duration = Duration::from_secs(4 * 60);
/// After this long without a round, more pages are read.
const LONG_ABSENCE: Duration = Duration::from_secs(30 * 60);
const LAST_RUN_KEY: &str = "legacy_sync_last_run_ms";
/// Known posts are no proof that the older ones are here too, so every page is read
/// again at this pace. Doing it each time the app is opened costs a phone tens of
/// megabytes and the work of parsing them.
const DEEP_PAUSE: Duration = Duration::from_secs(6 * 60 * 60);
const LAST_DEEP_KEY: &str = "legacy_sync_last_deep_ms";

#[derive(Clone, Copy, PartialEq)]
enum Depth {
    /// Up to the limit of pages.
    AllPages,
    /// Up to the first page that brings nothing new.
    UntilKnown,
}

fn last_run(social: &SocialDb) -> i64 {
    mark(social, LAST_RUN_KEY)
}

fn mark(social: &SocialDb, key: &str) -> i64 {
    social
        .get_local_meta(key)
        .ok()
        .flatten()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn set_last_run(social: &SocialDb, at_ms: i64) {
    set_mark(social, LAST_RUN_KEY, at_ms);
}

fn set_mark(social: &SocialDb, key: &str, at_ms: i64) {
    let _ = social.set_local_meta(key, &at_ms.to_string());
}

pub async fn run_legacy_sync_now(
    state: &ap::ApState,
    max_pages: usize,
    max_items_per_actor: usize,
) -> Result<()> {
    let delivery = state.delivery.clone();
    let social = state.social.clone();
    run_once_with_limits(
        state,
        &delivery,
        &social,
        max_pages,
        max_items_per_actor,
        Depth::AllPages,
    )
    .await
}

/// Reads the latest public posts of one account from its server.
pub(crate) async fn pull_actor(state: &ap::ApState, actor_url: &str) -> Result<()> {
    poll_actor_outbox(
        state,
        &state.delivery,
        &state.social,
        actor_url,
        2,
        60,
        Depth::AllPages,
    )
    .await
}

async fn run_once_with_limits(
    state: &ap::ApState,
    delivery: &Delivery,
    social: &SocialDb,
    max_pages: usize,
    max_items_per_actor: usize,
    depth: Depth,
) -> Result<()> {
    // Pending follows are polled too: their public posts belong in the
    // federated timeline even before the follow request is accepted.
    let mut following = social.list_following_ids(5000).unwrap_or_default();
    // The accounts of a list that are not followed have nobody else to deliver
    // their posts here.
    following.extend(social.list_unfollowed_list_members().unwrap_or_default());
    if following.is_empty() {
        return Ok(());
    }

    for actor_url in following {
        // Fedi3 peers used to be skipped here because they have p2p sync and direct
        // delivery. That left a fresh follow with an empty timeline until the peer
        // posted again, so we poll every followed actor. Ingest dedupes by activity
        // id, so p2p deliveries and this poll never create duplicates.
        if let Err(e) = poll_actor_outbox(
            state,
            delivery,
            social,
            &actor_url,
            max_pages,
            max_items_per_actor,
            depth,
        )
        .await
        {
            debug!("legacy poll failed for {actor_url}: {e:#}");
        }
    }
    Ok(())
}

async fn poll_actor_outbox(
    state: &ap::ApState,
    _delivery: &Delivery,
    social: &SocialDb,
    actor_url: &str,
    max_pages: usize,
    max_items_per_actor: usize,
    depth: Depth,
) -> Result<()> {
    let actor_url = actor_url.trim();
    if actor_url.is_empty() {
        return Ok(());
    }

    // H-03: followed actors and their outbox/page URLs come from remote servers.
    crate::net_policy::check_url_allowed(actor_url).await?;
    let signer = SignedFetchConfig {
        private_key_pem: state.private_key_pem.clone(),
        key_id: format!("{}#main-key", ap::canonical_actor_url(&state.cfg)),
    };
    let signer = Some(&signer);

    let actor_doc: ActorDoc =
        fetch_legacy_json(signer, actor_url, crate::net_policy::MAX_ACTOR_DOC_BYTES).await?;

    let Some(outbox_url) = actor_doc.outbox else {
        return Ok(());
    };
    crate::net_policy::check_url_allowed(&outbox_url).await?;

    let col: OrderedCollection = fetch_legacy_json(
        signer,
        &outbox_url,
        crate::net_policy::MAX_OUTBOX_PAGE_BYTES,
    )
    .await?;

    // Collections can embed their first page, or contain items directly.
    let mut embedded_page = if col.ordered_items.is_some() {
        Some(OrderedCollectionPage {
            next: col.next,
            ordered_items: col.ordered_items,
        })
    } else {
        col.first.as_ref().and_then(|first| {
            if first.get("orderedItems").is_some() || first.get("items").is_some() {
                serde_json::from_value::<OrderedCollectionPage>(first.clone()).ok()
            } else {
                None
            }
        })
    };
    let mut next_page = if embedded_page.is_some() {
        Some(outbox_url.clone())
    } else {
        col.first.as_ref().and_then(collection_link)
    };
    let mut pages = 0usize;
    let mut ingested = 0usize;

    while let Some(page_url) = next_page.take() {
        if pages >= max_pages {
            break;
        }
        if ingested >= max_items_per_actor {
            break;
        }

        let page = if let Some(page) = embedded_page.take() {
            page
        } else {
            let page_json =
                fetch_legacy_bytes(signer, &page_url, crate::net_policy::MAX_OUTBOX_PAGE_BYTES)
                    .await?;
            serde_json::from_slice::<OrderedCollectionPage>(&page_json)?
        };
        let items = page.ordered_items.unwrap_or_default();
        next_page = page.next.as_ref().and_then(collection_link);

        if items.is_empty() {
            // A server may filter a page to zero visible posts while still
            // advertising older pages. Keep walking within the page budget.
            pages += 1;
            continue;
        }

        let mut known = false;
        let mut news = false;
        for mut activity in items.into_iter() {
            if ingested >= max_items_per_actor {
                break;
            }
            // Hubzilla lists its posts as additions to a conversation.
            if activity["type"] == "Add" && activity["object"]["type"] == "Create" {
                activity = activity["object"].take();
            }
            ap::normalize_activity(&mut activity);
            // The page is not signed: its server speaks only for this account.
            let own = ap::activity_actor(&activity).is_some_and(|actor| {
                ap::same_actor(actor, actor_url)
                    || (ap::same_origin(actor, actor_url) && actor_doc.id.as_deref() == Some(actor))
            });
            if !own {
                continue;
            }
            let dedup_id = ap::stored_activity_id(state, &activity);
            match social.mark_inbox_seen(&dedup_id) {
                Ok(true) => {}
                // A run of known posts is not proof that older pages are cached.
                Ok(false) => {
                    known = true;
                    continue;
                }
                Err(_) => continue,
            }

            news = true;
            // Best-effort: store and process as if it arrived via inbox.
            if let Err(e) = ap::process_inbox_activity(state, &activity).await {
                debug!("process pulled activity failed ({dedup_id}): {e:#}");
                // A failed write must remain eligible for the next pull.
                let _ = social.forget_inbox_seen(&dedup_id);
                continue;
            }

            // Best-effort: warm object cache if activity references a remote object URL.
            if let Some(obj_id) = activity
                .get("object")
                .and_then(|o| o.as_str())
                .map(str::trim)
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            {
                let _ = crate::ap::fetch_and_store_object(state, obj_id).await;
            }

            ingested += 1;
        }

        pages += 1;
        if depth == Depth::UntilKnown && known && !news {
            break;
        }
    }

    debug!("legacy poll ingested {ingested} items from {actor_url}");
    Ok(())
}

/// Servers in secure mode, mastodon.social among them, answer only to signed requests.
async fn fetch_legacy_bytes(
    signer: Option<&SignedFetchConfig>,
    url: &str,
    cap: usize,
) -> Result<Vec<u8>> {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        ACCEPT,
        http::HeaderValue::from_static("application/activity+json"),
    );
    let mut response = crate::net_policy::get_checked(url, headers.clone()).await?;
    if let (401 | 403, Some(signer)) = (response.status().as_u16(), signer) {
        crate::http_sig::sign_request_rsa_sha256(
            &signer.private_key_pem,
            &signer.key_id,
            &http::Method::GET,
            &url.parse()?,
            &mut headers,
            &[],
            &["(request-target)", "host", "date"],
        )?;
        response = crate::net_policy::get_checked(url, headers).await?;
    }
    crate::net_policy::read_capped(response.error_for_status()?, cap).await
}

async fn fetch_legacy_json<T: serde::de::DeserializeOwned>(
    signer: Option<&SignedFetchConfig>,
    url: &str,
    cap: usize,
) -> Result<T> {
    serde_json::from_slice(&fetch_legacy_bytes(signer, url, cap).await?)
        .context("invalid legacy JSON")
}

#[cfg(test)]
mod bounded_fetch_tests {
    use super::*;
    #[tokio::test]
    async fn actor_collection_and_page_fetches_are_capped_before_parsing() {
        // The escape hatch is process-wide: hold the shared lock so the
        // net_policy tests cannot flip it while this fetch is in flight.
        let _guard = crate::net_policy::ENV_LOCK.lock().await;
        std::env::set_var("FEDI3_ALLOW_PRIVATE_ACTOR_FETCH", "true");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/large", listener.local_addr().unwrap());
        let app =
            axum::Router::new().route("/large", axum::routing::get(|| async { vec![b' '; 4096] }));
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        assert!(fetch_legacy_json::<ActorDoc>(None, &url, 1024)
            .await
            .err()
            .unwrap()
            .to_string()
            .contains("too large"));
        assert!(fetch_legacy_json::<OrderedCollection>(None, &url, 1024)
            .await
            .is_err());
        assert!(fetch_legacy_bytes(None, &url, 1024).await.is_err());
        server.abort();
        std::env::remove_var("FEDI3_ALLOW_PRIVATE_ACTOR_FETCH");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_pages_accept_embedded_items_and_link_objects() {
        let collection: OrderedCollection = serde_json::from_value(serde_json::json!({
            "first": {"type": "CollectionPage", "items": [{"type": "Create"}],
                      "next": {"href": "https://remote.test/page2"}}
        }))
        .unwrap();
        let page: OrderedCollectionPage =
            serde_json::from_value(collection.first.unwrap()).unwrap();
        assert_eq!(page.ordered_items.unwrap().len(), 1);
        assert_eq!(
            collection_link(&page.next.unwrap()).as_deref(),
            Some("https://remote.test/page2")
        );
        assert_eq!(
            collection_link(&serde_json::json!("https://remote.test/page1")).as_deref(),
            Some("https://remote.test/page1")
        );
    }
}
