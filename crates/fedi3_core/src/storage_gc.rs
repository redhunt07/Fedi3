/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::social_db::{Authors, ByteLimit, SocialDb};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use tokio::sync::watch;
use tracing::{info, warn};

/// The posts of the Fedi3 accounts are few and read from the relays: a week of them would
/// leave out who writes now and then.
pub const GLOBAL_FEED_TTL_DAYS: u32 = 90;

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct StorageConfig {
    pub gc_interval_secs: Option<u64>,

    pub inbox_max_items: Option<u32>,
    pub inbox_seen_ttl_days: Option<u32>,

    pub global_feed_max_items: Option<u32>,
    pub global_feed_ttl_days: Option<u32>,
    pub global_feed_prune_batch: Option<u32>,

    pub federated_feed_max_items: Option<u32>,
    pub federated_feed_ttl_days: Option<u32>,
    pub federated_feed_prune_batch: Option<u32>,

    /// When true, keep long-lived cache entries only for followed Fedi3 actors
    /// with accepted follows; all other entries use the shorter TTL.
    pub cache_only_followed_fedi3: Option<bool>,
    pub followed_fedi3_object_ttl_days: Option<u32>,
    pub other_object_ttl_days: Option<u32>,
    pub object_prune_batch: Option<u32>,
    pub followed_fedi3_max_objects_per_actor: Option<u32>,
    pub other_max_objects_per_actor: Option<u32>,
    pub max_objects_per_actor_batch: Option<u32>,
    pub followed_fedi3_max_object_bytes_per_actor: Option<u64>,
    pub other_max_object_bytes_per_actor: Option<u64>,
    pub max_object_bytes_actors_per_run: Option<u32>,
    pub max_object_bytes_deletes_per_actor: Option<u32>,

    /// Maximum size of what the `media/` directory keeps of other people. The files of
    /// this account are not cache: they do not count and are never deleted.
    pub media_max_local_cache_bytes: Option<u64>,
    pub followed_fedi3_max_media_items_per_actor: Option<u32>,
    pub other_max_media_items_per_actor: Option<u32>,
    pub max_media_items_per_actor_batch: Option<u32>,
    pub followed_fedi3_max_media_bytes_per_actor: Option<u64>,
    pub other_max_media_bytes_per_actor: Option<u64>,
    pub max_media_bytes_actors_per_run: Option<u32>,
    pub max_media_bytes_deletes_per_actor: Option<u32>,

    /// Retention for delivered/dead delivery jobs (days), pruned by the GC.
    pub delivered_jobs_retention_days: Option<u32>,
    pub dead_jobs_retention_days: Option<u32>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            gc_interval_secs: Some(300),
            inbox_max_items: Some(2000),
            inbox_seen_ttl_days: Some(30),
            global_feed_max_items: Some(5000),
            global_feed_ttl_days: Some(GLOBAL_FEED_TTL_DAYS),
            global_feed_prune_batch: Some(1000),
            federated_feed_max_items: Some(5000),
            federated_feed_ttl_days: Some(14),
            federated_feed_prune_batch: Some(1000),
            cache_only_followed_fedi3: Some(true),
            followed_fedi3_object_ttl_days: Some(90),
            other_object_ttl_days: Some(3),
            object_prune_batch: Some(1000),
            media_max_local_cache_bytes: Some(2 * 1024 * 1024 * 1024),
            followed_fedi3_max_objects_per_actor: Some(2000),
            other_max_objects_per_actor: Some(200),
            max_objects_per_actor_batch: Some(2000),
            followed_fedi3_max_media_items_per_actor: Some(500),
            other_max_media_items_per_actor: Some(50),
            max_media_items_per_actor_batch: Some(500),
            followed_fedi3_max_object_bytes_per_actor: Some(50 * 1024 * 1024),
            other_max_object_bytes_per_actor: Some(5 * 1024 * 1024),
            max_object_bytes_actors_per_run: Some(25),
            max_object_bytes_deletes_per_actor: Some(500),
            followed_fedi3_max_media_bytes_per_actor: Some(2 * 1024 * 1024 * 1024),
            other_max_media_bytes_per_actor: Some(200 * 1024 * 1024),
            max_media_bytes_actors_per_run: Some(25),
            max_media_bytes_deletes_per_actor: Some(200),
            delivered_jobs_retention_days: Some(7),
            dead_jobs_retention_days: Some(30),
        }
    }
}

