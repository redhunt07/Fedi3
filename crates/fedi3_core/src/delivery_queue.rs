/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

use crate::crypto_envelope::encrypt_relay_http_request_body;
use crate::delivery::build_signed_post_relay_http_request;
use crate::delivery::{ActorInfo, Delivery};
use anyhow::{Context, Result};
use futures_util::stream::{self, StreamExt as _};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::sync::{watch, Notify};
use tracing::{info, warn};

/// Destinations served at the same time.
const MAX_PARALLEL_DELIVERIES: usize = 8;
/// Attempts for a request the remote server refuses with a client error.
const MAX_REFUSED_ATTEMPTS: u32 = 10;
/// Resends of an activity whose recipient never acknowledges it.
const MAX_RECEIPT_ATTEMPTS: u32 = 10;

#[derive(Clone)]
pub struct DeliveryQueue {
    db_path: PathBuf,
    notify: Arc<Notify>,
}

#[derive(Clone, Copy)]
pub struct QueueSettings {
    pub max_attempts: u32,
    pub base_backoff_secs: u64,
    pub max_backoff_secs: u64,
    pub post_delivery_mode: PostDeliveryMode,
    pub p2p_relay_fallback_secs: u64,
    pub p2p_cache_ttl_secs: u64,
}

impl Default for QueueSettings {
    fn default() -> Self {
        Self {
            max_attempts: 30,
            base_backoff_secs: 5,
            max_backoff_secs: 3600,
            post_delivery_mode: PostDeliveryMode::P2pRelay,
            p2p_relay_fallback_secs: 5,
            p2p_cache_ttl_secs: 7 * 24 * 3600,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostDeliveryMode {
    P2pOnly,
    P2pRelay,
}

impl PostDeliveryMode {
    pub fn from_str(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "p2p_only" | "p2ponly" | "p2p-only" => Some(Self::P2pOnly),
            "p2p_relay" | "p2prelay" | "p2p-relay" | "p2p_first" | "p2p-first" => {
                Some(Self::P2pRelay)
            }
            _ => None,
        }
    }
}

impl DeliveryQueue {
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        init_db(&db_path)?;
        Ok(Self {
            db_path,
            notify: Arc::new(Notify::new()),
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub async fn enqueue_activity(
        &self,
        activity_json: Vec<u8>,
        targets: Vec<String>,
    ) -> Result<u64> {
        self.enqueue_activity_with_key_id(activity_json, targets, None)
            .await
    }

    pub async fn enqueue_activity_with_key_id(
        &self,
        activity_json: Vec<u8>,
        targets: Vec<String>,
        key_id: Option<String>,
    ) -> Result<u64> {
        let created_at = now_ms();
        let activity_id = activity_id_from_bytes(&activity_json).unwrap_or_default();
        let count = tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            let activity_json = activity_json.clone();
            let activity_id = activity_id.clone();
            move || -> Result<u64> {
                let mut conn = open_conn(&db_path)?;
                let tx = conn.transaction()?;
                for t in targets {
                    let job_id = new_job_id();
                    tx.execute(
                        r#"
                        INSERT INTO delivery_jobs (
                          id, created_at_ms, next_attempt_at_ms, attempt, status, target, activity_json, key_id, activity_id, last_error
                        ) VALUES (?1, ?2, ?3, 0, 0, ?4, ?5, ?6, ?7, NULL)
                        "#,
                        params![job_id, created_at, created_at, t, activity_json, key_id, activity_id],
                    )?;
                }
                tx.commit()?;
                let pending: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM delivery_jobs WHERE status = 0",
                    [],
                    |r| r.get(0),
                )?;
                let pending = pending as u64;
                Ok(pending)
            }
        })
        .await??;

        self.notify.notify_one();
        Ok(count)
    }

    pub fn start_worker(
        &self,
        shutdown: watch::Receiver<bool>,
        delivery: Arc<Delivery>,
        private_key_pem: String,
        key_id: String,
        settings: QueueSettings,
    ) -> tokio::task::JoinHandle<()> {
        let queue = self.clone();
        tokio::spawn(async move {
            // Supervisor: a transient DB error must never stop federation for the whole session.
            loop {
                if *shutdown.borrow() {
                    break;
                }
                let res = queue
                    .run_loop(
                        shutdown.clone(),
                        delivery.clone(),
                        private_key_pem.clone(),
                        key_id.clone(),
                        settings,
                    )
                    .await;
                match res {
                    Ok(()) => break,
                    Err(e) => {
                        warn!("delivery worker stopped unexpectedly: {e:#}; restarting");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
        })
    }

    async fn run_loop(
        &self,
        mut shutdown: watch::Receiver<bool>,
        delivery: Arc<Delivery>,
        private_key_pem: String,
        key_id: String,
        settings: QueueSettings,
    ) -> Result<()> {
        info!("delivery queue db: {}", self.db_path.display());

        loop {
            if *shutdown.borrow() {
                break;
            }

            let mut jobs = match self.fetch_due_jobs(40).await {
                Ok(v) => v,
                Err(e) => {
                    warn!("delivery queue fetch failed: {e:#}; retrying after backoff");
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                        _ = shutdown.changed() => {}
                    }
                    continue;
                }
            };
            // Jobs waiting for a receipt must also reach max_attempts instead of being retried forever.
            let mut live = Vec::with_capacity(jobs.len());
            for job in jobs.drain(..) {
                if job.status == 3 && job.attempt >= settings.max_attempts.min(MAX_RECEIPT_ATTEMPTS)
                {
                    let _ = self
                        .mark_dead(&job.id, "receipt never received (max attempts)")
                        .await;
                    continue;
                }
                live.push(job);
            }
            let jobs = live;
            if jobs.is_empty() {
                tokio::select! {
                    _ = self.notify.notified() => {}
                    _ = crate::power::sleep(2, 5, 15) => {}
                    _ = shutdown.changed() => {}
                }
                continue;
            }

            // Dedup deliveries to sharedInbox by grouping on resolved inbox URL.
            // One slow or unreachable server must not hold back everybody else, so
            // the batch runs concurrently. A stop request drops it: the jobs keep
            // their state in the database and receivers dedupe by activity id.
            tokio::select! {
                _ = self.process_batch(&delivery, &private_key_pem, &key_id, &settings, jobs) => {}
                _ = stop_requested(&mut shutdown) => {}
            }
        }
        Ok(())
    }

    async fn process_batch(
        &self,
        delivery: &Delivery,
        private_key_pem: &str,
        key_id: &str,
        settings: &QueueSettings,
        jobs: Vec<Job>,
    ) {
        // Resolve each distinct actor once, a few at a time.
        let mut lookups: Vec<(String, String)> = Vec::new();
        for job in jobs.iter().filter(|j| !j.target.contains("/inbox")) {
            let lookup = (job.effective_key_id(key_id), job.target.clone());
            if !lookups.contains(&lookup) {
                lookups.push(lookup);
            }
        }
        let resolved: HashMap<(String, String), Result<ActorInfo>> = stream::iter(lookups)
            .map(|lookup| async move {
                let info = resolve_actor(delivery, private_key_pem, &lookup.0, &lookup.1).await;
                (lookup, info)
            })
            .buffer_unordered(MAX_PARALLEL_DELIVERIES)
            .collect()
            .await;

        // Activities for the same destination stay in order (an Undo must not
        // overtake its Follow); different destinations are independent. HTTP jobs
        // with the same body and sharedInbox collapse into one request.
        let mut order: Vec<(String, String)> = Vec::new();
        let mut lanes: HashMap<(String, String), Vec<Work>> = HashMap::new();
        for job in jobs {
            let effective_key_id = job.effective_key_id(key_id);
            let (lane, p2p) = if job.target.contains("/inbox") {
                (job.target.clone(), false)
            } else {
                match resolved.get(&(effective_key_id.clone(), job.target.clone())) {
                    // Keep P2P-capable jobs as-is: no sharedInbox concern and
                    // may use the mailbox fallback.
                    Some(Ok(info)) if info.p2p_peer_id.is_some() => (job.target.clone(), true),
                    Some(Ok(info)) => (info.inbox.clone(), false),
                    Some(Err(e)) => {
                        self.record_failure(&job, settings, "actor resolve failed", e)
                            .await;
                        continue;
                    }
                    None => continue,
                }
            };
            let key = (effective_key_id, lane);
            let works = lanes.entry(key.clone()).or_insert_with(|| {
                order.push(key);
                Vec::new()
            });
            if p2p {
                works.push(Work::Peer(job));
                continue;
            }
            let same_body = works.iter_mut().find_map(|work| match work {
                Work::Http(group) if group[0].activity_json == job.activity_json => Some(group),
                _ => None,
            });
            match same_body {
                Some(group) => group.push(job),
                None => works.push(Work::Http(vec![job])),
            }
        }

        let lanes: Vec<_> = order
            .into_iter()
            .filter_map(|key| lanes.remove(&key).map(|works| (key, works)))
            .collect();
        stream::iter(lanes)
            .for_each_concurrent(
                MAX_PARALLEL_DELIVERIES,
                |((effective_key_id, lane), works)| async move {
                    for work in works {
                        match work {
                            Work::Http(group) => {
                                self.process_group_http(
                                    delivery,
                                    private_key_pem,
                                    &effective_key_id,
                                    settings,
                                    &lane,
                                    group,
                                )
                                .await
                            }
                            Work::Peer(job) => {
                                let result = self
                                    .process_one(
                                        delivery,
                                        private_key_pem,
                                        key_id,
                                        settings,
                                        job.clone(),
                                    )
                                    .await;
                                if let Err(e) = result {
                                    // Without a new due time the job would be picked
                                    // up again at once, in a tight loop.
                                    warn!("delivery job error: {e:#}");
                                    self.record_failure(&job, settings, "delivery failed", &e)
                                        .await;
                                }
                            }
                        }
                    }
                },
            )
            .await;
    }

    /// Schedules the next attempt after a failure, or gives up when the attempts are spent.
    async fn record_failure(
        &self,
        job: &Job,
        settings: &QueueSettings,
        context: &str,
        error: &anyhow::Error,
    ) {
        if context == "actor resolve failed" && crate::delivery::permanent_failure(error) {
            let _ = self.mark_dead(&job.id, "peer deleted or unreachable").await;
            return;
        }
        let attempt = job.attempt.saturating_add(1);
        let message = format!("{context}: {error:#}");
        let _ = if attempt >= attempt_limit(settings, error) {
            self.mark_dead(&job.id, &message).await
        } else {
            let delay = next_backoff(
                attempt,
                settings.base_backoff_secs,
                settings.max_backoff_secs,
            );
            self.reschedule(&job.id, attempt, delay, &message).await
        };
    }

    async fn fetch_due_jobs(&self, limit: u32) -> Result<Vec<Job>> {
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            move || -> Result<Vec<Job>> {
                let conn = open_conn(&db_path)?;
                let now = now_ms();
                let mut stmt = conn.prepare(
                    r#"
                    SELECT id, attempt, target, activity_json, key_id, activity_id, status
                    FROM delivery_jobs
                    WHERE status IN (0, 3) AND next_attempt_at_ms <= ?1
                    ORDER BY next_attempt_at_ms ASC, created_at_ms ASC, rowid ASC
                    LIMIT ?2
                    "#,
                )?;
                let mut rows = stmt.query(params![now, limit])?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(Job {
                        id: row.get(0)?,
                        attempt: row.get(1)?,
                        target: row.get(2)?,
                        activity_json: row.get(3)?,
                        key_id: row.get(4)?,
                        activity_id: row.get(5)?,
                        status: row.get(6)?,
                    });
                }
                Ok(out)
            }
        })
        .await?
    }

