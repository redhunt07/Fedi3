/*
 * SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
 * SPDX-License-Identifier: AGPL-3.0-only
 */

//! What the devices of a group agree on: who is in it, with which role, and its settings.
//!
//! There is no server that holds a group. Every member keeps a copy, and the copies meet in
//! [`SocialDb::merge_chat_group`]: each entry has the time of its last change, the newest
//! one wins, and only who had the right to make a change can bring it.
use super::*;
use std::collections::{BTreeMap, HashMap};

pub const OWNER: &str = "owner";
pub const ADMIN: &str = "admin";
pub const MEMBER: &str = "member";

fn yes() -> bool {
    true
}

/// What the members who are neither owner nor administrators may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GroupRules {
    #[serde(default = "yes")]
    pub send: bool,
    #[serde(default = "yes")]
    pub add: bool,
    #[serde(default = "yes")]
    pub info: bool,
    #[serde(default)]
    pub pin: bool,
}

impl Default for GroupRules {
    fn default() -> Self {
        Self {
            send: true,
            add: true,
            info: true,
            pin: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GroupMember {
    pub actor: String,
    pub role: String,
    /// Last change of this entry. 0 when this device does not know it.
    #[serde(default)]
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FormerMember {
    pub actor: String,
    #[serde(default)]
    pub at: i64,
    /// Somebody else removed them: an invitation link does not let them in again.
    #[serde(default)]
    pub removed: bool,
}

/// The copy of a group that one device holds.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GroupState {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub about: String,
    /// An attachment, as in a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<serde_json::Value>,
    #[serde(default)]
    pub info_at: i64,
    #[serde(default)]
    pub rules: GroupRules,
    #[serde(default)]
    pub rules_at: i64,
    /// Secret of the invitation link.
    #[serde(default)]
    pub invite: String,
    #[serde(default)]
    pub invite_at: i64,
    /// This device saw who created the group or who was given it. Otherwise the owner is
    /// the best guess, and the older one of two guesses is kept.
    #[serde(default)]
    pub owner_known: bool,
    #[serde(default)]
    pub owner_since: i64,
    #[serde(default)]
    pub members: Vec<GroupMember>,
    #[serde(default)]
    pub former: Vec<FormerMember>,
}

impl GroupState {
    pub fn role(&self, actor: &str) -> Option<&str> {
        let actor = actor.trim_end_matches('/');
        self.members
            .iter()
            .find(|m| m.actor.trim_end_matches('/') == actor)
            .map(|m| m.role.as_str())
    }

    pub fn owner(&self) -> Option<&str> {
        self.members
            .iter()
            .find(|m| m.role == OWNER)
            .map(|m| m.actor.as_str())
    }

    pub fn manages(&self, actor: &str) -> bool {
        matches!(self.role(actor), Some(OWNER | ADMIN))
    }

    /// Whether `actor` is in the group and may do what `rule` opens to everybody. Without
    /// a known owner everybody may: otherwise nobody could.
    pub fn allows(&self, actor: &str, rule: impl Fn(&GroupRules) -> bool) -> bool {
        self.role(actor).is_some()
            && (self.manages(actor) || self.owner().is_none() || rule(&self.rules))
    }

    /// Whether `actor` may take `target` out of the group.
    pub fn may_remove(&self, actor: &str, target: &str) -> bool {
        if actor.trim_end_matches('/') == target.trim_end_matches('/') {
            return true;
        }
        match self.role(actor) {
            Some(OWNER) => true,
            Some(ADMIN) => !self.manages(target),
            Some(_) => self.owner().is_none(),
            None => false,
        }
    }

    /// What two devices compare: everything that people see, without the times.
    fn visible(&self) -> serde_json::Value {
        let members: BTreeMap<&str, &str> = self
            .members
            .iter()
            .map(|m| (m.actor.as_str(), m.role.as_str()))
            .collect();
        serde_json::json!([
            members,
            self.title,
            self.about,
            self.photo,
            self.rules,
            self.invite,
            self.owner_known
        ])
    }

    fn clean(&self) -> Self {
        let mut out = self.clone();
        for member in &mut out.members {
            member.actor = member.actor.trim().trim_end_matches('/').to_string();
            if !matches!(member.role.as_str(), OWNER | ADMIN) {
                member.role = MEMBER.to_string();
            }
        }
        for member in &mut out.former {
            member.actor = member.actor.trim().trim_end_matches('/').to_string();
        }
        out.members.retain(|m| !m.actor.is_empty());
        out.former.retain(|m| !m.actor.is_empty());
        out
    }
}

/// What [`SocialDb::merge_chat_group`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupMerge {
    /// This device learned something.
    pub changed: bool,
    /// The sender lacks something that this device knows.
    pub differs: bool,
}

/// Joins `theirs`, sent by `sender`, to `mine`. `trusted` is for another device of this
/// account, which already checked what it stored.
fn merge(mine: &GroupState, theirs: &GroupState, sender: &str, trusted: bool) -> GroupState {
    let sender = sender.trim_end_matches('/');
    let mut out = mine.clone();
    let owner = mine.owner().map(str::to_string);
    let their_owner = theirs.owner().map(str::to_string);
    // Of two guesses about the owner everybody keeps the same one.
    let better_owner = !mine.owner_known
        && their_owner.is_some()
        && (theirs.owner_known
            || owner.is_none()
            || (theirs.owner_since, &their_owner) < (mine.owner_since, &owner));
    let from_owner = owner.as_deref() == Some(sender);
    let decides = trusted || from_owner || better_owner;
    let admin = decides || mine.manages(sender);
    let adds = admin || mine.allows(sender, |r| r.add);
    let edits = admin || mine.allows(sender, |r| r.info);

    let mut members: BTreeMap<String, GroupMember> = mine
        .members
        .iter()
        .map(|m| (m.actor.clone(), m.clone()))
        .collect();
    let mut former: HashMap<String, FormerMember> = mine
        .former
        .iter()
        .map(|m| (m.actor.clone(), m.clone()))
        .collect();
    for theirs in &theirs.members {
        if let Some(known) = members.get_mut(&theirs.actor) {
            if decides && theirs.at >= known.at {
                *known = theirs.clone();
            }
            continue;
        }
        let gone = former.get(&theirs.actor).map(|f| f.at);
        if adds && gone.is_none_or(|at| theirs.at > at) {
            former.remove(&theirs.actor);
            let mut member = theirs.clone();
            if !decides {
                // Only the owner gives roles: theirs will say it.
                member.role = MEMBER.to_string();
            }
            members.insert(member.actor.clone(), member);
        }
    }
    for gone in &theirs.former {
        match members.get(&gone.actor) {
            Some(known) => {
                let allowed = decides || gone.actor == sender || (admin && known.role == MEMBER);
                if gone.at < known.at || !allowed {
                    continue;
                }
                members.remove(&gone.actor);
            }
            None if !admin => continue,
            None => {}
        }
        let newer = former.get(&gone.actor).is_none_or(|f| gone.at > f.at);
        if newer {
            former.insert(gone.actor.clone(), gone.clone());
        }
    }
    if decides && their_owner.is_some() {
        out.owner_known = mine.owner_known || theirs.owner_known;
        out.owner_since = theirs.owner_since;
        // One owner, also when the two lists crossed.
        for member in members.values_mut() {
            if Some(&member.actor) == their_owner.as_ref() {
                member.role = OWNER.to_string();
            } else if member.role == OWNER {
                member.role = MEMBER.to_string();
            }
        }
    }
    if edits && (theirs.info_at > mine.info_at || (decides && theirs.info_at == mine.info_at)) {
        out.title = theirs.title.clone().or(out.title);
        out.about = theirs.about.clone();
        out.photo = theirs.photo.clone();
        out.info_at = theirs.info_at;
    } else if mine.title.is_none() {
        out.title = theirs.title.clone();
    }
    if admin && theirs.rules_at > mine.rules_at {
        out.rules = theirs.rules;
        out.rules_at = theirs.rules_at;
    }
    if adds && theirs.invite_at > mine.invite_at {
        out.invite = theirs.invite.clone();
        out.invite_at = theirs.invite_at;
    }
    out.members = members.into_values().collect();
    out.former = former.into_values().collect();
    out
}

fn load(conn: &Connection, thread_id: &str) -> Result<Option<GroupState>> {
    let Some((kind, title)) = conn
        .query_row(
            "SELECT kind, title FROM chat_threads WHERE thread_id=?1",
            [thread_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()?
    else {
        return Ok(None);
    };
    if kind != "group" {
        return Ok(None);
    }
    let mut state = conn
        .query_row(
            "SELECT about, photo_json, info_at_ms, rules_json, rules_at_ms, invite, invite_at_ms,
                    owner_known, owner_since_ms FROM chat_groups WHERE thread_id=?1",
            [thread_id],
            |r| {
                let json = |i: usize| -> rusqlite::Result<Option<serde_json::Value>> {
                    Ok(r.get::<_, Option<String>>(i)?
                        .and_then(|raw| serde_json::from_str(&raw).ok()))
                };
                Ok(GroupState {
                    about: r.get(0)?,
                    photo: json(1)?,
                    info_at: r.get(2)?,
                    rules: json(3)?
                        .and_then(|v| serde_json::from_value(v).ok())
                        .unwrap_or_default(),
                    rules_at: r.get(4)?,
                    invite: r.get(5)?,
                    invite_at: r.get(6)?,
                    owner_known: r.get(7)?,
                    owner_since: r.get(8)?,
                    ..Default::default()
                })
            },
        )
        .optional()?
        .unwrap_or(GroupState {
            owner_since: i64::MAX,
            ..Default::default()
        });
    state.thread_id = thread_id.to_string();
    state.title = title.filter(|t| !t.trim().is_empty());
    state.members = conn
        .prepare(
            "SELECT actor_id, role, changed_at_ms FROM chat_members
             WHERE thread_id=?1 ORDER BY added_at_ms, actor_id",
        )?
        .query_map([thread_id], |r| {
            Ok(GroupMember {
                actor: r.get::<_, String>(0)?.trim_end_matches('/').to_string(),
                role: r.get(1)?,
                at: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    state.former = conn
        .prepare(
            "SELECT actor_id, left_at_ms, removed FROM chat_former_members WHERE thread_id=?1",
        )?
        .query_map([thread_id], |r| {
            Ok(FormerMember {
                actor: r.get(0)?,
                at: r.get(1)?,
                removed: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(state))
}

fn save(conn: &Connection, old: &GroupState, new: &GroupState) -> Result<()> {
    let id = &new.thread_id;
    if old.title != new.title {
        conn.execute(
            "UPDATE chat_threads SET title=?2 WHERE thread_id=?1",
            params![id, new.title],
        )?;
    }
    conn.execute(
        "INSERT OR REPLACE INTO chat_groups(thread_id, about, photo_json, info_at_ms, rules_json,
           rules_at_ms, invite, invite_at_ms, owner_known, owner_since_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            new.about,
            new.photo.as_ref().map(ToString::to_string),
            new.info_at,
            serde_json::to_string(&new.rules)?,
            new.rules_at,
            new.invite,
            new.invite_at,
            new.owner_known,
            new.owner_since
        ],
    )?;
    for member in &new.members {
        if old.members.contains(member) {
            continue;
        }
        conn.execute(
            "INSERT INTO chat_members(thread_id, actor_id, role, added_at_ms, changed_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(thread_id, actor_id)
             DO UPDATE SET role=excluded.role, changed_at_ms=excluded.changed_at_ms",
            params![id, member.actor, member.role, now_ms(), member.at],
        )?;
    }
    for member in &old.members {
        if new.role(&member.actor).is_none() {
            conn.execute(
                "DELETE FROM chat_members WHERE thread_id=?1 AND RTRIM(actor_id, '/')=?2",
                params![id, member.actor],
            )?;
        }
    }
    if old.former != new.former {
        conn.execute("DELETE FROM chat_former_members WHERE thread_id=?1", [id])?;
        for gone in &new.former {
            conn.execute(
                "INSERT OR REPLACE INTO chat_former_members(thread_id, actor_id, left_at_ms, removed)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, gone.actor, gone.at, gone.removed],
            )?;
        }
    }
    Ok(())
}

impl SocialDb {
    /// This device's copy of a group, `None` for anything else than a group.
    pub fn chat_group(&self, thread_id: &str) -> Result<Option<GroupState>> {
        load(&*self.connect()?, thread_id)
    }

    /// Changes this device's copy of a group. The caller checked who makes the change.
    pub fn change_chat_group(
        &self,
        thread_id: &str,
        change: impl FnOnce(&mut GroupState),
    ) -> Result<Option<GroupState>> {
        let mut conn = self.connect()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let Some(old) = load(&tx, thread_id)? else {
            return Ok(None);
        };
        let mut new = old.clone();
        change(&mut new);
        save(&tx, &old, &new)?;
        tx.commit()?;
        Ok(Some(new))
    }

    /// Joins the copy of another device to this one.
    pub fn merge_chat_group(
        &self,
        thread_id: &str,
        theirs: &GroupState,
        sender: &str,
        trusted: bool,
    ) -> Result<GroupMerge> {
        let theirs = theirs.clean();
        let mut changed = false;
        let merged = self.change_chat_group(thread_id, |state| {
            let merged = merge(state, &theirs, sender, trusted);
            changed = merged.visible() != state.visible();
            *state = merged;
        })?;
        Ok(GroupMerge {
            changed,
            differs: merged.is_some_and(|m| m.visible() != theirs.visible()),
        })
    }

    /// The groups and communities of this device.
    pub fn list_group_ids(&self) -> Result<Vec<String>> {
        let conn = self.connect()?;
        let mut stmt = conn.prepare("SELECT thread_id FROM chat_threads WHERE kind='group'")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>().map_err(Into::into)
    }
}

impl GroupState {
    fn time_of(&self, actor: &str) -> i64 {
        let members = self.members.iter().map(|m| (&m.actor, m.at));
        let former = self.former.iter().map(|m| (&m.actor, m.at));
        members
            .chain(former)
            .filter(|(known, _)| *known == actor)
            .map(|(_, at)| at)
            .max()
            .unwrap_or(0)
    }

    /// A time for a change made now that wins over what is already known.
    pub fn later(&self, actor: &str) -> i64 {
        now_ms().max(self.time_of(actor) + 1)
    }

    /// Adds somebody or changes their role. An entry that is newer stays.
    pub fn set_member(&mut self, actor: &str, role: &str, at: i64) {
        let actor = actor.trim().trim_end_matches('/');
        if actor.is_empty() || at < self.time_of(actor) {
            return;
        }
        self.former.retain(|m| m.actor != actor);
        let entry = GroupMember {
            actor: actor.to_string(),
            role: role.to_string(),
            at,
        };
        match self.members.iter_mut().find(|m| m.actor == actor) {
            Some(known) => *known = entry,
            None => self.members.push(entry),
        }
    }

    pub fn drop_member(&mut self, actor: &str, at: i64, removed: bool) {
        let actor = actor.trim().trim_end_matches('/');
        if actor.is_empty() || at < self.time_of(actor) {
            return;
        }
        self.members.retain(|m| m.actor != actor);
        self.former.retain(|m| m.actor != actor);
        self.former.push(FormerMember {
            actor: actor.to_string(),
            at,
            removed,
        });
    }

    /// Makes `actor` the only owner. Who was it before stays as an administrator.
    pub fn set_owner(&mut self, actor: &str, known: bool, at: i64) {
        let actor = actor.trim_end_matches('/').to_string();
        for member in &mut self.members {
            if member.actor == actor {
                member.role = OWNER.to_string();
                member.at = member.at.max(at);
            } else if member.role == OWNER {
                member.role = ADMIN.to_string();
                member.at = member.at.max(at);
            }
        }
        self.owner_known = known;
        self.owner_since = at;
    }

    /// Who takes the group when its owner goes: the first administrator, or the first
    /// member. The same on every device.
    pub fn successor(&self, leaving: &str) -> Option<String> {
        let leaving = leaving.trim_end_matches('/');
        self.members
            .iter()
            .filter(|m| m.actor != leaving)
            .min_by_key(|m| (m.role != ADMIN, m.at, m.actor.clone()))
            .map(|m| m.actor.clone())
    }
}

/// Groups made before their devices agreed on them: the roles were lost at every change of
/// the members, and each device believed something else. The history tells who created the
/// group and who left it.
pub(super) fn adopt_old_groups(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let claimed = tx.execute(
        "INSERT OR IGNORE INTO local_meta(key, value) VALUES ('chat_groups_v1', '1')",
        [],
    )?;
    if claimed == 1 {
        let groups: Vec<String> = tx
            .prepare("SELECT thread_id FROM chat_threads WHERE kind='group'")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for thread in groups {
            if let Some(old) = load(&tx, &thread)? {
                let new = adopt(&tx, &old)?;
                save(&tx, &old, &new)?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn adopt(conn: &Connection, old: &GroupState) -> Result<GroupState> {
    let mut group = old.clone();
    let notices: Vec<(String, i64, String)> = conn
        .prepare(
            "SELECT sender_actor, created_at_ms, body_json FROM chat_messages
             WHERE thread_id=?1 AND json_extract(body_json, '$.op')='system' ORDER BY rowid",
        )?
        .query_map([&old.thread_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut creator = None;
    let mut joined: HashMap<String, i64> = HashMap::new();
    let mut left: HashMap<String, (i64, bool)> = HashMap::new();
    for (sender, at, body) in &notices {
        let body: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
        let list = |key: &str| {
            body[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .map(|v| v.trim_end_matches('/').to_string())
                .collect::<Vec<_>>()
        };
        let sender = sender.trim_end_matches('/');
        match body["action"].as_str().unwrap_or("") {
            action @ ("create_group" | "add_member") => {
                if action == "create_group" && creator.is_none() {
                    creator = Some((sender.to_string(), *at));
                }
                for actor in list("members").into_iter().chain(list("targets")) {
                    let known = joined.entry(actor).or_insert(*at);
                    *known = (*known).max(*at);
                }
            }
            "rename" => group.info_at = group.info_at.max(*at),
            "leave" => {
                left.insert(sender.to_string(), (*at, false));
            }
            "remove_member" => {
                for actor in list("targets") {
                    let removed = actor != sender;
                    left.insert(actor, (*at, removed));
                }
            }
            _ => {}
        }
    }
    for member in &mut group.members {
        member.at = joined.get(&member.actor).copied().unwrap_or(0);
    }
    for (actor, (at, removed)) in left {
        if group.role(&actor).is_none() {
            group.drop_member(&actor, at, removed);
        }
    }
    match creator {
        Some((actor, at)) if group.role(&actor).is_some() => {
            // The others that are marked as owners only opened the group here.
            for member in group.members.iter_mut().filter(|m| m.role == OWNER) {
                member.role = MEMBER.to_string();
            }
            group.set_owner(&actor, true, at);
            for member in group.members.iter_mut().filter(|m| m.actor == actor) {
                member.at = at;
            }
        }
        created => {
            let first: Option<(String, i64)> = conn
                .query_row(
                    "SELECT RTRIM(sender_actor, '/'), created_at_ms FROM chat_messages
                     WHERE thread_id=?1 ORDER BY created_at_ms LIMIT 1",
                    [&old.thread_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let owner = group.owner().map(str::to_string);
            group.owner_since = match (&owner, &first, &created) {
                // The creator left: who took their place is a guess, as old as the group.
                (_, _, Some((_, at))) => *at,
                (Some(owner), Some((sender, at)), _) if sender == owner => *at,
                (Some(_), Some(_), _) => {
                    // A group that arrived with a message of somebody else.
                    for member in group.members.iter_mut().filter(|m| m.role == OWNER) {
                        member.role = MEMBER.to_string();
                    }
                    i64::MAX
                }
                _ => i64::MAX,
            };
        }
    }
    Ok(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNA: &str = "https://a.test/users/anna";
    const BRUNO: &str = "https://b.test/users/bruno";
    const CARLA: &str = "https://c.test/users/carla";
    const DARIO: &str = "https://d.test/users/dario";

    fn group(owner: Option<&str>, members: &[(&str, &str, i64)]) -> GroupState {
        GroupState {
            owner_known: owner.is_some(),
            owner_since: if owner.is_some() { 1 } else { i64::MAX },
            members: members
                .iter()
                .map(|(actor, role, at)| GroupMember {
                    actor: actor.to_string(),
                    role: role.to_string(),
                    at: *at,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn names(group: &GroupState) -> Vec<(&str, &str)> {
        let mut out: Vec<_> = group
            .members
            .iter()
            .map(|m| (m.actor.as_str(), m.role.as_str()))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_member_who_missed_the_start_learns_everybody_from_anybody() {
        let full = group(
            Some(ANNA),
            &[(ANNA, OWNER, 1), (BRUNO, ADMIN, 5), (CARLA, MEMBER, 1)],
        );
        // Carla only ever saw a message of Bruno.
        let mine = group(None, &[(BRUNO, MEMBER, 0), (CARLA, MEMBER, 0)]);
        let merged = merge(&mine, &full, BRUNO, false);
        assert_eq!(names(&merged), names(&full));
        assert!(merged.owner_known);
        // What she says does not take anything from the others.
        assert_eq!(names(&merge(&full, &mine, CARLA, false)), names(&full));
    }

    #[test]
    fn only_the_owner_gives_roles_and_a_member_cannot_take_the_group() {
        let mine = group(
            Some(ANNA),
            &[(ANNA, OWNER, 1), (BRUNO, MEMBER, 1), (CARLA, MEMBER, 1)],
        );
        let mut forged = mine.clone();
        forged.set_owner(BRUNO, true, 99);
        forged.drop_member(CARLA, 99, true);
        forged.rules = GroupRules {
            send: false,
            ..Default::default()
        };
        forged.rules_at = 99;
        let merged = merge(&mine, &forged, BRUNO, false);
        assert_eq!(names(&merged), names(&mine));
        assert!(merged.rules.send);

        let mut promoted = mine.clone();
        promoted.set_member(BRUNO, ADMIN, 50);
        let merged = merge(&mine, &promoted, ANNA, false);
        assert_eq!(merged.role(BRUNO), Some(ADMIN));
        // Now he removes people, but not the owner.
        let mut removed = merged.clone();
        removed.drop_member(CARLA, 60, true);
        removed.drop_member(ANNA, 60, true);
        let merged = merge(&merged, &removed, BRUNO, false);
        assert_eq!(names(&merged), [(ANNA, OWNER), (BRUNO, ADMIN)]);
    }

    #[test]
    fn an_old_copy_does_not_bring_back_who_was_removed() {
        let old = group(
            Some(ANNA),
            &[(ANNA, OWNER, 1), (BRUNO, MEMBER, 1), (CARLA, MEMBER, 1)],
        );
        let mut mine = old.clone();
        mine.drop_member(CARLA, 10, true);
        assert_eq!(merge(&mine, &old, BRUNO, false).role(CARLA), None);
        // Added again later, she is back.
        let mut again = old.clone();
        again.set_member(CARLA, MEMBER, 20);
        let merged = merge(&mine, &again, BRUNO, false);
        assert_eq!(merged.role(CARLA), Some(MEMBER));
        assert!(merged.former.is_empty());
    }

    #[test]
    fn members_invite_only_while_the_rules_let_them() {
        let mut mine = group(Some(ANNA), &[(ANNA, OWNER, 1), (BRUNO, MEMBER, 1)]);
        let mut more = mine.clone();
        more.set_member(DARIO, ADMIN, 5);
        assert_eq!(merge(&mine, &more, BRUNO, false).role(DARIO), Some(MEMBER));
        mine.rules.add = false;
        assert_eq!(merge(&mine, &more, BRUNO, false).role(DARIO), None);
        assert_eq!(merge(&mine, &more, CARLA, false).role(DARIO), None);
        assert_eq!(merge(&mine, &more, ANNA, false).role(DARIO), Some(ADMIN));
    }

    #[test]
    fn two_guesses_about_the_owner_end_in_the_same_one() {
        let guess = |owner: &str, since: i64| {
            let mut g = group(None, &[(ANNA, MEMBER, 0), (BRUNO, MEMBER, 0)]);
            g.set_owner(owner, false, since);
            g
        };
        let (a, b) = (guess(ANNA, 10), guess(BRUNO, 20));
        assert_eq!(merge(&a, &b, BRUNO, false).owner(), Some(ANNA));
        assert_eq!(merge(&b, &a, ANNA, false).owner(), Some(ANNA));
        let (a, b) = (guess(ANNA, 10), guess(BRUNO, 10));
        assert_eq!(merge(&a, &b, BRUNO, false).owner(), Some(ANNA));
        assert_eq!(merge(&b, &a, ANNA, false).owner(), Some(ANNA));
    }

    fn database(name: &str) -> (crate::test_support::TempDir, SocialDb) {
        let dir = crate::test_support::TempDir::new(name);
        let db = SocialDb::open(dir.path().join("social.db")).unwrap();
        (dir, db)
    }

    fn notice(db: &SocialDb, id: &str, sender: &str, at: i64, body: serde_json::Value) {
        db.insert_chat_message(&ChatMessage {
            message_id: id.into(),
            thread_id: "g".into(),
            sender_actor: sender.into(),
            sender_device: String::new(),
            created_at_ms: at,
            edited_at_ms: None,
            deleted: false,
            body_json: body.to_string(),
        })
        .unwrap();
    }

    fn adopt_again(db: &SocialDb) -> GroupState {
        let mut conn = db.connect().unwrap();
        conn.execute("DELETE FROM local_meta WHERE key='chat_groups_v1'", [])
            .unwrap();
        adopt_old_groups(&mut conn).unwrap();
        db.chat_group("g").unwrap().unwrap()
    }

    /// As found in a real group: nobody was its owner any more.
    #[test]
    fn a_group_that_lost_its_roles_gets_its_creator_back() {
        let (_dir, db) = database("group-adopt");
        db.create_chat_thread("g", "group", Some("Team")).unwrap();
        for actor in [ANNA, BRUNO, CARLA] {
            db.upsert_chat_member("g", actor, "member").unwrap();
        }
        notice(
            &db,
            "1",
            ANNA,
            100,
            serde_json::json!({"op":"system","action":"create_group","members":[ANNA,BRUNO,CARLA,DARIO]}),
        );
        notice(
            &db,
            "2",
            ANNA,
            200,
            serde_json::json!({"op":"system","action":"remove_member","targets":[DARIO]}),
        );
        let group = adopt_again(&db);
        assert_eq!(
            names(&group),
            [(ANNA, OWNER), (BRUNO, MEMBER), (CARLA, MEMBER)]
        );
        assert!(group.owner_known);
        assert!(group.members.iter().all(|m| m.at == 100));
        assert_eq!(group.former[0].actor, DARIO);
        assert!(group.former[0].removed);
    }

    #[test]
    fn who_only_received_a_message_is_not_the_owner() {
        let (_dir, db) = database("group-adopt-guess");
        db.create_chat_thread("g", "group", None).unwrap();
        db.upsert_chat_member("g", ANNA, "member").unwrap();
        db.upsert_chat_member("g", BRUNO, "owner").unwrap();
        notice(
            &db,
            "1",
            ANNA,
            100,
            serde_json::json!({"op":"message","text":"hi"}),
        );
        assert_eq!(adopt_again(&db).owner(), None);
        // The one who wrote first probably made it.
        db.upsert_chat_member("g", ANNA, "owner").unwrap();
        let group = adopt_again(&db);
        assert_eq!((group.owner(), group.owner_known), (Some(ANNA), false));
        assert_eq!(group.owner_since, 100);
    }
}