pub fn start_storage_gc_worker(
    cfg: StorageConfig,
    social: std::sync::Arc<SocialDb>,
    queue: std::sync::Arc<crate::delivery_queue::DeliveryQueue>,
    data_dir: PathBuf,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let interval = cfg.gc_interval_secs.unwrap_or(300).max(30);
        let background = interval.saturating_mul(3);
        let doze = interval.saturating_mul(6);
        loop {
            tokio::select! {
                _ = crate::power::sleep(interval, background, doze) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() { break; }
                    continue;
                }
            }

            if *shutdown.borrow() {
                break;
            }

            if let Err(e) = run_once(&cfg, &social, &queue, &data_dir).await {
                warn!("storage gc error: {e:#}");
            }
        }
    })
}

async fn run_once(
    cfg: &StorageConfig,
    social: &SocialDb,
    queue: &crate::delivery_queue::DeliveryQueue,
    data_dir: &Path,
) -> Result<()> {
    // H-40: delivery jobs are otherwise never deleted.
    let pruned = queue
        .prune_delivery_jobs(
            days_ms(cfg.delivered_jobs_retention_days.unwrap_or(7).max(1)),
            days_ms(cfg.dead_jobs_retention_days.unwrap_or(30).max(1)),
        )
        .await?;
    log_pruned("delivery_jobs", pruned);

    if let Some(max) = cfg.inbox_max_items {
        prune(social, "inbox_items", move |s| s.prune_inbox_items(max)).await?;
    }
    if let Some(days) = cfg.inbox_seen_ttl_days {
        let cutoff = days_ago(days);
        prune(social, "inbox_seen", move |s| {
            s.prune_inbox_seen_before(cutoff)
        })
        .await?;
    }

    // Always prune persistent anti-abuse windows and audit logs to avoid unbounded growth.
    let cutoff = days_ago(3);
    prune(social, "inbox_quota", move |s| {
        s.prune_inbox_quota_before(cutoff)
    })
    .await?;
    let cutoff = days_ago(30);
    prune(social, "audit_events", move |s| {
        s.prune_audit_events_before(cutoff)
    })
    .await?;
    let cutoff = now_ms().saturating_sub(crate::ap::views::AFTER_EXPIRY_MS);
    prune(social, "object_views", move |s| s.prune_views(cutoff)).await?;
    let cutoff = days_ago(1);
    prune(social, "chat_call_signals", move |s| {
        s.prune_chat_call_signals_before(cutoff)
    })
    .await?;

    if let Some(max) = cfg.global_feed_max_items {
        prune(social, "global_feed max", move |s| {
            s.prune_global_feed_to_max(max)
        })
        .await?;
    }
    if let Some(days) = cfg.global_feed_ttl_days {
        let cutoff = days_ago(days);
        let batch = cfg.global_feed_prune_batch.unwrap_or(1000).max(100);
        prune_batches(social, "global_feed ttl", batch, move |s| {
            s.prune_global_feed_before(cutoff, batch)
        })
        .await?;
    }
    if let Some(max) = cfg.federated_feed_max_items {
        prune(social, "federated_feed max", move |s| {
            s.prune_federated_feed_to_max(max)
        })
        .await?;
    }
    if let Some(days) = cfg.federated_feed_ttl_days {
        let cutoff = days_ago(days);
        let batch = cfg.federated_feed_prune_batch.unwrap_or(1000).max(100);
        prune_batches(social, "federated_feed ttl", batch, move |s| {
            s.prune_federated_feed_before(cutoff, batch)
        })
        .await?;
    }

    prune_objects(cfg, social).await?;
    prune_media(cfg, social, &data_dir.join("media")).await
}

