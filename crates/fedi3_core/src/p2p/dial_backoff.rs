/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Growing pauses between the attempts to reach a device that does not answer.
//!
//! The routing table keeps devices that were switched off for good, and each of its
//! queries dials them again through every relay they once used. Without a pause one app
//! asked the same relay for the same absent device every few seconds, all day long.
//! Who has something to deliver learns at once that the device is away and goes on with
//! the relay.
use libp2p::core::{transport::PortUse, Endpoint};
use libp2p::swarm::{
    dummy, ConnectionDenied, ConnectionId, DialError, FromSwarm, NetworkBehaviour, THandler,
    THandlerInEvent, THandlerOutEvent, ToSwarm,
};
use libp2p::{Multiaddr, PeerId};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

/// Failures in a row that have no consequence: a device may be changing network.
const FREE_FAILURES: u32 = 2;
const FIRST_PAUSE: Duration = Duration::from_secs(15);
const LONGEST_PAUSE: Duration = Duration::from_secs(300);
const MAX_PEERS: usize = 1024;

fn pause_after(failures: u32) -> Option<Duration> {
    let doublings = failures.checked_sub(FREE_FAILURES + 1)?;
    Some((FIRST_PAUSE * 2u32.pow(doublings.min(8))).min(LONGEST_PAUSE))
}

#[derive(Debug)]
struct Waiting(Duration);

impl std::fmt::Display for Waiting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "did not answer lately, next attempt in {:?}", self.0)
    }
}

impl std::error::Error for Waiting {}

pub(super) struct Behaviour {
    /// Relays: without them this device cannot be reached, so they are always tried.
    always: HashSet<PeerId>,
    failed: HashMap<PeerId, (u32, Instant)>,
    connected: HashSet<PeerId>,
}

impl Behaviour {
    pub(super) fn new(always: HashSet<PeerId>) -> Self {
        Self {
            always,
            failed: HashMap::new(),
            connected: HashSet::new(),
        }
    }

    fn failure(&mut self, peer: PeerId, now: Instant) {
        // With no connection at all the fault is of our own network.
        if self.connected.is_empty() || self.always.contains(&peer) {
            return;
        }
        if self.failed.len() >= MAX_PEERS && !self.failed.contains_key(&peer) {
            self.failed
                .retain(|_, (_, at)| now.duration_since(*at) < LONGEST_PAUSE);
            if self.failed.len() >= MAX_PEERS {
                return;
            }
        }
        let entry = self.failed.entry(peer).or_insert((0, now));
        *entry = (entry.0.saturating_add(1), now);
    }

    fn wait(&self, peer: &PeerId, now: Instant) -> Option<Duration> {
        let (failures, at) = self.failed.get(peer)?;
        pause_after(*failures)?
            .checked_sub(now.duration_since(*at))
            .filter(|wait| !wait.is_zero())
    }
}

impl NetworkBehaviour for Behaviour {
    type ConnectionHandler = dummy::ConnectionHandler;
    type ToSwarm = Infallible;

    fn handle_pending_outbound_connection(
        &mut self,
        _: ConnectionId,
        peer: Option<PeerId>,
        _: &[Multiaddr],
        _: Endpoint,
    ) -> Result<Vec<Multiaddr>, ConnectionDenied> {
        match peer.and_then(|peer| self.wait(&peer, Instant::now())) {
            Some(wait) => Err(ConnectionDenied::new(Waiting(wait))),
            None => Ok(Vec::new()),
        }
    }

    fn handle_established_inbound_connection(
        &mut self,
        _: ConnectionId,
        _: PeerId,
        _: &Multiaddr,
        _: &Multiaddr,
    ) -> Result<THandler<Self>, ConnectionDenied> {
        Ok(dummy::ConnectionHandler)
    }

    fn handle_established_outbound_connection(
        &mut self,
        _: ConnectionId,
        _: PeerId,
        _: &Multiaddr,
        _: Endpoint,
        _: PortUse,
    ) -> Result<THandler<Self>, ConnectionDenied> {
        Ok(dummy::ConnectionHandler)
    }

    fn on_swarm_event(&mut self, event: FromSwarm) {
        match event {
            FromSwarm::ConnectionEstablished(event) => {
                self.connected.insert(event.peer_id);
                self.failed.remove(&event.peer_id);
            }
            FromSwarm::ConnectionClosed(event) if event.remaining_established == 0 => {
                self.connected.remove(&event.peer_id);
                if self.connected.is_empty() {
                    // Our network went away: on the next one everybody deserves a try.
                    self.failed.clear();
                }
            }
            FromSwarm::DialFailure(event) => {
                let tried = matches!(
                    event.error,
                    DialError::Transport(_)
                        | DialError::NoAddresses
                        | DialError::WrongPeerId { .. }
                );
                if let Some(peer) = event.peer_id.filter(|_| tried) {
                    self.failure(peer, Instant::now());
                }
            }
            _ => {}
        }
    }

    fn on_connection_handler_event(
        &mut self,
        _: PeerId,
        _: ConnectionId,
        event: THandlerOutEvent<Self>,
    ) {
        match event {}
    }

    fn poll(&mut self, _: &mut Context<'_>) -> Poll<ToSwarm<Self::ToSwarm, THandlerInEvent<Self>>> {
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absent_device_is_tried_less_and_less() {
        let (relay, absent) = (PeerId::random(), PeerId::random());
        let mut backoff = Behaviour::new(HashSet::from([relay]));
        let now = Instant::now();
        // Offline: nothing is learned about the others.
        for _ in 0..9 {
            backoff.failure(absent, now);
        }
        assert_eq!(backoff.wait(&absent, now), None);

        backoff.connected.insert(relay);
        let mut waits = Vec::new();
        for _ in 0..9 {
            backoff.failure(absent, now);
            backoff.failure(relay, now);
            waits.push(backoff.wait(&absent, now).map_or(0, |wait| wait.as_secs()));
        }
        assert_eq!(waits, [0, 0, 15, 30, 60, 120, 240, 300, 300]);
        assert_eq!(backoff.wait(&relay, now), None);
        assert_eq!(backoff.wait(&absent, now + LONGEST_PAUSE), None);
    }
}
