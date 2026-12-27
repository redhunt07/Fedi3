/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Records a video message for the app on the computers, where the WebRTC
//! library of the app captures the camera but cannot write a file.
//!
//! The app sends camera and microphone to this process with a connection that
//! never leaves the device, and [`LiveRecorder`] writes what arrives.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use rtc::peer_connection::transport::RTCIceCandidateInit;
use tokio::sync::Mutex;

use crate::live_record::{remove_dir, LiveRecorder, MediaTap};
use crate::sfu::{SfuConfig, SfuHost};

/// Name of the app in its own connection.
const APP: &str = "app";

struct Session {
    sfu: SfuHost,
    recorder: Arc<LiveRecorder>,
    dir: PathBuf,
}

impl Session {
    async fn close(&self) {
        self.sfu.set_tap(None);
        self.sfu.close().await;
        remove_dir(&self.dir);
    }
}

/// The video message being recorded: there is one camera, so there is one.
pub struct NoteRecorder {
    dir: PathBuf,
    session: Mutex<Option<Session>>,
}

impl NoteRecorder {
    /// Records into `dir`. What an earlier process left there is deleted: it
    /// is not encrypted.
    pub fn new(dir: PathBuf) -> Self {
        remove_dir(&dir);
        Self {
            dir,
            session: Mutex::new(None),
        }
    }

    /// Prepares a recording and returns the offer for the app. A recording that
    /// the app abandoned is thrown away.
    pub async fn start(&self) -> Result<String> {
        let mut guard = self.session.lock().await;
        if let Some(abandoned) = guard.take() {
            abandoned.close().await;
        }
        let dir = self.dir.join(crate::chat::random_id());
        let recorder = Arc::new(LiveRecorder::single(dir.clone())?);
        // No servers: both ends are on this device.
        let sfu = SfuHost::new(SfuConfig {
            ice_servers: Vec::new(),
            bind_addrs: vec!["0.0.0.0:0".to_string()],
        });
        let session = Session { sfu, recorder, dir };
        let joined = match session.sfu.join(APP).await {
            Ok(joined) => joined,
            Err(error) => {
                session.close().await;
                return Err(error);
            }
        };
        *guard = Some(session);
        Ok(joined.offer.sdp)
    }

    /// Applies the answer of the app and returns the addresses of this end.
    pub async fn answer(&self, sdp: String) -> Result<Vec<RTCIceCandidateInit>> {
        let guard = self.session.lock().await;
        let session = guard
            .as_ref()
            .ok_or_else(|| anyhow!("no recording in progress"))?;
        session.sfu.apply_answer(APP, sdp, None).await?;
        Ok(session.sfu.take_candidates(APP))
    }

    /// Begins to write. The app says when: a microphone can take a second to
    /// open, and what comes before is not part of the message.
    pub async fn record(&self) -> Result<()> {
        let guard = self.session.lock().await;
        let session = guard
            .as_ref()
            .ok_or_else(|| anyhow!("no recording in progress"))?;
        let tap: Arc<dyn MediaTap> = session.recorder.clone();
        session.sfu.set_tap(Some((APP.to_string(), tap)));
        Ok(())
    }

    /// Ends the recording and returns the WebM file, or `None` when no picture
    /// arrived. Nothing stays on the disk.
    pub async fn finish(&self) -> Result<Option<Vec<u8>>> {
        let Some(session) = self.session.lock().await.take() else {
            return Err(anyhow!("no recording in progress"));
        };
        let recording = session.recorder.finish();
        let file = recording
            .parts
            .first()
            .map(|part| std::fs::read(&part.path));
        session.close().await;
        Ok(file.transpose()?)
    }

    /// Throws the recording away.
    pub async fn cancel(&self) {
        if let Some(session) = self.session.lock().await.take() {
            session.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_recording_without_a_picture_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("fedi3-note-{}", crate::chat::random_id()));
        std::fs::create_dir_all(dir.join("left-behind")).unwrap();
        let notes = NoteRecorder::new(dir.clone());
        assert!(!dir.exists());

        assert!(notes.record().await.is_err());
        assert!(notes.finish().await.is_err());
        let first = notes.start().await.unwrap();
        assert!(first.contains("m=video") && first.contains("m=audio"));
        // The app was closed and starts again.
        notes.start().await.unwrap();
        notes.record().await.unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(notes.finish().await.unwrap(), None);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        remove_dir(&dir);
    }
}
