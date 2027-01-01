//! Database rows to API shapes, shared by the GraphQL resolvers and the REST reads.
//!
//! Everyone sees a pending emote in a set unless it is private (ADR 0092). A private one nobody
//! approved shows to its owner, the set's owner, editors and account editors, and moderators
//! (`emotes.review`). Rejected, taken-down and deleted emotes are never shown.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, SecondsFormat, Utc};
use cyex_tv_db::reads::{self, EmoteRow, MemberRow, Summary};
use cyex_tv_db::sets::Set;
use cyex_tv_db::{DbResult, channels, editors, ids, sets};
use cyex_tv_shared::model::{
    AccountSummary, Channel, Emote, EmoteApprovals, EmoteFile, EmoteFlags, EmoteProcessing,
    EmoteSet, EmoteState, EmoteVisibility, SetEmote, SetSummary, SetVisibility,
};
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

/// Times as RFC 3339 in UTC with milliseconds, for example `2026-11-16T20:01:02.345Z`.
pub fn time(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Whose eyes a set is built for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewer {
    pub account_id: Option<Uuid>,
    /// Sees the sets it edits for others as an editor does; an app without a scope for sets
    /// doesn't (ADR 0021).
    pub edits_sets: bool,
    /// Holds `emotes.review`: sees every pending emote.
    pub reviewer: bool,
}

impl Viewer {
    /// Signed out, or a chat client.
    pub fn public() -> Self {
        Self::default()
    }

    /// What the viewer sees of the members of sets, as the queries take it: the rule of
    /// [`visible`]. `edit_sets` are the ones the viewer owns or edits.
    fn access<'a>(&self, edit_sets: &'a [Uuid]) -> reads::MemberAccess<'a> {
        reads::MemberAccess {
            account: self.account_id,
            reviewer: self.reviewer,
            edit_sets,
        }
    }
}

/// Lowercase hex, written into one string (this runs for every emote of every set built).
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

fn summary(summaries: &HashMap<Uuid, Summary>, id: Option<Uuid>) -> Option<AccountSummary> {
    summaries.get(&id?).map(AccountSummary::from)
}

