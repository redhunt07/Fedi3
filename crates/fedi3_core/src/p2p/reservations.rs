/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Circuit reservations on relays, one per relay peer.
//!
//! A reservation response already carries every external address of the relay,
//! so listening on both its TCP and QUIC addresses would open duplicate
//! reservations and exhaust the relay's per-peer budget.
use super::*;
use tokio::time::Instant;

/// How long a community relay that refused us is left alone.
const COMMUNITY_COOLDOWN: Duration = Duration::from_secs(600);
/// A reservation that lasted this long was not part of a failure loop.
const STABLE_AFTER: Duration = Duration::from_secs(300);
/// Community relays used at the same time.
const MAX_COMMUNITY_RELAYS: usize = 2;

enum Status {
    Listening { id: ListenerId, since: Instant },
    Retry { at: Instant },
}

struct Reservation {
    relay: Multiaddr,
    status: Status,
    attempts: u32,
    /// Found on the public network instead of configured by the user.
    community: bool,
}

impl Reservation {
    fn circuit(&self) -> Multiaddr {
        self.relay.clone().with(Protocol::P2pCircuit)
    }

    fn listen(&mut self, swarm: &mut Swarm<Behaviour>) {
        let addr = self.circuit();
        let now = Instant::now();
        self.status = match swarm.listen_on(addr.clone()) {
            Ok(id) => Status::Listening { id, since: now },
            Err(e) => {
                self.attempts = self.attempts.saturating_add(1);
                tracing::warn!(%addr, error = %e, "relay reservation listen failed");
                Status::Retry {
                    at: now + relay_retry_delay(self.attempts),
                }
            }
        };
    }
}

#[derive(Default)]
pub(super) struct RelayReservations {
    by_relay: HashMap<PeerId, Reservation>,
    cooldowns: HashMap<PeerId, Instant>,
}

impl RelayReservations {
    /// Reserves a slot on each relay in `addrs`, through its best address.
    /// A relay that already has a reservation only changes to a better address.
    pub(super) fn reserve(&mut self, swarm: &mut Swarm<Behaviour>, addrs: &[Multiaddr]) {
        let mut best: HashMap<PeerId, &Multiaddr> = HashMap::new();
        for addr in addrs {
            let Some(relay) = relay_peer_of(addr) else {
                tracing::warn!(%addr, "relay reservation requires a terminal peer ID");
                continue;
            };
            let current = best.entry(relay).or_insert(addr);
            if relay_address_priority(addr) < relay_address_priority(current) {
                *current = addr;
            }
        }
        for (relay, addr) in best {
            if let Some(existing) = self.by_relay.get(&relay) {
                if relay_address_priority(&existing.relay) <= relay_address_priority(addr) {
                    continue;
                }
                if let Status::Listening { id, .. } = existing.status {
                    swarm.remove_listener(id);
                }
            }
            self.open(swarm, relay, addr.clone(), false);
        }
    }

    /// Whether a relay found on the public network is worth a reservation.
    pub(super) fn wants_community(&self, relay: &PeerId) -> bool {
        !self.by_relay.contains_key(relay)
            && !self.cooldowns.contains_key(relay)
            && self.by_relay.values().filter(|r| r.community).count() < MAX_COMMUNITY_RELAYS
    }

    pub(super) fn reserve_community(
        &mut self,
        swarm: &mut Swarm<Behaviour>,
        relay: PeerId,
        addr: Multiaddr,
    ) {
        self.open(swarm, relay, addr, true);
        // Not a server the user chose: give the slot to another one.
        let failed = |r: &Reservation| matches!(r.status, Status::Retry { .. });
        if self.by_relay.get(&relay).is_some_and(failed) {
            self.by_relay.remove(&relay);
            self.cooldowns
                .insert(relay, Instant::now() + COMMUNITY_COOLDOWN);
        }
    }