    async fn process_one(
        &self,
        delivery: &Delivery,
        private_key_pem: &str,
        key_id: &str,
        settings: &QueueSettings,
        job: Job,
    ) -> Result<()> {
        let effective_key_id = job.key_id.as_deref().unwrap_or(key_id);

        let (inbox_url, p2p_peer_id, p2p_peer_addrs, public_key_pem) =
            if job.target.contains("/inbox") {
                (job.target.clone(), None, Vec::new(), None)
            } else {
                let info = delivery
                    .resolve_actor_info_signed(private_key_pem, effective_key_id, &job.target)
                    .await;
                let info = if info.is_ok() {
                    info
                } else {
                    delivery.resolve_actor_info(&job.target).await
                };
                match info {
                    Ok(v) => (v.inbox, v.p2p_peer_id, v.p2p_peer_addrs, v.public_key_pem),
                    Err(e) => {
                        if crate::delivery::permanent_failure(&e) {
                            self.mark_dead(&job.id, "peer deleted or unreachable")
                                .await?;
                            return Ok(());
                        } else {
                            return Err(e);
                        }
                    }
                }
            };

        let attempt_no: u32 = job.attempt.saturating_add(1);

        if let Some(peer_id) = p2p_peer_id.as_deref() {
            if !p2p_peer_addrs.is_empty() {
                let _ = delivery
                    .p2p_add_peer_addrs(peer_id, p2p_peer_addrs.clone())
                    .await;
            }
            if delivery
                .deliver_json_p2p(
                    peer_id,
                    private_key_pem,
                    effective_key_id,
                    &inbox_url,
                    public_key_pem.as_deref(),
                    &job.activity_json,
                )
                .await
                .is_ok()
            {
                self.mark_awaiting_receipt(
                    &job.id,
                    attempt_no,
                    next_receipt_backoff(attempt_no),
                    "p2p sent",
                )
                .await?;
                return Ok(());
            }

            // libp2p direct failed: try WebRTC ICE/TURN (zero-setup NAT traversal) if enabled.
            if delivery
                .deliver_json_webrtc(
                    &job.target,
                    peer_id,
                    private_key_pem,
                    effective_key_id,
                    &inbox_url,
                    &job.activity_json,
                )
                .await
                .is_ok()
            {
                self.mark_awaiting_receipt(
                    &job.id,
                    attempt_no,
                    next_receipt_backoff(attempt_no),
                    "webrtc sent",
                )
                .await?;
                return Ok(());
            }

            // P2P direct failed: try store-and-forward mailbox (infra nodes).
            if let Ok(signed_req) = build_signed_post_relay_http_request(
                format!("job-{}", job.id),
                private_key_pem,
                effective_key_id,
                &inbox_url,
                &job.activity_json,
            ) {
                let signed_req = if let Some(pem) = public_key_pem.as_deref() {
                    encrypt_relay_http_request_body(pem, signed_req.clone()).unwrap_or(signed_req)
                } else {
                    signed_req
                };
                if delivery
                    .store_in_mailboxes(peer_id, signed_req, settings.p2p_cache_ttl_secs)
                    .await
                    .is_ok()
                {
                    let delay = next_receipt_backoff(attempt_no).max(Duration::from_secs(60));
                    self.mark_awaiting_receipt(&job.id, attempt_no, delay, "mailboxed")
                        .await?;
                    return Ok(());
                }
            }

            if settings.post_delivery_mode == PostDeliveryMode::P2pOnly {
                let delay = next_backoff(
                    attempt_no,
                    settings.base_backoff_secs,
                    settings.max_backoff_secs,
                );
                self.reschedule(&job.id, attempt_no, delay, "p2p-only: no relay fallback")
                    .await?;
                return Ok(());
            }

            if attempt_no == 1 && settings.p2p_relay_fallback_secs > 0 {
                let delay = Duration::from_secs(settings.p2p_relay_fallback_secs);
                self.reschedule(
                    &job.id,
                    attempt_no,
                    delay,
                    "p2p-first: relay fallback delayed",
                )
                .await?;
                return Ok(());
            }
        }

        if settings.post_delivery_mode == PostDeliveryMode::P2pOnly {
            self.mark_dead(&job.id, "p2p-only: missing peer id").await?;
            return Ok(());
        }

        match delivery
            .deliver_json(
                private_key_pem,
                effective_key_id,
                &inbox_url,
                &job.activity_json,
            )
            .await
        {
            Ok(()) => {
                self.mark_delivered(&job.id).await?;
                Ok(())
            }
            Err(e) => {
                self.record_failure(&job, settings, "relay/http delivery failed", &e)
                    .await;
                Ok(())
            }
        }
    }

