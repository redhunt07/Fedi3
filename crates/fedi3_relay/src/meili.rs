/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! Optional Meilisearch index.
use super::*;

#[derive(Clone)]
pub(super) struct MeiliSearch {
    pub(super) client: reqwest::Client,
    pub(super) base_url: String,
    pub(super) api_key: Option<String>,
    pub(super) notes_index: String,
    pub(super) users_index: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct MeiliNoteDoc {
    pub(super) id: String,
    pub(super) note_json: String,
    pub(super) content_text: String,
    pub(super) content_html: String,
    pub(super) tags: Vec<String>,
    pub(super) created_at_ms: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct MeiliUserDoc {
    pub(super) id: String,
    pub(super) username: String,
    pub(super) actor_url: String,
    pub(super) actor_json: Option<String>,
    pub(super) updated_at_ms: i64,
}

#[derive(Debug, serde::Deserialize)]
pub(super) struct MeiliSearchResponse<T> {
    pub(super) hits: Vec<T>,
    #[serde(default)]
    #[serde(rename = "estimatedTotalHits")]
    pub(super) estimated_total_hits: Option<u64>,
}

pub(super) enum MeiliItem {
    User(MeiliUserDoc),
    Note(MeiliNoteDoc),
    DeleteNotes(Vec<String>),
}

pub(super) struct MeiliIndexer {
    pub(super) tx: mpsc::Sender<MeiliItem>,
}

impl MeiliIndexer {
    pub(super) fn new(
        search: Arc<MeiliSearch>,
        batch_max: usize,
        flush_ms: u64,
        queue_max: usize,
    ) -> Self {
        let (tx, mut rx) = mpsc::channel(queue_max.max(16));
        let batch_max = batch_max.clamp(1, 500);
        let flush_ms = flush_ms.clamp(50, 5_000);
        tokio::spawn(async move {
            let mut users: Vec<MeiliUserDoc> = Vec::with_capacity(batch_max);
            let mut notes: Vec<MeiliNoteDoc> = Vec::with_capacity(batch_max);
            let mut ticker = tokio::time::interval(Duration::from_millis(flush_ms));
            loop {
                tokio::select! {
                    Some(item) = rx.recv() => {
                        match item {
                            MeiliItem::User(doc) => {
                                users.push(doc);
                                if users.len() >= batch_max {
                                    let _ = search.upsert_users(&users).await;
                                    users.clear();
                                }
                            }
                            MeiliItem::Note(doc) => {
                                notes.push(doc);
                                if notes.len() >= batch_max {
                                    let _ = search.upsert_notes(&notes).await;
                                    notes.clear();
                                }
                            }
                            MeiliItem::DeleteNotes(ids) => {
                                // Keep the order: a pending write must not follow the deletion.
                                let _ = search.upsert_notes(&notes).await;
                                notes.clear();
                                if let Err(e) = search.delete_notes(&ids).await {
                                    warn!("{e:#}");
                                }
                            }
                        }
                    }
                    _ = ticker.tick() => {
                        if !users.is_empty() {
                            let _ = search.upsert_users(&users).await;
                            users.clear();
                        }
                        if !notes.is_empty() {
                            let _ = search.upsert_notes(&notes).await;
                            notes.clear();
                        }
                    }
                }
            }
        });
        Self { tx }
    }

    pub(super) fn enqueue_user(&self, doc: MeiliUserDoc) {
        let _ = self.tx.try_send(MeiliItem::User(doc));
    }

    pub(super) fn enqueue_note(&self, doc: MeiliNoteDoc) {
        let _ = self.tx.try_send(MeiliItem::Note(doc));
    }

    pub(super) fn delete_notes(&self, ids: Vec<String>) {
        let _ = self.tx.try_send(MeiliItem::DeleteNotes(ids));
    }
}

impl MeiliSearch {
    pub(super) fn req(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let url = format!("{}/{}", self.base_url, path.trim_start_matches('/'));
        let mut builder = self.client.request(method, url);
        if let Some(key) = self.api_key.as_ref() {
            let bearer = format!("Bearer {key}");
            builder = builder
                .header("Authorization", bearer)
                .header("X-Meili-API-Key", key);
        }
        builder
    }

    pub(super) async fn is_healthy(&self) -> Result<()> {
        // Needs the key, unlike `/health`.
        let resp = self.req(reqwest::Method::GET, "/stats").send().await?;
        resp.error_for_status()?;
        Ok(())
    }

    pub(super) async fn ensure_indexes(&self) -> Result<()> {
        let notes_body = serde_json::json!({
            "uid": self.notes_index,
            "primaryKey": "id"
        });
        let users_body = serde_json::json!({
            "uid": self.users_index,
            "primaryKey": "id"
        });
        let resp = self
            .req(reqwest::Method::POST, "/indexes")
            .json(&notes_body)
            .send()
            .await?;
        if !resp.status().is_success() && resp.status().as_u16() != 409 {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili create notes index failed: {status} {body}");
        }
        let resp = self
            .req(reqwest::Method::POST, "/indexes")
            .json(&users_body)
            .send()
            .await?;
        if !resp.status().is_success() && resp.status().as_u16() != 409 {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili create users index failed: {status} {body}");
        }

        let notes_settings = serde_json::json!({
            "filterableAttributes": ["tags", "created_at_ms"],
            "sortableAttributes": ["created_at_ms"],
        });
        let users_settings = serde_json::json!({
            "filterableAttributes": ["username", "updated_at_ms"],
            "sortableAttributes": ["updated_at_ms"],
        });
        let resp = self
            .req(
                reqwest::Method::PATCH,
                &format!("/indexes/{}/settings", self.notes_index),
            )
            .json(&notes_settings)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili notes settings failed: {status} {body}");
        }
        let resp = self
            .req(
                reqwest::Method::PATCH,
                &format!("/indexes/{}/settings", self.users_index),
            )
            .json(&users_settings)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("meili users settings failed: {status} {body}");
        }
        Ok(())
    }