/// The files of an emote, from `files.variants` (written by the transcode job in this
/// shape). Anything that doesn't parse is left out rather than failing the read.
fn files(variants: Option<&serde_json::Value>) -> Vec<EmoteFile> {
    match variants {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            // Read in place: `&Value` is a deserializer, so nothing is copied first.
            .filter_map(|v| EmoteFile::deserialize(v).ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// The 1x file is at least 1.75 times as wide as it is tall.
fn is_wide(files: &[EmoteFile]) -> bool {
    files
        .iter()
        .find(|f| f.name == "1x.webp")
        .is_some_and(|f| u32::from(f.width) * 4 >= u32::from(f.height) * 7)
}

/// Made, failed for good, or still being made. A file with its 1x WebP is ready whatever else
/// happened (the AVIF step may have failed after it).
fn processing_of(row: &EmoteRow, files: &[EmoteFile]) -> EmoteProcessing {
    if files.iter().any(|f| f.name == "1x.webp") {
        EmoteProcessing::Ready
    } else if row.processing_failed {
        EmoteProcessing::Failed
    } else {
        EmoteProcessing::Processing
    }
}

fn emote(
    row: &EmoteRow,
    tags: &HashMap<Uuid, Vec<String>>,
    summaries: &HashMap<Uuid, Summary>,
    counts: &HashMap<Uuid, u32>,
    cdn_url: &str,
) -> Emote {
    let host = row
        .sha256
        .as_deref()
        .map(|sha| format!("{cdn_url}/emotes/{}", hex(sha)))
        .unwrap_or_default();
    let files = files(row.variants.as_ref());
    let processing = processing_of(row, &files);
    let wide = is_wide(&files);
    let files = EmoteFile::with_urls(files, &host);
    Emote {
        id: ids::to_text(row.id),
        name: row.name.clone(),
        owner: summary(summaries, row.owner),
        state: row.state,
        processing,
        flags: EmoteFlags {
            zero_width: row.zero_width,
            private: row.private,
            // Retired: NSFW emotes aren't allowed (ADR 0020); an old flag only keeps the emote
            // off the listings until staff save its flags.
            nsfw: false,
            wide,
        },
        visibility: EmoteVisibility::of(row.private, row.unlisted),
        approvals: EmoteApprovals {
            public_listing: row.listing_review,
            personal_use: row.personal_review,
            listing_requested: row.listing_requested,
        },
        animated: row.animated,
        tags: tags.get(&row.id).cloned().unwrap_or_default(),
        host,
        files,
        created_at: time(row.created_at),
        channel_count: counts.get(&row.id).copied().unwrap_or(0),
        merged_into: None,
        deleted: row
            .deleted_at
            .map(|at| cyex_tv_shared::model::EmoteDeletion {
                at: time(at),
                by: None,
                restorable_until: time(
                    at + chrono::Duration::days(cyex_tv_shared::permissions::RESTORE_DAYS),
                ),
            }),
        // Staff-only review hints (ADR 0046): only `reviewQueue` fills them in.
        upload_country: None,
        upload_region: None,
        name_script: None,
        frame_count: None,
    }
}

/// Builds emotes in the order given, with their tags and owners.
pub async fn emotes(
    conn: &mut PgConnection,
    rows: &[EmoteRow],
    cdn_url: &str,
) -> DbResult<Vec<Emote>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let tags = reads::tags(conn, &ids).await?;
    let owners: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| r.owner)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(conn, &owners).await?;
    let counts = reads::channel_counts(conn, &ids).await?;
    Ok(rows
        .iter()
        .map(|row| emote(row, &tags, &summaries, &counts, cdn_url))
        .collect())
}

/// Whether `viewer` may see this member. `edits` holds the sets the viewer owns or edits.
fn visible(row: &MemberRow, viewer: &Viewer, edits: &HashSet<Uuid>) -> bool {
    match row.state {
        state if state.open(row.private) => true,
        EmoteState::Pending => {
            viewer.reviewer
                || (viewer.account_id.is_some() && viewer.account_id == row.emote_owner)
                || edits.contains(&row.set_id)
        }
        EmoteState::Approved | EmoteState::Rejected | EmoteState::TakenDown => false,
    }
}

/// The sets `viewer` owns or edits, among `sets`: the owner, set editors, and account editors of
/// the owner who work on sets (`emotes` or `sets`, ADR 0014) with a grant covering the set. One
/// query however many sets.
async fn editable(
    conn: &mut PgConnection,
    sets: &[Set],
    viewer: &Viewer,
) -> DbResult<HashSet<Uuid>> {
    let Some(account) = viewer.account_id else {
        return Ok(HashSet::new());
    };
    let mut out: HashSet<Uuid> = sets
        .iter()
        .filter(|s| s.owner_account_id == Some(account))
        .map(|s| s.id)
        .collect();
    if !viewer.edits_sets {
        return Ok(out);
    }
    let rest: Vec<Uuid> = sets
        .iter()
        .map(|s| s.id)
        .filter(|id| !out.contains(id))
        .collect();
    for access in editors::set_access(conn, account, &rest).await? {
        if access.direct || access.works_on_sets {
            out.insert(access.set_id);
        }
    }
    Ok(out)
}

/// Whether `viewer` owns or edits `set`, and so sees every pending emote in it.
pub async fn edits(conn: &mut PgConnection, set: &Set, viewer: &Viewer) -> DbResult<bool> {
    let edits = editable(conn, std::slice::from_ref(set), viewer).await?;
    Ok(edits.contains(&set.id))
}

fn set_emote(
    row: &MemberRow,
    tags: &HashMap<Uuid, Vec<String>>,
    summaries: &HashMap<Uuid, Summary>,
    counts: &HashMap<Uuid, u32>,
    cdn_url: &str,
) -> SetEmote {
    SetEmote {
        name: row.name.clone(),
        // The emote's own flag: a slot has none of its own (ADR 0071, addendum).
        zero_width: row.emote_zero_width,
        added_by: row.added_by.map(ids::to_text),
        added_by_user: summary(summaries, row.added_by),
        added_at: time(row.added_at),
        emote: emote(&row.emote(), tags, summaries, counts, cdn_url),
    }
}

/// A set opened for a viewer: everything about it but its emotes, which are nearly all of a set
/// and which many answers don't show. [`with_emotes`] reads them.
#[derive(Clone, Debug)]
pub struct OpenSet {
    id: Uuid,
    /// The answer, `emotes` still empty.
    facts: EmoteSet,
    viewer: Viewer,
    /// The viewer owns or edits it.
    edits: bool,
}

impl OpenSet {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn facts(&self) -> &EmoteSet {
        &self.facts
    }

    pub fn into_facts(self) -> EmoteSet {
        self.facts
    }
}

/// Several sets without their emotes, in the order given. A fixed handful of queries, however many
/// they are and whatever they hold.
pub async fn open_sets(
    conn: &mut PgConnection,
    sets: &[Set],
    viewer: &Viewer,
    cdn_url: &str,
) -> DbResult<Vec<OpenSet>> {
    let edits = editable(conn, sets, viewer).await?;
    let built = build_sets(conn, sets, viewer, &edits, cdn_url, 0).await?;
    Ok(built
        .into_iter()
        .zip(sets)
        .map(|(facts, row)| OpenSet {
            id: row.id,
            facts,
            viewer: *viewer,
            edits: edits.contains(&row.id),
        })
        .collect())
}

/// The emotes read from the database at a time. A row with the files of its emote takes several
/// times what is made of it, so a big set's rows are never there all at once.
pub const PART: usize = 500;

/// Reads the emotes of one opened set [`PART`] at a time, oldest first. In a repeatable-read
/// transaction they are the set of one moment.
pub struct Parts<'a> {
    set: &'a OpenSet,
    after: Option<reads::MemberAt>,
    done: bool,
}

