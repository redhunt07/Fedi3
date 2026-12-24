/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Request limits, in memory or shared through Redis.
use super::*;

pub(super) struct RateLimiter {
    pub(super) inner: Mutex<HashMap<String, WindowCounter>>,
    pub(super) noisy: Mutex<HashMap<String, NoisyState>>,
    pub(super) noisy_backoff_base_secs: u64,
    pub(super) noisy_backoff_max_secs: u64,
    pub(super) redis: Option<Vec<Mutex<ConnectionManager>>>,
    pub(super) redis_index: AtomicUsize,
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
    pub(super) fn redis_handle(&self) -> Option<&Mutex<ConnectionManager>> {
        let redis = self.redis.as_ref()?;
        let idx = self.redis_index.fetch_add(1, Ordering::Relaxed) % redis.len();
        redis.get(idx)
    }

    pub(super) async fn new(
        noisy_backoff_base_secs: u64,
        noisy_backoff_max_secs: u64,
        redis_url: Option<String>,
        redis_prefix: String,
        redis_pool_size: usize,
    ) -> Self {
        let redis = match redis_url {
            Some(url) => {
                let client = match redis::Client::open(url.as_str()) {
                    Ok(client) => client,
                    Err(e) => {
                        error!("redis init failed: {e}");
                        return Self {
                            inner: Mutex::new(HashMap::new()),
                            noisy: Mutex::new(HashMap::new()),
                            noisy_backoff_base_secs,
                            noisy_backoff_max_secs,
                            redis: None,
                            redis_index: AtomicUsize::new(0),
                            redis_prefix,
                        };
                    }
                };
                let mut conns = Vec::with_capacity(redis_pool_size.max(1));
                for _ in 0..redis_pool_size.max(1) {
                    match ConnectionManager::new(client.clone()).await {
                        Ok(conn) => conns.push(Mutex::new(conn)),
                        Err(e) => error!("redis init failed: {e}"),
                    }
                }
                if conns.is_empty() {
                    None
                } else {
                    Some(conns)
                }
            }
            None => None,
        };
        Self {
            inner: Mutex::new(HashMap::new()),
            noisy: Mutex::new(HashMap::new()),
            noisy_backoff_base_secs,
            noisy_backoff_max_secs,
            redis,
            redis_index: AtomicUsize::new(0),
            redis_prefix,
        }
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
        let mut map = self.inner.lock().await;
        let now = now_ms();

        // Opportunistic cleanup to bound memory: prune entries inactive for >2 minutes.
        if map.len() > 10_000 {
            let cutoff = now - 120_000;
            map.retain(|_, v| v.window_start_ms >= cutoff);
        }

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
        let mut noisy = self.noisy.lock().await;
        if noisy.len() > 10_000 {
            let cutoff = now - 24 * 3600 * 1000;
            noisy.retain(|_, v| v.last_hit_ms >= cutoff);
        }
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
        if self.redis.is_some() {
            let _ = self.redis_register_noisy(ip).await;
        }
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
        let redis = self.redis_handle()?;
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
        let mut conn = redis.lock().await;
        let res: redis::RedisResult<i64> = redis::Script::new(script)
            .key(key)
            .arg(weight.max(1) as i64)
            .invoke_async(&mut *conn)
            .await;
        match res {
            Ok(v) => Some(v <= per_minute as i64),
            Err(e) => {
                error!("redis rate limit error: {e}");
                None
            }
        }
    }

    pub(super) async fn redis_noisy_remaining(&self, ip: &str) -> Option<u64> {
        let redis = self.redis_handle()?;
        let key = format!("{}:noisy:block:{}", self.redis_prefix, ip);
        let mut conn = redis.lock().await;
        let ttl: redis::RedisResult<i64> = conn.ttl(key).await;
        match ttl {
            Ok(v) if v > 0 => Some(v as u64),
            _ => None,
        }
    }

    pub(super) async fn redis_register_noisy(&self, ip: &str) -> Option<()> {
        let redis = self.redis_handle()?;
        let base = self.noisy_backoff_base_secs.max(1);
        let max = self.noisy_backoff_max_secs.max(base);
        let mut conn = redis.lock().await;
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
