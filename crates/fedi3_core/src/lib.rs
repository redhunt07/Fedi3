/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

// Clippy allows for pre-existing stylistic lints across the crate (kept to avoid a broad
// cosmetic refactor; correctness lints remain enabled).
#![allow(
    clippy::manual_clamp,
    clippy::result_large_err,
    clippy::single_match,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::type_complexity,
    clippy::clone_on_copy,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::needless_as_bytes,
    clippy::needless_question_mark,
    clippy::new_without_default,
    clippy::identity_op,
    clippy::let_and_return,
    clippy::let_unit_value,
    clippy::if_same_then_else,
    clippy::double_must_use,
    clippy::needless_update,
    clippy::useless_borrows_in_formatting,
    clippy::redundant_pattern_matching,
    clippy::should_implement_trait,
    clippy::manual_dangling_ptr,
    clippy::manual_ignore_case_cmp
)]

use std::ffi::{c_char, CString};

mod account_changes;
pub mod account_sync;
pub mod ap;
mod catchup;
pub mod chat;
mod chat_delivery;
mod chat_groups;
pub mod chat_history;
pub mod chat_media;
pub mod client_auth;
pub mod conference;
pub mod contact_keys;
pub mod crypto_envelope;
pub mod delivery;
pub mod delivery_queue;
pub mod device_activity;
pub mod device_sync;
mod feeds;
pub mod ffi;
pub mod http_retry;
pub mod http_sig;
pub mod keys;
pub mod legacy_sync;
pub mod live;
pub mod live_record;
pub mod media_backend;
pub mod moderation;
pub mod muted_words;
pub mod net_metrics;
pub mod net_policy;
pub mod news;
pub mod note_record;
mod notifications;
pub mod object_fetch;
pub mod p2p;
pub mod p2p_sync;
mod people;
pub mod polls;
pub mod post_proof;
pub mod power;
pub mod pq;
pub mod pq_transport;
pub mod private_posts;
mod ranking;
pub mod relay_bridge;
pub mod relay_standby;
pub mod relay_sync;
pub mod runtime;
pub mod scheduled;
mod schema;
pub mod sfu;
pub mod social_db;
pub mod storage_gc;
pub mod story_seen;
pub mod sync_progress;
pub mod tunnel;
pub mod ui_events;
pub mod webrtc_p2p;

/// Minimal temp-dir helper for tests (no extra dependency needed).
#[doc(hidden)]
pub mod test_support {
    use std::path::{Path, PathBuf};

    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new(prefix: &str) -> Self {
            let mut b = [0u8; 8];
            use rand::Rng as _;
            rand::rand_core::UnwrapErr(rand::rngs::SysRng).fill_bytes(&mut b);
            let name = format!(
                "fedi3-test-{prefix}-{}-{}",
                std::process::id(),
                b.iter().map(|v| format!("{v:02x}")).collect::<String>()
            );
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[no_mangle]
pub extern "C" fn fedi3_core_version() -> *mut c_char {
    std::panic::catch_unwind(|| {
        CString::new(env!("CARGO_PKG_VERSION"))
            .unwrap_or_else(|_| CString::new("unknown").unwrap())
            .into_raw()
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn fedi3_core_string_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(CString::from_raw(ptr));
    }
}

/// Select one process provider even when the workspace enables both Rustls backends.
/// AWS-LC offers X25519MLKEM768 first and falls back to X25519 for older servers.
pub(crate) fn init_tls_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

#[cfg(test)]
mod tls_provider_tests {
    #[test]
    fn websocket_tls_builder_has_an_explicit_crypto_provider() {
        super::init_tls_provider();
        // tokio-tungstenite still calls the provider-less builder, which
        // panics without a process default: keep exercising that exact call.
        #[allow(deprecated)]
        let _ = rustls::ClientConfig::builder();
    }

    #[test]
    fn the_client_of_phones_is_built_with_the_bundled_roots() {
        super::init_tls_provider();
        fedi3_protocol::net::mozilla_roots(reqwest::Client::builder())
            .build()
            .unwrap();
    }

    #[test]
    fn tls_offers_the_hybrid_post_quantum_group_first() {
        super::init_tls_provider();
        let provider = rustls::crypto::CryptoProvider::get_default().unwrap();
        let groups: Vec<_> = provider.kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(groups[0], rustls::NamedGroup::X25519MLKEM768);
        assert!(groups.contains(&rustls::NamedGroup::X25519));
    }
}

mod forward_receipt;

mod webrtc_transport;