impl<'a> Parts<'a> {
    pub fn of(set: &'a OpenSet) -> Self {
        Self {
            set,
            after: None,
            done: false,
        }
    }

    /// The next emotes the viewer may see, maybe none; `None` after the last.
    pub async fn next(
        &mut self,
        conn: &mut PgConnection,
        cdn_url: &str,
    ) -> DbResult<Option<Vec<SetEmote>>> {
        if self.done {
            return Ok(None);
        }
        let id = self.set.id;
        let edits = self.set.edits.then_some(id);
        let access = self.set.viewer.access(edits.as_slice());
        let rows = reads::members_part(conn, id, &access, self.after.as_ref(), PART as i64).await?;
        self.done = rows.len() < PART;
        self.after = rows
            .last()
            .map(|row| (row.added_at, row.emote_id, row.name.clone()));
        let mut made = by_set(conn, &rows, cdn_url).await?;
        Ok(Some(made.remove(&id).unwrap_or_default()))
    }
}

/// Reads the emotes of opened sets, oldest first in each. The facts are older than the emotes, so
/// a client that asks for the changes since their `version` misses none. One viewer's sets are read
/// together while they come to [`PART`] emotes, a bigger one in [`Parts`].
pub async fn with_emotes(
    conn: &mut PgConnection,
    open: Vec<OpenSet>,
    cdn_url: &str,
) -> DbResult<Vec<EmoteSet>> {
    let mut out = Vec::with_capacity(open.len());
    let mut together: Vec<OpenSet> = Vec::new();
    let mut emotes = 0_usize;
    for set in open {
        let own = usize::try_from(set.facts.slots_used).unwrap_or(usize::MAX);
        let other = together.last().is_some_and(|t| t.viewer != set.viewer);
        if other || (emotes.saturating_add(own) > PART && !together.is_empty()) {
            out.extend(read_together(conn, std::mem::take(&mut together), cdn_url).await?);
            emotes = 0;
        }
        if own <= PART {
            emotes += own;
            together.push(set);
            continue;
        }
        let mut all = Vec::with_capacity(own);
        let mut parts = Parts::of(&set);
        while let Some(part) = parts.next(conn, cdn_url).await? {
            all.extend(part);
        }
        out.push(EmoteSet {
            emotes: all,
            ..set.facts
        });
    }
    if !together.is_empty() {
        out.extend(read_together(conn, together, cdn_url).await?);
    }
    Ok(out)
}