    async fn mark_delivered(&self, id: &str) -> Result<()> {
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            let id = id.to_string();
            move || -> Result<()> {
                let conn = open_conn(&db_path)?;
                conn.execute(
                    "UPDATE delivery_jobs SET status = 1, last_error = NULL WHERE id = ?1",
                    params![id],
                )?;
                Ok(())
            }
        })
        .await??;
        Ok(())
    }

    async fn mark_awaiting_receipt(
        &self,
        id: &str,
        attempt: u32,
        delay: Duration,
        note: &str,
    ) -> Result<()> {
        let next = now_ms().saturating_add(delay.as_millis() as i64);
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            let id = id.to_string();
            let note = note.to_string();
            move || -> Result<()> {
                let conn = open_conn(&db_path)?;
                conn.execute(
                    "UPDATE delivery_jobs SET status = 3, attempt = ?2, next_attempt_at_ms = ?3, last_error = ?4 WHERE id = ?1 AND status != 1",
                    params![id, attempt, next, note],
                )?;
                Ok(())
            }
        })
        .await??;
        Ok(())
    }

    async fn mark_dead(&self, id: &str, err: &str) -> Result<()> {
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            let id = id.to_string();
            let err = err.to_string();
            move || -> Result<()> {
                let conn = open_conn(&db_path)?;
                conn.execute(
                    "UPDATE delivery_jobs SET status = 2, last_error = ?2 WHERE id = ?1 AND status != 1",
                    params![id, err],
                )?;
                Ok(())
            }
        })
        .await??;
        Ok(())
    }

    async fn reschedule(&self, id: &str, attempt: u32, delay: Duration, err: &str) -> Result<()> {
        let next = now_ms().saturating_add(delay.as_millis() as i64);
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            let id = id.to_string();
            let err = err.to_string();
            move || -> Result<()> {
                let conn = open_conn(&db_path)?;
                conn.execute(
                    "UPDATE delivery_jobs SET attempt = ?2, next_attempt_at_ms = ?3, last_error = ?4 WHERE id = ?1 AND status != 1",
                    params![id, attempt, next, err],
                )?;
                Ok(())
            }
        })
        .await??;
        Ok(())
    }

    pub async fn mark_delivered_by_receipt(
        &self,
        activity_id: &str,
        from_actor: &str,
    ) -> Result<u64> {
        let activity_id = activity_id.trim().to_string();
        let from_actor = from_actor.trim().to_string();
        if activity_id.is_empty() || from_actor.is_empty() {
            return Ok(0);
        }

        let from_inbox = format!("{from_actor}/inbox");
        let updated = tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            move || -> Result<u64> {
                let conn = open_conn(&db_path)?;
                let changed = conn.execute(
                    "UPDATE delivery_jobs SET status = 1, last_error = NULL WHERE status IN (0, 3) AND activity_id = ?1 AND (target = ?2 OR target = ?3)",
                    params![activity_id, from_actor, from_inbox],
                )?;
                Ok(changed as u64)
            }
        })
        .await??;
        Ok(updated)
    }

    /// Remove old delivered/dead jobs so the DB does not grow forever.
    pub async fn prune_delivery_jobs(
        &self,
        delivered_older_than_ms: i64,
        dead_older_than_ms: i64,
    ) -> Result<u64> {
        let now = now_ms();
        let delivered_cutoff = now.saturating_sub(delivered_older_than_ms);
        let dead_cutoff = now.saturating_sub(dead_older_than_ms);
        let deleted = tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            move || -> Result<u64> {
                let conn = open_conn(&db_path)?;
                let a = conn.execute(
                    "DELETE FROM delivery_jobs WHERE status = 1 AND created_at_ms < ?1",
                    params![delivered_cutoff],
                )?;
                let b = conn.execute(
                    "DELETE FROM delivery_jobs WHERE status = 2 AND created_at_ms < ?1",
                    params![dead_cutoff],
                )?;
                Ok((a + b) as u64)
            }
        })
        .await??;
        Ok(deleted)
    }

    pub async fn stats(&self) -> Result<QueueStats> {
        tokio::task::spawn_blocking({
            let db_path = self.db_path.clone();
            move || -> Result<QueueStats> {
                let conn = open_conn(&db_path)?;
                let pending: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM delivery_jobs WHERE status = 0",
                    [],
                    |r| r.get(0),
                )?;
                let pending = pending as u64;
                let delivered: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM delivery_jobs WHERE status = 1",
                    [],
                    |r| r.get(0),
                )?;
                let delivered = delivered as u64;
                let dead: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM delivery_jobs WHERE status = 2",
                    [],
                    |r| r.get(0),
                )?;
                let dead = dead as u64;
                Ok(QueueStats {
                    pending,
                    delivered,
                    dead,
                })
            }
        })
        .await?
    }

    async fn process_group_http(
        &self,
        delivery: &Delivery,
        private_key_pem: &str,
        effective_key_id: &str,
        settings: &QueueSettings,
        inbox_url: &str,
        jobs: Vec<Job>,
    ) {
        let Some(first) = jobs.first() else {
            return;
        };
        match delivery
            .deliver_json(
                private_key_pem,
                effective_key_id,
                inbox_url,
                &first.activity_json,
            )
            .await
        {
            Ok(()) => {
                for job in &jobs {
                    let _ = self.mark_delivered(&job.id).await;
                }
            }
            Err(e) => {
                for job in &jobs {
                    self.record_failure(job, settings, "http delivery failed", &e)
                        .await;
                }
            }
        }
    }
}

