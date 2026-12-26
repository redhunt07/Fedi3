/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Periodic jobs of the relay.
use super::*;

/// Runs `job` now and then every `period`, until the relay stops. Each run has its own
/// task: one that panics is logged, and the next still takes place.
pub(super) fn every<F, Fut>(state: &AppState, name: &'static str, period: Duration, job: F)
where
    F: Fn(AppState) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let state = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(period);
        // After a slow run the missed ones are not made up for all together.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = state.shutdown.cancelled() => return,
                _ = tick.tick() => {}
            }
            if let Err(e) = tokio::spawn(job(state.clone())).await {
                error!("background job {name} failed, it runs again later: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{test_cfg, test_state};

    #[tokio::test]
    async fn a_job_that_panics_runs_again_and_stops_with_the_relay() {
        let (state, _dir) = test_state(test_cfg()).await;
        let runs = Arc::new(AtomicUsize::new(0));
        let counter = runs.clone();
        every(&state, "test", Duration::from_millis(10), move |_| {
            let counter = counter.clone();
            async move {
                if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("first run");
                }
            }
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while runs.load(Ordering::SeqCst) < 3 {
            assert!(Instant::now() < deadline, "the job did not run again");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        state.shutdown.cancel();
        tokio::time::sleep(Duration::from_millis(50)).await;
        let stopped = runs.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(runs.load(Ordering::SeqCst), stopped);
    }
}
