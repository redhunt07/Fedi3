/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Pending DHT record lookups.
//!
//! A lookup yields one event per record found, from this node's own store and
//! from the network. The first one can be forged or refer to another identity,
//! so a lookup goes on until a valid record arrives or the query ends.
use super::*;

pub(super) enum Lookup {
    Peer {
        peer_id: String,
        resp_tx: oneshot::Sender<Result<Option<PeerDiscoveryRecord>>>,
    },
    Did {
        did: String,
        resp_tx: oneshot::Sender<Result<Option<DidDiscoveryRecord>>>,
        /// Unsigned record of an old client, used only if no signed one exists.
        unsigned: Option<DidDiscoveryRecord>,
    },
    /// Collects the devices already announced for this account before
    /// announcing this one.
    OwnDevices { known: Option<DidDiscoveryRecord> },
}

pub(super) enum Progress {
    /// More records may follow, or nobody waits for this query.
    Waiting,
    /// The caller has its answer and the query can stop.
    Answered,
    /// The search for this account's devices is over.
    OwnDevices(Option<DidDiscoveryRecord>),
}

#[derive(Default)]
pub(super) struct Lookups(HashMap<kad::QueryId, Lookup>);

impl Lookups {
    pub(super) fn insert(&mut self, id: kad::QueryId, lookup: Lookup) {
        self.0.insert(id, lookup);
    }

    /// Forgets lookups whose caller stopped waiting.
    pub(super) fn drop_abandoned(&mut self) {
        self.0.retain(|_, lookup| match lookup {
            Lookup::Peer { resp_tx, .. } => !resp_tx.is_closed(),
            Lookup::Did { resp_tx, .. } => !resp_tx.is_closed(),
            Lookup::OwnDevices { .. } => true,
        });
    }

    pub(super) fn progress(
        &mut self,
        id: &kad::QueryId,
        value: Option<&[u8]>,
        last: bool,
        own_did: &str,
        now: i64,
    ) -> Progress {
        let Some(mut lookup) = self.0.remove(id) else {
            return Progress::Waiting;
        };
        if let Some(value) = value {
            lookup = match lookup.accept(value, own_did, now) {
                Some(lookup) => lookup,
                None => return Progress::Answered,
            };
        }
        if last {
            return lookup.finish();
        }
        self.0.insert(*id, lookup);
        Progress::Waiting
    }
}

impl Lookup {
    /// Handles one record. Returns `None` once the caller has been answered.
    fn accept(self, value: &[u8], own_did: &str, now: i64) -> Option<Self> {
        match self {
            Lookup::Peer { peer_id, resp_tx } => {
                match serde_json::from_slice::<PeerDiscoveryRecord>(value) {
                    Ok(rec) if rec.peer_id == peer_id && verify_peer_record(&rec, now) => {
                        let _ = resp_tx.send(Ok(Some(rec)));
                        None
                    }
                    _ => {
                        tracing::debug!(%peer_id, "ignoring invalid kad peer record");
                        Some(Lookup::Peer { peer_id, resp_tx })
                    }
                }
            }
            Lookup::Did {
                did,
                resp_tx,
                unsigned,
            } => {
                let rec = valid_did_record(value, &did, now);
                if rec.as_ref().is_some_and(|rec| rec.v >= 2) {
                    let _ = resp_tx.send(Ok(rec));
                    return None;
                }
                Some(Lookup::Did {
                    did,
                    resp_tx,
                    unsigned: unsigned.or(rec),
                })
            }
            Lookup::OwnDevices { known } => {
                // What is merged here gets signed with the account key: never
                // take devices from a record that key has not signed already.
                let rec = valid_did_record(value, own_did, now).filter(|rec| rec.v >= 2);
                Some(Lookup::OwnDevices {
                    known: match (known, rec) {
                        (Some(a), Some(b)) => Some(union_devices(a, b)),
                        (known, rec) => known.or(rec),
                    },
                })
            }
        }
    }

    fn finish(self) -> Progress {
        match self {
            Lookup::Peer { resp_tx, .. } => {
                let _ = resp_tx.send(Ok(None));
                Progress::Answered
            }
            Lookup::Did {
                resp_tx, unsigned, ..
            } => {
                let _ = resp_tx.send(Ok(unsigned));
                Progress::Answered
            }
            Lookup::OwnDevices { known } => Progress::OwnDevices(known),
        }
    }
}

/// A record about `did` with an intact signature. The DID is a digest of the
/// account key, so a signed record must carry the key it was derived from.
fn valid_did_record(value: &[u8], did: &str, now: i64) -> Option<DidDiscoveryRecord> {
    serde_json::from_slice::<DidDiscoveryRecord>(value)
        .ok()
        .filter(|rec| rec.did == did && verify_did_record(rec, now))
        .filter(|rec| {
            rec.v < 2 || crate::keys::did_from_public_key_pem(&rec.public_key_pem) == rec.did
        })
}