/// The emotes of a few small sets opened for one viewer, in one read.
async fn read_together(
    conn: &mut PgConnection,
    open: Vec<OpenSet>,
    cdn_url: &str,
) -> DbResult<Vec<EmoteSet>> {
    let ids: Vec<Uuid> = open.iter().map(|set| set.id).collect();
    let edits: Vec<Uuid> = open.iter().filter(|s| s.edits).map(|s| s.id).collect();
    let viewer = open.first().map_or_else(Viewer::public, |s| s.viewer);
    let rows = reads::members(conn, &ids, &viewer.access(&edits)).await?;
    let mut by_set = by_set(conn, &rows, cdn_url).await?;
    Ok(open
        .into_iter()
        .map(|set| EmoteSet {
            emotes: by_set.remove(&set.id).unwrap_or_default(),
            ..set.facts
        })
        .collect())
}

/// Members as answers show them, by set, in the order given.
async fn by_set(
    conn: &mut PgConnection,
    rows: &[MemberRow],
    cdn_url: &str,
) -> DbResult<HashMap<Uuid, Vec<SetEmote>>> {
    let emote_ids: Vec<Uuid> = rows.iter().map(|r| r.emote_id).collect();
    let tags = reads::tags(conn, &emote_ids).await?;
    let accounts: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [r.emote_owner, r.added_by])
        .flatten()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(conn, &accounts).await?;
    let counts = reads::channel_counts(conn, &emote_ids).await?;
    let mut by_set: HashMap<Uuid, Vec<SetEmote>> = HashMap::new();
    for row in rows {
        by_set
            .entry(row.set_id)
            .or_default()
            .push(set_emote(row, &tags, &summaries, &counts, cdn_url));
    }
    Ok(by_set)
}