async fn resolve_actor(
    delivery: &Delivery,
    private_key_pem: &str,
    key_id: &str,
    actor_url: &str,
) -> Result<ActorInfo> {
    match delivery
        .resolve_actor_info_signed(private_key_pem, key_id, actor_url)
        .await
    {
        Ok(info) => Ok(info),
        // The server answered and said no: an unsigned retry cannot help.
        Err(e)
            if crate::delivery::permanent_failure(&e)
                || crate::delivery::remote_failure_status(&e) == Some(429) =>
        {
            Err(e)
        }
        Err(_) => delivery.resolve_actor_info(actor_url).await,
    }
}

async fn stop_requested(shutdown: &mut watch::Receiver<bool>) {
    if shutdown.wait_for(|stop| *stop).await.is_err() {
        // Nobody can ask for a stop any more.
        std::future::pending::<()>().await;
    }
}

/// Attempts allowed for a job that failed with `error`. A server that is down or
/// overloaded gets the whole budget (about a day); one that keeps refusing the
/// request will not change its mind.
fn attempt_limit(settings: &QueueSettings, error: &anyhow::Error) -> u32 {
    match crate::delivery::remote_failure_status(error) {
        Some(status) if (400..500).contains(&status) && !matches!(status, 408 | 425 | 429) => {
            settings.max_attempts.min(MAX_REFUSED_ATTEMPTS)
        }
        _ => settings.max_attempts,
    }
}