    fn open(
        &mut self,
        swarm: &mut Swarm<Behaviour>,
        relay: PeerId,
        addr: Multiaddr,
        community: bool,
    ) {
        let mut reservation = Reservation {
            relay: addr,
            status: Status::Retry { at: Instant::now() },
            attempts: 0,
            community,
        };
        reservation.listen(swarm);
        self.by_relay.insert(relay, reservation);
    }

    /// Periodic maintenance: retries what is due and forgets old cooldowns.
    pub(super) fn tick(&mut self, swarm: &mut Swarm<Behaviour>) {
        let now = Instant::now();
        self.cooldowns.retain(|_, until| *until > now);
        for reservation in self.by_relay.values_mut() {
            if matches!(reservation.status, Status::Retry { at } if at <= now) {
                reservation.listen(swarm);
            }
        }
    }

    /// Schedules the next attempt for a closed reservation. Returns the
    /// circuit address that stopped working.
    pub(super) fn closed(
        &mut self,
        listener: ListenerId,
        reason: &std::io::Result<()>,
    ) -> Option<Multiaddr> {
        let (relay, reservation) = self
            .by_relay
            .iter_mut()
            .find(|(_, r)| matches!(r.status, Status::Listening { id, .. } if id == listener))?;
        let addr = reservation.circuit();
        let now = Instant::now();
        if reservation.community {
            // Public relays can reject reservations when full. Try other
            // servers instead of pinning both slots to unavailable nodes.
            let relay = *relay;
            self.cooldowns.insert(relay, now + COMMUNITY_COOLDOWN);
            self.by_relay.remove(&relay);
            return Some(addr);
        }
        if let Status::Listening { since, .. } = reservation.status {
            if now.saturating_duration_since(since) >= STABLE_AFTER {
                reservation.attempts = 0;
            }
        }
        reservation.attempts = reservation.attempts.saturating_add(1);
        let delay = relay_retry_delay(reservation.attempts);
        reservation.status = Status::Retry { at: now + delay };
        tracing::warn!(
            %addr,
            ?reason,
            retry_in_secs = delay.as_secs(),
            "relay reservation closed; scheduling retry"
        );
        Some(addr)
    }

    pub(super) fn contains(&self, relay: &PeerId) -> bool {
        self.by_relay.contains_key(relay)
    }
}

/// Exponential retry delay for a relay reservation that keeps closing.
fn relay_retry_delay(attempts: u32) -> Duration {
    Duration::from_secs(5u64.saturating_mul(1u64 << attempts.min(5))).min(Duration::from_secs(120))
}

/// Lower is better: the relay's HTTPS port is the least likely to be filtered.
fn relay_address_priority(addr: &Multiaddr) -> u8 {
    let has = |wanted: fn(&Protocol<'_>) -> bool| addr.iter().any(|p| wanted(&p));
    let secure = has(|p| matches!(p, Protocol::Tls | Protocol::Wss(_)));
    let websocket = has(|p| matches!(p, Protocol::Ws(_) | Protocol::Wss(_)));
    if secure && websocket {
        0
    } else if has(|p| matches!(p, Protocol::Tcp(_))) {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secure_websocket_is_preferred_to_filtered_raw_ports() {
        let tcp: Multiaddr = "/ip4/192.0.2.1/tcp/4001".parse().unwrap();
        let quic: Multiaddr = "/ip4/192.0.2.1/udp/4001/quic-v1".parse().unwrap();
        let wss: Multiaddr =
            "/dns4/relay.example/tcp/443/tls/sni/relay.example/x-parity-ws/%2F_fedi3%2Fp2p"
                .parse()
                .unwrap();
        assert!(relay_address_priority(&wss) < relay_address_priority(&tcp));
        assert!(relay_address_priority(&tcp) < relay_address_priority(&quic));
    }

    #[test]
    fn retry_delay_grows_up_to_two_minutes() {
        assert_eq!(relay_retry_delay(1), Duration::from_secs(10));
        assert_eq!(relay_retry_delay(2), Duration::from_secs(20));
        assert_eq!(relay_retry_delay(u32::MAX), Duration::from_secs(120));
    }
}