/// `sets` with only the newest `preview` emotes of each, newest first and read as such, however
/// large the sets are. `edits` are the ones the viewer owns or edits.
async fn build_sets(
    conn: &mut PgConnection,
    sets: &[Set],
    viewer: &Viewer,
    edits: &HashSet<Uuid>,
    cdn_url: &str,
    preview: usize,
) -> DbResult<Vec<EmoteSet>> {
    let set_ids: Vec<Uuid> = sets.iter().map(|s| s.id).collect();
    let edit_sets: Vec<Uuid> = edits.iter().copied().collect();
    let access = viewer.access(&edit_sets);
    let rows: Vec<MemberRow> = if preview == 0 {
        Vec::new()
    } else {
        let each = i64::try_from(preview).unwrap_or(i64::MAX);
        reads::newest_members(conn, &set_ids, &access, each).await?
    };
    let mut by_set = by_set(conn, &rows, cdn_url).await?;
    let owners: Vec<Uuid> = sets
        .iter()
        .filter_map(|s| s.owner_account_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(conn, &owners).await?;
    // Editors count every member; everyone else, the members they can see.
    let others: Vec<Uuid> = set_ids
        .iter()
        .copied()
        .filter(|id| !edits.contains(id))
        .collect();
    let mut used = if others.is_empty() {
        HashMap::new()
    } else {
        reads::visible_counts(conn, &others, &access).await?
    };
    if !edit_sets.is_empty() {
        used.extend(sets::counts(conn, &edit_sets).await?);
    }
    Ok(sets
        .iter()
        .map(|set| EmoteSet {
            id: ids::to_text(set.id),
            name: set.name.clone(),
            kind: set.kind,
            owner: summary(&summaries, set.owner_account_id),
            capacity: u32::try_from(set.capacity).unwrap_or(0),
            capacity_override: set.capacity_override.and_then(|n| u32::try_from(n).ok()),
            emotes: by_set.remove(&set.id).unwrap_or_default(),
            visibility: set.visibility,
            listed: set.visibility == SetVisibility::Listed,
            slots_used: used
                .get(&set.id)
                .map_or(0, |n| u32::try_from(*n).unwrap_or(u32::MAX)),
            created_at: time(set.created_at),
            is_default: set.is_default,
            is_extra: set.is_extra,
            tags: set.tags.clone(),
            version: set.version,
        })
        .collect())
}

/// Sets as profile cards: facts, whether a channel shows each, and the newest `preview` emotes
/// the viewer may see.
pub async fn set_summaries(
    conn: &mut PgConnection,
    rows: &[Set],
    viewer: &Viewer,
    cdn_url: &str,
    preview: usize,
) -> DbResult<Vec<SetSummary>> {
    let ids: Vec<Uuid> = rows.iter().map(|s| s.id).collect();
    let active = sets::active(conn, &ids).await?;
    let edits = editable(conn, rows, viewer).await?;
    let built = build_sets(conn, rows, viewer, &edits, cdn_url, preview).await?;
    Ok(built
        .into_iter()
        .zip(rows)
        .map(|(set, row)| {
            SetSummary {
                id: set.id,
                name: set.name,
                kind: set.kind,
                owner: set.owner,
                visibility: set.visibility,
                listed: set.listed,
                capacity: set.capacity,
                slots_used: set.slots_used,
                active: active.contains(&row.id),
                // Newest first, as read.
                preview: set.emotes,
                created_at: set.created_at,
            }
        })
        .collect())
}

/// One page of a set's members the viewer may see, oldest first, narrowed by `query`, and how
/// many match in all.
#[allow(clippy::too_many_arguments)]
pub async fn set_emotes(
    conn: &mut PgConnection,
    set: &Set,
    viewer: &Viewer,
    cdn_url: &str,
    query: Option<&str>,
    limit: i64,
    offset: i64,
    after: Option<&[cyex_tv_db::keyset::Value]>,
) -> DbResult<(Vec<SetEmote>, i64, Option<Vec<cyex_tv_db::keyset::Value>>)> {
    let edits: Vec<Uuid> = editable(conn, std::slice::from_ref(set), viewer)
        .await?
        .into_iter()
        .collect();
    let access = viewer.access(&edits);
    let (page, total) =
        reads::members_page(conn, set.id, &access, query, limit, offset, after).await?;
    let rows = page.rows;
    let emote_ids: Vec<Uuid> = rows.iter().map(|r| r.emote_id).collect();
    let tags = reads::tags(conn, &emote_ids).await?;
    let owners: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [r.emote_owner, r.added_by])
        .flatten()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(conn, &owners).await?;
    let counts = reads::channel_counts(conn, &emote_ids).await?;
    let items = rows
        .iter()
        .map(|row| set_emote(row, &tags, &summaries, &counts, cdn_url))
        .collect();
    Ok((items, total, page.next))
}

/// The members of `set` among `emote_ids` that `viewer` may see, oldest first (delta reads,
/// ADR 0035). Members missing from the answer are not in the set as the viewer sees it.
pub async fn set_members_among(
    conn: &mut PgConnection,
    set: &Set,
    viewer: &Viewer,
    cdn_url: &str,
    emote_ids: &[Uuid],
) -> DbResult<Vec<SetEmote>> {
    let edits = editable(conn, std::slice::from_ref(set), viewer).await?;
    let rows: Vec<MemberRow> = reads::members_among(conn, set.id, emote_ids)
        .await?
        .into_iter()
        .filter(|row| visible(row, viewer, &edits))
        .collect();
    let ids: Vec<Uuid> = rows.iter().map(|r| r.emote_id).collect();
    let tags = reads::tags(conn, &ids).await?;
    let owners: Vec<Uuid> = rows
        .iter()
        .flat_map(|r| [r.emote_owner, r.added_by])
        .flatten()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let summaries = reads::summaries(conn, &owners).await?;
    let counts = reads::channel_counts(conn, &ids).await?;
    Ok(rows
        .iter()
        .map(|row| set_emote(row, &tags, &summaries, &counts, cdn_url))
        .collect())
}