/// One step for a destination: a single HTTP request that settles every job in
/// the group, or a job that goes through the P2P pipeline.
enum Work {
    Http(Vec<Job>),
    Peer(Job),
}

impl Job {
    fn effective_key_id(&self, default: &str) -> String {
        self.key_id.as_deref().unwrap_or(default).to_string()
    }
}

#[derive(Debug, Clone)]
struct Job {
    id: String,
    attempt: u32,
    target: String,
    activity_json: Vec<u8>,
    key_id: Option<String>,
    #[allow(dead_code)]
    activity_id: Option<String>,
    status: i64,
}

#[derive(Debug, Clone)]
pub struct QueueStats {
    pub pending: u64,
    pub delivered: u64,
    pub dead: u64,
}

fn open_conn(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path).with_context(|| format!("open db: {}", path.display()))?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
    Ok(conn)
}

fn init_db(path: &Path) -> Result<()> {
    let mut conn = open_conn(path)?;
    conn.execute_batch(
        r#"
        PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS delivery_jobs (
          id TEXT PRIMARY KEY,
          created_at_ms INTEGER NOT NULL,
          next_attempt_at_ms INTEGER NOT NULL,
          attempt INTEGER NOT NULL,
          status INTEGER NOT NULL,
          target TEXT NOT NULL,
          activity_json BLOB NOT NULL,
          key_id TEXT NULL,
          activity_id TEXT NULL,
          last_error TEXT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_delivery_due ON delivery_jobs(status, next_attempt_at_ms);
        "#,
    )?;
    crate::schema::mark_module_version(
        &mut conn,
        "delivery_schema_version",
        DELIVERY_SCHEMA_VERSION,
    )?;
    let tx = conn.transaction()?;
    // Idempotent: an error here means the column already exists.
    let _ = tx.execute("ALTER TABLE delivery_jobs ADD COLUMN key_id TEXT NULL", []);
    let _ = tx.execute(
        "ALTER TABLE delivery_jobs ADD COLUMN activity_id TEXT NULL",
        [],
    );
    tx.commit()?;
    Ok(())
}

pub const DELIVERY_SCHEMA_VERSION: u32 = 2;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn new_job_id() -> String {
    // 16 random bytes -> 32 hex chars
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|v| format!("{v:02x}")).collect()
}