async fn prune_objects(cfg: &StorageConfig, social: &SocialDb) -> Result<()> {
    let batch = cfg.object_prune_batch.unwrap_or(1000).max(100);
    if !cfg.cache_only_followed_fedi3.unwrap_or(false) {
        if let Some(days) = cfg.followed_fedi3_object_ttl_days {
            let cutoff = days_ago(days);
            prune_batches(social, "objects", batch, move |s| {
                s.prune_objects_before(None, cutoff, batch)
            })
            .await?;
        }
        return Ok(());
    }

    // Per-actor quotas first (to cap growth deterministically).
    for (authors, max_bytes) in [
        (Authors::Others, cfg.other_max_object_bytes_per_actor),
        (
            Authors::FollowedFedi3,
            cfg.followed_fedi3_max_object_bytes_per_actor,
        ),
    ] {
        let Some(max_bytes) = max_bytes else { continue };
        let limit = ByteLimit {
            max_bytes,
            max_actors: cfg.max_object_bytes_actors_per_run.unwrap_or(25),
            max_deletes: cfg
                .max_object_bytes_deletes_per_actor
                .unwrap_or(500)
                .max(10),
        };
        prune(
            social,
            &format!("objects per-actor bytes ({authors:?})"),
            move |s| s.prune_object_bytes_per_actor(authors, limit),
        )
        .await?;
    }

    let actor_batch = cfg.max_objects_per_actor_batch.unwrap_or(2000).max(100);
    for (authors, max) in [
        (Authors::Others, cfg.other_max_objects_per_actor),
        (
            Authors::FollowedFedi3,
            cfg.followed_fedi3_max_objects_per_actor,
        ),
    ] {
        let Some(max) = max else { continue };
        prune_batches(
            social,
            &format!("objects per-actor ({authors:?})"),
            actor_batch,
            move |s| s.prune_objects_per_actor(authors, max, actor_batch),
        )
        .await?;
    }

    for (authors, days) in [
        (Authors::Others, cfg.other_object_ttl_days),
        (Authors::FollowedFedi3, cfg.followed_fedi3_object_ttl_days),
    ] {
        let Some(days) = days else { continue };
        let cutoff = days_ago(days);
        prune_batches(social, &format!("objects ({authors:?})"), batch, move |s| {
            s.prune_objects_before(Some(authors), cutoff, batch)
        })
        .await?;
    }
    Ok(())
}

/// Per-actor media quotas (database and files), then the size of the whole directory.
/// M-19: they apply regardless of `cache_only_followed_fedi3`.
async fn prune_media(cfg: &StorageConfig, social: &SocialDb, dir: &Path) -> Result<()> {
    for (authors, max_bytes) in [
        (Authors::Others, cfg.other_max_media_bytes_per_actor),
        (
            Authors::FollowedFedi3,
            cfg.followed_fedi3_max_media_bytes_per_actor,
        ),
    ] {
        let Some(max_bytes) = max_bytes else { continue };
        let limit = ByteLimit {
            max_bytes,
            max_actors: cfg.max_media_bytes_actors_per_run.unwrap_or(25),
            max_deletes: cfg.max_media_bytes_deletes_per_actor.unwrap_or(200).max(10),
        };
        let names = blocking(social, move |s| {
            s.prune_media_bytes_per_actor(authors, limit)
        })
        .await?;
        delete_local_media_files(dir, &names);
        log_pruned(
            &format!("media per-actor bytes ({authors:?})"),
            names.len() as u64,
        );
    }

    let batch = cfg.max_media_items_per_actor_batch.unwrap_or(500).max(50);
    for (authors, max) in [
        (Authors::Others, cfg.other_max_media_items_per_actor),
        (
            Authors::FollowedFedi3,
            cfg.followed_fedi3_max_media_items_per_actor,
        ),
    ] {
        let Some(max) = max else { continue };
        loop {
            let names = blocking(social, move |s| {
                s.prune_media_per_actor(authors, max, batch)
            })
            .await?;
            delete_local_media_files(dir, &names);
            log_pruned(
                &format!("media per-actor ({authors:?})"),
                names.len() as u64,
            );
            if names.len() < batch as usize {
                break;
            }
        }
    }

    if let Some(max_bytes) = cfg.media_max_local_cache_bytes {
        prune_media_dir(dir, max_bytes, social).await?;
    }
    Ok(())
}

/// Runs `work` away from the async threads: the database is synchronous.
async fn blocking<T: Send + 'static>(
    social: &SocialDb,
    work: impl FnOnce(&SocialDb) -> Result<T> + Send + 'static,
) -> Result<T> {
    let social = social.clone();
    tokio::task::spawn_blocking(move || work(&social)).await?
}

async fn prune(
    social: &SocialDb,
    what: &str,
    work: impl FnOnce(&SocialDb) -> Result<u64> + Send + 'static,
) -> Result<u64> {
    let deleted = blocking(social, work).await?;
    log_pruned(what, deleted);
    Ok(deleted)
}

/// Repeats `work`, which deletes at most `batch` rows, until nothing is left to delete.
async fn prune_batches(
    social: &SocialDb,
    what: &str,
    batch: u32,
    work: impl FnOnce(&SocialDb) -> Result<u64> + Send + Copy + 'static,
) -> Result<()> {
    while prune(social, what, work).await? >= u64::from(batch) {}
    Ok(())
}

fn log_pruned(what: &str, deleted: u64) {
    if deleted > 0 {
        info!(deleted, "gc pruned {what}");
    }
}

