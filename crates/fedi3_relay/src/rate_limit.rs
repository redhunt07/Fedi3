/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Request limits, in memory or shared through Redis.
use super::*;

const REDIS_RETRY_MS: i64 = 5_000;
const PRUNE_MS: i64 = 30_000;

pub(super) struct RateLimiter {
    pub(super) inner: Mutex<HashMap<String, WindowCounter>>,
    pub(super) noisy: Mutex<HashMap<String, NoisyState>>,
    pub(super) noisy_backoff_base_secs: u64,
    pub(super) noisy_backoff_max_secs: u64,
    pub(super) redis: Vec<ConnectionManager>,
    pub(super) redis_index: AtomicUsize,
    /// Until then the limits stay in memory: a Redis that does not answer must not slow
    /// down every request.
    pub(super) redis_retry_ms: AtomicI64,
    pub(super) next_prune_ms: AtomicI64,
    pub(super) redis_prefix: String,
}

#[derive(Clone, Copy)]
pub(super) struct WindowCounter {
    pub(super) window_start_ms: i64,
    pub(super) count: u32,
}

#[derive(Clone, Copy)]
pub(super) struct NoisyState {
    pub(super) strikes: u32,
    pub(super) blocked_until_ms: i64,
    pub(super) last_hit_ms: i64,
}

impl RateLimiter {
    pub(super) fn redis_handle(&self) -> Option<ConnectionManager> {
        if self.redis.is_empty() || self.redis_retry_ms.load(Ordering::Relaxed) > now_ms() {
            return None;
        }
        let idx = self.redis_index.fetch_add(1, Ordering::Relaxed) % self.redis.len();
        self.redis.get(idx).cloned()
    }

    fn redis_failed(&self, error: &redis::RedisError) {
        REDIS_FAILURES.fetch_add(1, Ordering::Relaxed);
        let now = now_ms();
        if self
            .redis_retry_ms
            .swap(now + REDIS_RETRY_MS, Ordering::Relaxed)
            <= now
        {
            error!("redis unavailable, request limits stay in memory: {error}");
        }
    }

    pub(super) fn new(
        noisy_backoff_base_secs: u64,
        noisy_backoff_max_secs: u64,
        redis_url: Option<String>,
        redis_prefix: String,
        redis_pool_size: usize,
    ) -> Self {
        // Connects at the first use, so a Redis that starts after the relay is found too.
        let connect = |url: String| {
            let client = redis::Client::open(url)?;
            (0..redis_pool_size.max(1))
                .map(|_| {
                    let config =
                        redis::aio::ConnectionManagerConfig::new().set_number_of_retries(1);
                    ConnectionManager::new_lazy_with_config(client.clone(), config)
                })
                .collect::<redis::RedisResult<Vec<_>>>()
        };
        let redis = redis_url.map(connect).transpose().unwrap_or_else(|e| {
            error!("redis init failed: {e}");
            None
        });
        Self {
            inner: Mutex::new(HashMap::new()),
            noisy: Mutex::new(HashMap::new()),
            noisy_backoff_base_secs,
            noisy_backoff_max_secs,
            redis: redis.unwrap_or_default(),
            redis_index: AtomicUsize::new(0),
            redis_retry_ms: AtomicI64::new(0),
            next_prune_ms: AtomicI64::new(0),
            redis_prefix,
        }
    }

    /// Forgets addresses that went quiet. Going through all of them at every request would
    /// make a flood from many addresses worse.
    async fn prune(&self, now: i64) {
        let due = self.next_prune_ms.load(Ordering::Relaxed);
        if now < due
            || self
                .next_prune_ms
                .compare_exchange(due, now + PRUNE_MS, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            return;
        }
        self.inner
            .lock()
            .await
            .retain(|_, v| v.window_start_ms >= now - 120_000);
        self.noisy
            .lock()
            .await
            .retain(|_, v| v.last_hit_ms >= now - 24 * 3600 * 1000);
    }

    pub(super) async fn check(&self, ip: String, bucket: &str, per_minute: u32) -> bool {
        self.check_weighted(ip, bucket, per_minute, 1).await
    }

    pub(super) async fn check_weighted(
        &self,
        ip: String,
        bucket: &str,
        per_minute: u32,
        weight: u32,
    ) -> bool {
        if self.noisy_block_remaining(&ip).await.is_some() {
            return false;
        }
        if let Some(ok) = self
            .redis_check_weighted(&ip, bucket, per_minute, weight)
            .await
        {
            if !ok {
                let now = now_ms();
                self.register_noisy(&ip, now).await;
            }
            return ok;
        }
        let key = format!("{bucket}:{ip}");
        let now = now_ms();
        self.prune(now).await;
        let mut map = self.inner.lock().await;

        let win = map.entry(key).or_insert(WindowCounter {
            window_start_ms: now,
            count: 0,
        });
        if now - win.window_start_ms > 60_000 {
            win.window_start_ms = now;
            win.count = 0;
        }
        let weight = weight.max(1);
        if win.count.saturating_add(weight) > per_minute {
            drop(map);
            self.register_noisy(&ip, now).await;
            return false;
        }
        win.count = win.count.saturating_add(weight);
        true
    }

