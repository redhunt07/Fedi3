//! Immediate delivery to the linked devices of an account, and what those devices support.
use super::*;

/// Upper bound for a held request; common reverse proxies give up after 60 seconds.
const MAX_WAIT: Duration = Duration::from_secs(55);
/// Another relay process on the same database cannot wake this one, so a held request
/// also looks for itself at the pace clients used to poll.
const RECHECK: Duration = Duration::from_secs(3);
/// A client counts as part of the account for this long after its last request.
const CLIENT_TTL: Duration = Duration::from_secs(24 * 3600);
const MAX_TRACKED_ACCOUNTS: usize = 100_000;

/// After a restart every running client reports within this time. Until then the relay
/// does not know whether an account still has older ones.
fn grace() -> Duration {
    static GRACE: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *GRACE.get_or_init(|| {
        let secs = std::env::var("FEDI3_RELAY_PQ_GRACE_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(120);
        Duration::from_secs(secs.min(3600))
    })
}

/// How a client presents itself when it asks for its envelopes.
pub(super) struct PollingDevice {
    /// Name of the hybrid keys it holds. `None` for clients that predate them.
    keys: Option<String>,
    wait: Duration,
    account_seen: Option<i64>,
}

impl PollingDevice {
    pub(super) fn from_query(query: Option<&str>) -> Self {
        let number = |name| query_value(query, name).and_then(|v| v.parse::<u64>().ok());
        Self {
            keys: query_value(query, "pq").filter(|v| v.len() <= 64),
            wait: Duration::from_secs(number("wait").unwrap_or(0)).min(MAX_WAIT),
            account_seen: number("account").and_then(|v| i64::try_from(v).ok()),
        }
    }
}

/// Keep-alive pollers only look for news and never read an envelope.
const KEEP_ALIVE: &str = "keepalive";

pub(super) struct AccountEvents {
    started: Instant,
    wake: tokio::sync::broadcast::Sender<String>,
    /// Per account: the key set of every client seen, `None` standing for older ones.
    clients: std::sync::Mutex<HashMap<String, HashMap<Option<String>, Instant>>>,
}

impl Default for AccountEvents {
    fn default() -> Self {
        Self {
            started: Instant::now(),
            wake: tokio::sync::broadcast::channel(1024).0,
            clients: Default::default(),
        }
    }
}

impl AccountEvents {
    pub(super) fn wake(&self, user: &str) {
        // Fails only when nobody is waiting.
        let _ = self.wake.send(user.to_string());
    }

    pub(super) fn note_client(&self, user: &str, device: &PollingDevice) {
        if device.keys.as_deref() == Some(KEEP_ALIVE) {
            return;
        }
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if clients.len() >= MAX_TRACKED_ACCOUNTS && !clients.contains_key(user) {
            clients.retain(|_, seen| seen.values().any(|at| at.elapsed() < CLIENT_TTL));
        }
        let seen = clients.entry(user.to_string()).or_default();
        seen.retain(|_, at| at.elapsed() < CLIENT_TTL);
        if seen.len() < 32 || seen.contains_key(&device.keys) {
            seen.insert(device.keys.clone(), Instant::now());
        }
    }

    /// Whether every client of the account reads hybrid envelopes with the same keys.
    pub(super) fn hybrid_ready(&self, user: &str) -> bool {
        if self.started.elapsed() < grace() {
            return false;
        }
        let clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        clients.get(user).is_some_and(|seen| {
            let mut active = seen.iter().filter(|(_, at)| at.elapsed() < CLIENT_TTL);
            matches!((active.next(), active.next()), (Some((Some(_), _)), None))
        })
    }
}

type News = (Vec<(i64, String)>, i64);

async fn read_news(state: &AppState, user: &str, after: i64, limit: i64) -> Result<News> {
    let rows = state.db.chat_spool_after(user, after, limit).await?;
    let user = user.to_string();
    let cursor = state.db.run(move |db| db.account_cursor(&user)).await?;
    Ok((rows, cursor))
}

/// Returns as soon as there is an envelope or a newer account record for the device, or
/// with nothing when its waiting time is over.
pub(super) async fn wait_for_news(
    state: &AppState,
    user: &str,
    after: i64,
    limit: i64,
    device: &PollingDevice,
) -> Result<News> {
    // Subscribe before reading, or an envelope stored in between would go unnoticed.
    let mut wake = state.account_events.wake.subscribe();
    let deadline = tokio::time::Instant::now() + device.wait;
    loop {
        let news = read_news(state, user, after, limit).await?;
        let account_moved = device.account_seen.is_some_and(|seen| news.1 > seen);
        if !news.0.is_empty() || account_moved || tokio::time::Instant::now() >= deadline {
            return Ok(news);
        }
        let recheck = tokio::time::Instant::now() + RECHECK;
        loop {
            tokio::select! {
                event = wake.recv() => match event {
                    Ok(name) if name != user => continue,
                    // Lagged: an event for this account may be among the lost ones.
                    _ => break,
                },
                _ = tokio::time::sleep_until(recheck.min(deadline)) => break,
                _ = state.shutdown.cancelled() => return Ok(news),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(query: &str) -> PollingDevice {
        PollingDevice::from_query(Some(query))
    }

    #[test]
    fn hybrid_needs_every_client_to_hold_the_same_keys() {
        let mut events = AccountEvents::default();
        events.note_client("alice", &device("pq=k1"));
        assert!(!events.hybrid_ready("alice"), "the relay has just started");
        events.started = Instant::now().checked_sub(grace()).unwrap();
        assert!(events.hybrid_ready("alice"));
        assert!(!events.hybrid_ready("bob"), "nothing is known about bob");

        events.note_client("alice", &device("pq=keepalive&limit=50"));
        events.note_client("alice", &device("pq=k1&wait=25"));
        assert!(events.hybrid_ready("alice"));
        events.note_client("alice", &device("pq=k2"));
        assert!(!events.hybrid_ready("alice"), "different chat keys");

        events.note_client("carol", &device("pq=k3"));
        events.note_client("carol", &device("after=3"));
        assert!(!events.hybrid_ready("carol"), "an older client is active");
    }

    #[test]
    fn waiting_time_is_bounded() {
        assert_eq!(device("wait=9999").wait, MAX_WAIT);
        assert_eq!(device("after=1").wait, Duration::ZERO);
        assert_eq!(device("account=-4").account_seen, None);
    }
}
