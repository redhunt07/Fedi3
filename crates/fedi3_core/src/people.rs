/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Reads, a few at a time, the profiles of the people this account knows, so that they are
//! found by name while typing. Nothing of what is typed leaves the device for this.
use crate::ap::ApState;
use crate::delivery_queue::PostDeliveryMode;
use crate::social_db::now_ms;
use futures_util::StreamExt;
use std::time::Duration;
use tokio::sync::watch;

const BATCH: u32 = 20;
const PARALLEL: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(15);
/// A profile is read again after this time.
const KEPT_MS: i64 = 7 * 24 * 3600 * 1000;

pub(crate) async fn run(state: ApState, mut shutdown: watch::Receiver<bool>) {
    // Whoever only uses the peer-to-peer network asks no server for a profile.
    if state.post_delivery_mode == PostDeliveryMode::P2pOnly {
        return;
    }
    let mut more = false;
    loop {
        let (open, background, doze) = if more { (5, 120, 900) } else { (60, 900, 3600) };
        tokio::select! {
            _ = crate::power::sleep(open, background, doze) => {}
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() { return; }
                continue;
            }
        }
        more = match refresh(&state).await {
            Ok(more) => more,
            Err(e) => {
                tracing::debug!("profiles of known people not read: {e:#}");
                false
            }
        };
    }
}

/// Reads one batch. `true` when there can be others to read now.
async fn refresh(state: &ApState) -> anyhow::Result<bool> {
    let db = state.social.clone();
    let due = tokio::task::spawn_blocking(move || db.people_to_refresh(BATCH)).await??;
    let asked = due.len();
    let mut answered = false;
    let mut read = futures_util::stream::iter(due)
        .map(|actor| async move {
            let profile = crate::ap::fetch_account(state, &actor);
            let profile = tokio::time::timeout(TIMEOUT, profile).await;
            (actor, profile)
        })
        .buffer_unordered(PARALLEL);
    while let Some((actor, profile)) = read.next().await {
        match profile {
            Ok(Ok(profile)) => {
                answered = true;
                state
                    .social
                    .keep_person(&actor, &profile, now_ms() + KEPT_MS)?
            }
            _ => state.social.retry_person(&actor)?,
        }
    }
    // When nobody answers it is the connection that is missing.
    Ok(answered && asked == BATCH as usize)
}