    pub(super) async fn noisy_block_remaining(&self, ip: &str) -> Option<u64> {
        if self.noisy_backoff_base_secs == 0 {
            return None;
        }
        if let Some(ttl) = self.redis_noisy_remaining(ip).await {
            return Some(ttl);
        }
        let now = now_ms();
        let noisy = self.noisy.lock().await;
        let state = noisy.get(ip)?;
        if state.blocked_until_ms <= now {
            return None;
        }
        let remaining_ms = state.blocked_until_ms.saturating_sub(now);
        Some((remaining_ms as u64).div_ceil(1000))
    }

    pub(super) async fn register_noisy(&self, ip: &str, now: i64) {
        if self.noisy_backoff_base_secs == 0 {
            return;
        }
        let _ = self.redis_register_noisy(ip).await;
        let mut noisy = self.noisy.lock().await;
        let entry = noisy.entry(ip.to_string()).or_insert(NoisyState {
            strikes: 0,
            blocked_until_ms: 0,
            last_hit_ms: now,
        });
        if now - entry.last_hit_ms > 10 * 60 * 1000 {
            entry.strikes = 0;
        }
        entry.strikes = entry.strikes.saturating_add(1);
        let shift = entry.strikes.saturating_sub(1).min(10);
        let base = self.noisy_backoff_base_secs.saturating_mul(1u64 << shift);
        let backoff = base.min(
            self.noisy_backoff_max_secs
                .max(self.noisy_backoff_base_secs),
        );
        entry.blocked_until_ms = now + (backoff as i64).saturating_mul(1000);
        entry.last_hit_ms = now;
    }

    pub(super) async fn redis_check_weighted(
        &self,
        ip: &str,
        bucket: &str,
        per_minute: u32,
        weight: u32,
    ) -> Option<bool> {
        let mut conn = self.redis_handle()?;
        let key = format!(
            "{}:rl:{}:{}:{}",
            self.redis_prefix,
            bucket,
            ip,
            now_ms() / 60_000
        );
        let script = r#"
            local v = redis.call("INCRBY", KEYS[1], ARGV[1])
            if v == tonumber(ARGV[1]) then
              redis.call("EXPIRE", KEYS[1], 60)
            end
            return v
        "#;
        let res: redis::RedisResult<i64> = redis::Script::new(script)
            .key(key)
            .arg(weight.max(1) as i64)
            .invoke_async(&mut conn)
            .await;
        match res {
            Ok(v) => Some(v <= per_minute as i64),
            Err(e) => {
                self.redis_failed(&e);
                None
            }
        }
    }

    pub(super) async fn redis_noisy_remaining(&self, ip: &str) -> Option<u64> {
        let mut conn = self.redis_handle()?;
        let key = format!("{}:noisy:block:{}", self.redis_prefix, ip);
        let ttl: redis::RedisResult<i64> = conn.ttl(key).await;
        match ttl {
            Ok(v) => u64::try_from(v).ok().filter(|v| *v > 0),
            Err(e) => {
                self.redis_failed(&e);
                None
            }
        }
    }

    pub(super) async fn redis_register_noisy(&self, ip: &str) -> Option<()> {
        let mut conn = self.redis_handle()?;
        let base = self.noisy_backoff_base_secs.max(1);
        let max = self.noisy_backoff_max_secs.max(base);
        let strikes_key = format!("{}:noisy:strikes:{}", self.redis_prefix, ip);
        let block_key = format!("{}:noisy:block:{}", self.redis_prefix, ip);
        let strikes: i64 = conn.incr(&strikes_key, 1).await.ok()?;
        let _: redis::RedisResult<i64> = conn.expire(&strikes_key, 600).await;
        let shift = (strikes - 1).clamp(0, 10) as u32;
        let backoff = base.saturating_mul(1u64 << shift).min(max);
        let _: redis::RedisResult<()> = conn.set_ex(&block_key, 1, backoff as u64).await;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn limits_hold_in_memory_while_redis_is_unreachable() {
        // Nothing listens there.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let url = format!("redis://127.0.0.1:{port}");
        let limiter = RateLimiter::new(0, 600, Some(url), "test".into(), 2);
        let started = Instant::now();
        let mut allowed = 0;
        for _ in 0..200 {
            allowed += u32::from(limiter.check("192.0.2.1".into(), "inbox", 5).await);
        }
        assert_eq!(allowed, 5);
        // One failure turns Redis off for a while; it is not tried at every request.
        assert!(started.elapsed() < Duration::from_secs(4));
        assert!(limiter.redis_handle().is_none());
    }

    #[tokio::test]
    async fn quiet_addresses_are_forgotten() {
        let limiter = RateLimiter::new(0, 600, None, "test".into(), 1);
        limiter.inner.lock().await.insert(
            "inbox:192.0.2.9".into(),
            WindowCounter {
                window_start_ms: now_ms() - 300_000,
                count: 1,
            },
        );
        assert!(limiter.check("192.0.2.1".into(), "inbox", 5).await);
        let map = limiter.inner.lock().await;
        assert_eq!(map.keys().collect::<Vec<_>>(), ["inbox:192.0.2.1"]);
    }
}