/// The newer record, with the devices only the older one knows.
fn union_devices(a: DidDiscoveryRecord, b: DidDiscoveryRecord) -> DidDiscoveryRecord {
    let (mut newer, older) = if a.updated_at_ms >= b.updated_at_ms {
        (a, b)
    } else {
        (b, a)
    };
    for device in older.peers {
        match newer.peers.iter_mut().find(|p| p.peer_id == device.peer_id) {
            Some(known) if known.last_seen_ms < device.last_seen_ms => *known = device,
            Some(_) => {}
            None => newer.peers.push(device),
        }
    }
    newer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> (String, String) {
        let private = fedi3_protocol::crypto::rsa_generate_private_pem().unwrap();
        let public = fedi3_protocol::crypto::rsa_public_pem(&private).unwrap();
        (private, crate::keys::did_from_public_key_pem(&public))
    }

    fn did_record(did: &str, device: &str, signer: Option<&str>) -> Vec<u8> {
        let now = now_ms();
        let mut rec = DidDiscoveryRecord {
            did: did.into(),
            actor: "https://relay.example/users/alice".into(),
            peers: vec![DidPeer {
                peer_id: device.into(),
                addrs: Vec::new(),
                last_seen_ms: now,
            }],
            updated_at_ms: now,
            expires_at_ms: 0,
            public_key_pem: String::new(),
            signature_b64: None,
            v: if signer.is_some() { 2 } else { 1 },
        };
        if let Some(key) = signer {
            sign_did_record(&mut rec, key).unwrap();
        }
        serde_json::to_vec(&rec).unwrap()
    }

    fn query_id() -> kad::QueryId {
        let peer = identity::Keypair::generate_ed25519().public().to_peer_id();
        discovery::private_kad(peer).get_record(kad_key_for_did("test"))
    }

    #[test]
    fn a_forged_record_does_not_end_the_lookup() {
        let (key, did) = account();
        let (attacker, _) = account();
        let (resp_tx, mut rx) = oneshot::channel();
        let id = query_id();
        let mut lookups = Lookups::default();
        lookups.insert(
            id,
            Lookup::Did {
                did: did.clone(),
                resp_tx,
                unsigned: None,
            },
        );
        for forged in [
            b"not json".to_vec(),
            did_record(&did, "unsigned", None),
            // Correctly signed, but with a key that is not the account's.
            did_record(&did, "attacker", Some(&attacker)),
        ] {
            assert!(matches!(
                lookups.progress(&id, Some(&forged), false, "", now_ms()),
                Progress::Waiting
            ));
            assert!(rx.try_recv().is_err());
        }
        let genuine = did_record(&did, "phone", Some(&key));
        assert!(matches!(
            lookups.progress(&id, Some(&genuine), false, "", now_ms()),
            Progress::Answered
        ));
        let found = rx.try_recv().unwrap().unwrap().unwrap();
        assert_eq!(found.peers[0].peer_id, "phone");
    }

    #[test]
    fn a_lookup_without_records_answers_when_the_query_ends() {
        let (resp_tx, mut rx) = oneshot::channel();
        let id = query_id();
        let mut lookups = Lookups::default();
        lookups.insert(
            id,
            Lookup::Peer {
                peer_id: "nobody".into(),
                resp_tx,
            },
        );
        lookups.progress(&id, None, true, "", now_ms());
        assert!(rx.try_recv().unwrap().unwrap().is_none());
    }

    #[test]
    fn announcing_a_device_keeps_the_ones_found_in_every_record() {
        let (key, did) = account();
        let (attacker, _) = account();
        let id = query_id();
        let mut lookups = Lookups::default();
        lookups.insert(id, Lookup::OwnDevices { known: None });
        for record in [
            // This node's own copy always comes first.
            did_record(&did, "phone", Some(&key)),
            did_record(&did, "laptop", Some(&key)),
            did_record(&did, "unsigned", None),
            did_record(&did, "attacker", Some(&attacker)),
        ] {
            lookups.progress(&id, Some(&record), false, &did, now_ms());
        }
        let Progress::OwnDevices(Some(known)) = lookups.progress(&id, None, true, &did, now_ms())
        else {
            panic!("the search should have ended with a record");
        };
        let mut devices: Vec<_> = known.peers.iter().map(|p| p.peer_id.as_str()).collect();
        devices.sort_unstable();
        assert_eq!(devices, ["laptop", "phone"]);
    }
}