fn days_ms(days: u32) -> i64 {
    i64::from(days) * 24 * 3600 * 1000
}

fn days_ago(days: u32) -> i64 {
    now_ms().saturating_sub(days_ms(days))
}

fn delete_local_media_files(dir: &Path, names: &[String]) {
    for n in names {
        if n.contains("..") || n.contains('/') || n.contains('\\') {
            continue;
        }
        let path = dir.join(n);
        let _ = std::fs::remove_file(path);
        // Drop the derived preview together with the original.
        let thumb = fedi3_media::thumbnail_key(n);
        if !thumb.contains("..") && !thumb.contains('/') && !thumb.contains('\\') {
            let _ = std::fs::remove_file(dir.join(thumb));
        }
    }
}

async fn prune_media_dir(dir: &Path, max_bytes: u64, social: &SocialDb) -> Result<()> {
    if max_bytes == 0 {
        return Ok(());
    }
    if !dir.exists() {
        return Ok(());
    }

    let dir = dir.to_path_buf();
    let social = social.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut own = social.own_media_files()?;
        let previews: Vec<String> = own.iter().map(|n| fedi3_media::thumbnail_key(n)).collect();
        own.extend(previews);
        let mut entries: Vec<(PathBuf, u64, std::time::SystemTime)> = Vec::new();
        let mut total: u64 = 0;

        for ent in std::fs::read_dir(&dir).context("read media dir")? {
            let ent = ent?;
            let path = ent.path();
            let is_own = ent.file_name().to_str().is_some_and(|n| own.contains(n));
            if is_own || !path.is_file() {
                continue;
            }
            let meta = ent.metadata()?;
            let len = meta.len();
            let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            total = total.saturating_add(len);
            entries.push((path, len, mtime));
        }

        if total <= max_bytes {
            return Ok(());
        }

        entries.sort_by_key(|(_, _, t)| *t);
        for (path, len, _) in entries {
            if total <= max_bytes {
                break;
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let _ = std::fs::remove_file(&path);
            total = total.saturating_sub(len);
            if !name.is_empty() {
                let _ = social.delete_media(&name);
            }
        }
        Ok(())
    })
    .await??;

    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    const OWN: &str = "https://me.example/users/alice";

    /// Photos published from this device can exist nowhere else.
    #[tokio::test]
    async fn the_files_of_this_account_are_never_deleted() {
        let dir = TempDir::new("gc-own-media");
        let media = dir.path().join("media");
        std::fs::create_dir_all(&media).unwrap();
        let social = SocialDb::open(dir.path().join("social.db")).unwrap();
        social
            .set_local_meta(&format!("owned_actor:{OWN}"), "1")
            .unwrap();
        for (who, actor) in [("own", OWN), ("other", "https://other.example/users/eve")] {
            for i in 0..4 {
                let name = format!("{who}{i}.jpg");
                std::fs::write(media.join(&name), [0; 100]).unwrap();
                std::fs::write(media.join(fedi3_media::thumbnail_key(&name)), [0; 10]).unwrap();
                social
                    .upsert_media(
                        &name,
                        &name,
                        "image/jpeg",
                        100,
                        Some(&name),
                        Some(actor),
                        None,
                        None,
                        None,
                    )
                    .unwrap();
            }
        }
        let files = |who: &str| {
            std::fs::read_dir(&media)
                .unwrap()
                .filter(|f| {
                    let name = f.as_ref().unwrap().file_name();
                    name.to_str().unwrap().starts_with(who)
                })
                .count()
        };

        let by_count = social
            .prune_media_per_actor(Authors::Others, 3, 100)
            .unwrap();
        assert_eq!(by_count.len(), 1);
        let by_size = social
            .prune_media_bytes_per_actor(
                Authors::Others,
                ByteLimit {
                    max_bytes: 200,
                    max_actors: 10,
                    max_deletes: 10,
                },
            )
            .unwrap();
        assert_eq!(by_size.len(), 1);
        let pruned = [by_count, by_size].concat();
        assert!(pruned.iter().all(|n| n.starts_with("other")), "{pruned:?}");
        delete_local_media_files(&media, &pruned);
        assert_eq!((files("own"), files("other")), (8, 4));

        // The files of this account alone are over the limit: the rest fits, and stays.
        prune_media_dir(&media, 250, &social).await.unwrap();
        assert_eq!((files("own"), files("other")), (8, 4));
        prune_media_dir(&media, 1, &social).await.unwrap();
        assert_eq!((files("own"), files("other")), (8, 0));
        assert!(social.get_media("own0.jpg").unwrap().is_some());
    }
}