pub fn next_backoff(attempt: u32, base_secs: u64, max_secs: u64) -> Duration {
    let pow = attempt.saturating_sub(1).min(20);
    let mut secs = base_secs.saturating_mul(1u64 << pow);
    if secs > max_secs {
        secs = max_secs;
    }
    // jitter 0..1000ms
    let mut b = [0u8; 2];
    OsRng.fill_bytes(&mut b);
    let jitter_ms = u16::from_le_bytes(b) as u64 % 1000;
    Duration::from_secs(secs) + Duration::from_millis(jitter_ms)
}

fn next_receipt_backoff(attempt: u32) -> Duration {
    // Receipts are best-effort: retry slowly to avoid spamming when peers are offline for days.
    next_backoff(attempt, 30, 6 * 3600)
}

pub(crate) fn activity_id_from_bytes(bytes: &[u8]) -> Option<String> {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) {
        if let Some(id) = v.get("id").and_then(|v| v.as_str()) {
            let id = id.trim();
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    if bytes.is_empty() {
        return None;
    }
    use sha2::Digest as _;
    let mut h = sha2::Sha256::new();
    h.update(bytes);
    Some(format!(
        "urn:fedi3:activity:sha256:{}",
        hex::encode(h.finalize())
    ))
}

#[cfg(test)]
mod failure_classification_tests {
    #[test]
    fn remote_body_and_urls_cannot_trigger_permanent_delivery_failure() {
        assert!(!crate::delivery::permanent_failure(&anyhow::anyhow!(
            "GET https://example.test/404 410 429 peer deleted"
        )));
        for status in [429, 500, 503] {
            let error = anyhow::Error::new(crate::delivery::RemoteDeliveryStatus(status))
                .context("remote body contains 404 and 410");
            assert!(!crate::delivery::permanent_failure(&error));
        }
        for status in [404, 410] {
            assert!(crate::delivery::permanent_failure(&anyhow::Error::new(
                crate::delivery::RemoteDeliveryStatus(status)
            )));
        }
    }
}