/// One slot (by its name in the set) as `SetEmote`, for the answer to a set edit (the editor
/// sees pending emotes).
pub async fn member(
    conn: &mut PgConnection,
    set_id: Uuid,
    name: &str,
    cdn_url: &str,
) -> DbResult<Option<SetEmote>> {
    let Some(row) = reads::member(conn, set_id, name).await? else {
        return Ok(None);
    };
    let emote_id = row.emote_id;
    let tags = reads::tags(conn, &[emote_id]).await?;
    let owners: Vec<Uuid> = [row.emote_owner, row.added_by]
        .into_iter()
        .flatten()
        .collect();
    let summaries = reads::summaries(conn, &owners).await?;
    let counts = reads::channel_counts(conn, &[emote_id]).await?;
    Ok(Some(set_emote(&row, &tags, &summaries, &counts, cdn_url)))
}

fn channel_of(ch: &channels::Channel, summaries: &HashMap<Uuid, Summary>) -> Option<Channel> {
    Some(Channel {
        platform: ch.platform,
        platform_channel_id: ch.platform_channel_id.clone(),
        login: ch.login.clone(),
        account: summary(summaries, Some(ch.account_id))?,
        active_set_id: ch.active_set_id.map(ids::to_text),
        separate_sets: ch.separate_sets,
        allow_personal_emotes: ch.allow_personal_emotes,
        modifiers: ch.modifiers,
    })
}

/// A channel, or `None` when its account is gone.
pub async fn channel(conn: &mut PgConnection, ch: &channels::Channel) -> DbResult<Option<Channel>> {
    let summaries = reads::summaries(conn, &[ch.account_id]).await?;
    Ok(channel_of(ch, &summaries))
}

/// Several channels in the order given, with one query for their accounts. Channels whose
/// account is gone are left out.
pub async fn channels_of(
    conn: &mut PgConnection,
    chs: &[channels::Channel],
) -> DbResult<Vec<Channel>> {
    let accounts: Vec<Uuid> = chs.iter().map(|c| c.account_id).collect();
    let summaries = reads::summaries(conn, &accounts).await?;
    Ok(chs
        .iter()
        .filter_map(|c| channel_of(c, &summaries))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_rfc3339_millis_utc() {
        let t = DateTime::parse_from_rfc3339("2026-11-16T20:01:02.3456+01:00")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(time(t), "2026-11-16T19:01:02.345Z");
    }

    #[test]
    fn files_skip_what_doesnt_parse() {
        let variants = serde_json::json!([
            { "name": "1x.webp", "format": "webp", "scale": 1, "width": 32, "height": 32, "size": 900, "is_static": false },
            { "name": "broken" }
        ]);
        let parsed = files(Some(&variants));
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "1x.webp");
        assert!(files(None).is_empty());
    }

    #[test]
    fn an_emote_view_gives_every_file_its_url_and_mime() {
        let variants = serde_json::json!([
            { "name": "1x.webp", "format": "webp", "scale": 1, "width": 32, "height": 32, "size": 900, "is_static": false },
            { "name": "1x.avif", "format": "avif", "scale": 1, "width": 32, "height": 32, "size": 600, "is_static": false }
        ]);
        let host = "https://cdn.example.test/emotes/ab".to_owned();
        let files = EmoteFile::with_urls(files(Some(&variants)), &host);
        assert_eq!(files[0].url, "https://cdn.example.test/emotes/ab/1x.webp");
        assert_eq!(files[0].mime, "image/webp");
        assert_eq!(files[1].url, "https://cdn.example.test/emotes/ab/1x.avif");
        assert_eq!(files[1].mime, "image/avif");
    }

    #[test]
    fn hex_is_lowercase() {
        assert_eq!(hex(&[0x0a, 0xff]), "0aff");
        assert_eq!(hex(&[]), "");
        let every: Vec<u8> = (0..=255).collect();
        let slow: String = every.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex(&every), slow);
    }
}