    pub(super) async fn upsert_notes(&self, docs: &[MeiliNoteDoc]) -> Result<()> {
        if docs.is_empty() {
            return Ok(());
        }
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents", self.notes_index),
            )
            .json(docs)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili upsert notes failed: {status} {body}");
        }
        Ok(())
    }

    pub(super) async fn delete_notes(&self, ids: &[String]) -> Result<()> {
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents/delete-batch", self.notes_index),
            )
            .json(ids)
            .send()
            .await?;
        anyhow::ensure!(
            resp.status().is_success(),
            "meili delete notes failed: {}",
            resp.status()
        );
        Ok(())
    }

    pub(super) async fn delete_all_notes(&self) -> Result<()> {
        let resp = self
            .req(
                reqwest::Method::DELETE,
                &format!("/indexes/{}/documents", self.notes_index),
            )
            .send()
            .await?;
        anyhow::ensure!(
            resp.status().is_success(),
            "meili delete all notes failed: {}",
            resp.status()
        );
        Ok(())
    }

    pub(super) async fn upsert_users(&self, docs: &[MeiliUserDoc]) -> Result<()> {
        if docs.is_empty() {
            return Ok(());
        }
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/documents", self.users_index),
            )
            .json(docs)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili upsert users failed: {status} {body}");
        }
        Ok(())
    }

    pub(super) async fn search_notes(
        &self,
        q: &str,
        tag: &str,
        limit: u32,
        cursor: Option<i64>,
        since: Option<i64>,
    ) -> Result<CollectionPage<String>> {
        let mut filters: Vec<String> = Vec::new();
        let tag_norm = tag.trim().trim_start_matches('#');
        if !tag_norm.is_empty() {
            filters.push(format!("tags = \"{}\"", escape_meili_filter(tag_norm)));
        }
        if let Some(since) = since {
            filters.push(format!("created_at_ms > {}", since));
        }
        if let Some(cur) = cursor {
            filters.push(format!("created_at_ms < {}", cur));
        }
        let filter = if filters.is_empty() {
            None
        } else {
            Some(filters.join(" AND "))
        };
        let body = serde_json::json!({
            "q": q,
            "limit": limit.clamp(1, 200),
            "filter": filter,
            "sort": ["created_at_ms:desc"]
        });
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/search", self.notes_index),
            )
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili search notes failed: {status} {body}");
        }
        let out: MeiliSearchResponse<MeiliNoteDoc> = resp.json().await?;
        let mut items = Vec::new();
        let mut last_created = None;
        for hit in out.hits {
            last_created = Some(hit.created_at_ms);
            items.push(hit.note_json);
        }
        let next = if items.len() as u32 == limit.clamp(1, 200) {
            last_created.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage {
            total: out.estimated_total_hits.unwrap_or(items.len() as u64),
            items,
            next,
        })
    }

    pub(super) async fn search_users(
        &self,
        q: &str,
        limit: u32,
        cursor: Option<i64>,
        base_template: &str,
    ) -> Result<CollectionPage<String>> {
        let mut filters: Vec<String> = Vec::new();
        if let Some(cur) = cursor {
            filters.push(format!("updated_at_ms < {}", cur));
        }
        let filter = if filters.is_empty() {
            None
        } else {
            Some(filters.join(" AND "))
        };
        let body = serde_json::json!({
            "q": q,
            "limit": limit.clamp(1, 200),
            "filter": filter,
            "sort": ["updated_at_ms:desc"]
        });
        let resp = self
            .req(
                reqwest::Method::POST,
                &format!("/indexes/{}/search", self.users_index),
            )
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("meili search users failed: {status} {body}");
        }
        let out: MeiliSearchResponse<MeiliUserDoc> = resp.json().await?;
        let mut items = Vec::new();
        let mut last_updated = None;
        for hit in out.hits {
            last_updated = Some(hit.updated_at_ms);
            if let Some(actor_json) = hit.actor_json {
                items.push(actor_json);
            } else {
                let stub = actor_stub_from_actor_url(&hit.username, &hit.actor_url, base_template);
                items.push(serde_json::to_string(&stub).unwrap_or_default());
            }
        }
        let next = if items.len() as u32 == limit.clamp(1, 200) {
            last_updated.map(|v| v.to_string())
        } else {
            None
        };
        Ok(CollectionPage {
            total: out.estimated_total_hits.unwrap_or(items.len() as u64),
            items,
            next,
        })
    }
}

impl AppState {
    pub(super) fn meili_index_user(&self, doc: MeiliUserDoc) {
        if let Some(indexer) = self.meili_indexer.as_ref() {
            indexer.enqueue_user(doc);
        }
    }

    pub(super) fn meili_index_note(&self, doc: MeiliNoteDoc) {
        if let Some(indexer) = self.meili_indexer.as_ref() {
            indexer.enqueue_note(doc);
        }
    }
}

pub(super) fn escape_meili_filter(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(super) async fn build_meili(
    cfg: &RelayConfig,
    _http: &reqwest::Client,
) -> Option<Arc<MeiliSearch>> {
    if cfg.search_backend != "meili" {
        return None;
    }
    let base_url = cfg.meili_url.as_ref()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(cfg.meili_timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let search = MeiliSearch {
        client,
        base_url: base_url.trim_end_matches('/').to_string(),
        api_key: cfg.meili_api_key.clone(),
        notes_index: cfg.meili_notes_index.clone(),
        users_index: cfg.meili_users_index.clone(),
    };
    if let Err(e) = search.ensure_indexes().await {
        error!("meili init failed: {e:#}");
        return None;
    }
    Some(Arc::new(search))
}

pub(super) fn meili_doc_id(raw: &str) -> String {
    token_hash_hex(raw)
}
