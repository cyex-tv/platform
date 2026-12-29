//! Private member activity and sparse midnight snapshots.
use super::*;
use async_graphql::SimpleObject;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

#[derive(SimpleObject)]
pub struct SetActivity {
    actor_id: Option<String>,
    actor_name: Option<String>,
    action: String,
    name: String,
    next_name: Option<String>,
    at: String,
}
#[derive(SimpleObject)]
pub struct SetSnapshot {
    at: String,
    total: i32,
    added: i32,
    removed: i32,
    /// Emotes of that day that are gone or not allowed any more. A restore leaves them out;
    /// `added` doesn't count them.
    unavailable: i32,
}
#[derive(SimpleObject)]
pub struct SetHistory {
    version: String,
    actions: Vec<SetActivity>,
    snapshots: Vec<SetSnapshot>,
}

pub(super) async fn log(
    conn: &mut PgConnection,
    caller: &Caller,
    id: Uuid,
    action: &str,
    name: &str,
    next: Option<&str>,
) -> ApiResult<()> {
    // The caller holds the set lock through commit.
    sqlx::query(
        "INSERT INTO set_activity(set_id,actor,action,name,next_name) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(id)
    .bind(caller.account_id)
    .bind(action)
    .bind(name)
    .bind(next)
    .execute(&mut *conn)
    .await
    .map_err(sqlx_error)?;
    sqlx::query(
        "DELETE FROM set_activity WHERE set_id=$1 AND seq <=
        (SELECT seq FROM set_activity WHERE set_id=$1 ORDER BY seq DESC OFFSET 100 LIMIT 1)",
    )
    .bind(id)
    .execute(conn)
    .await
    .map_err(sqlx_error)?;
    Ok(())
}

type Slots = BTreeMap<String, Uuid>;
struct Week {
    current: Slots,
    dates: Vec<DateTime<Utc>>,
    frozen: BTreeMap<DateTime<Utc>, sqlx::types::Json<Slots>>,
    /// The emotes of those days that may go into the set now.
    usable: HashSet<Uuid>,
    /// The scripts switched off for names.
    blocked: Vec<String>,
}
/// What making a set one of those days again changes.
struct Change<'a> {
    gone: Vec<&'a str>,
    back: Vec<(&'a str, Uuid)>,
    /// Slots that stay out: their emote or their name isn't allowed any more.
    left_out: usize,
}
impl Week {
    /// For the set's owner, `caller`.
    async fn load(
        state: &AppState,
        conn: &mut PgConnection,
        caller: &Caller,
        set: &Set,
    ) -> ApiResult<Self> {
        let id = set.id;
        let blocked = crate::name_settings::blocked(state, &mut *conn).await?;
        let dates=sqlx::query_scalar("SELECT d FROM emote_sets s CROSS JOIN set_history_start h
            CROSS JOIN generate_series(set_midnight(),set_midnight()-interval '144 hours',interval '-24 hours') d
            WHERE s.id=$1 AND d >= greatest(h.started_at,s.created_at) ORDER BY d DESC")
            .bind(id).fetch_all(&mut *conn).await.map_err(sqlx_error)?;
        let current = sqlx::query_as::<_, (String, Uuid)>(
            // The normal emotes: a theme is no edit of the set (ADR 0063).
            "SELECT m.name,COALESCE(n.emote_id,m.emote_id) FROM emote_set_members m
             LEFT JOIN set_theme_normals n ON n.set_id=m.set_id AND n.name=m.name
             WHERE m.set_id=$1",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(sqlx_error)?
        .into_iter()
        .collect();
        let frozen: BTreeMap<_, _> = sqlx::query_as::<_,(DateTime<Utc>,sqlx::types::Json<Slots>)>("SELECT midnight,slots FROM set_midnights WHERE set_id=$1 AND midnight >= set_midnight()-interval '144 hours'")
            .bind(id).fetch_all(&mut *conn).await.map_err(sqlx_error)?.into_iter().collect();
        let emotes: HashSet<Uuid> = frozen
            .values()
            .flat_map(|s| s.0.values().copied())
            .collect();
        let emotes: Vec<Uuid> = emotes.into_iter().collect();
        let usable = sets::addable_among(conn, set, &[caller.account_id], &emotes)
            .await
            .map_err(db_error)?;
        Ok(Self {
            dates,
            current,
            frozen,
            usable,
            blocked,
        })
    }
    fn at(&self, date: DateTime<Utc>) -> &Slots {
        self.frozen
            .range(date..)
            .next()
            .map_or(&self.current, |(_, slots)| &slots.0)
    }
    fn change_to<'a>(&'a self, target: &'a Slots) -> Change<'a> {
        let stays = |name: &str, id: &Uuid| self.current.get(name) == Some(id);
        // How many names each emote has in the set after it.
        let mut names: HashMap<Uuid, i64> = HashMap::new();
        for (_, id) in target.iter().filter(|(name, id)| stays(name, id)) {
            *names.entry(*id).or_default() += 1;
        }
        let mut back = Vec::new();
        let mut left_out = 0;
        for (name, id) in target.iter().filter(|(name, id)| !stays(name, id)) {
            let has = names.entry(*id).or_default();
            if self.usable.contains(id)
                && *has < sets::MAX_NAMES_PER_EMOTE
                && member_name(name, &self.blocked).is_ok()
            {
                *has += 1;
                back.push((name.as_str(), *id));
            } else {
                left_out += 1;
            }
        }
        Change {
            gone: self
                .current
                .iter()
                .filter(|(name, id)| target.get(*name) != Some(*id))
                .map(|(name, _)| name.as_str())
                .collect(),
            back,
            left_out,
        }
    }
    fn preview(&self, date: DateTime<Utc>) -> SetSnapshot {
        let target = self.at(date);
        let change = self.change_to(target);
        SetSnapshot {
            at: views::time(date),
            total: target.len() as i32,
            added: change.back.len() as i32,
            removed: change.gone.len() as i32,
            unavailable: change.left_out as i32,
        }
    }
}

pub async fn read(state: &AppState, caller: &Caller, raw: &str) -> ApiResult<SetHistory> {
    let id = parse_id(raw)?;
    let mut db = conn(state).await?;
    let mut tx = db.begin().await.map_err(sqlx_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    let grant = edit_grant_entries(state, &mut tx, caller, &set, EditorPermission::Emotes).await?;
    let rows=sqlx::query_as::<_,(Option<Uuid>,Option<String>,String,String,Option<String>,DateTime<Utc>)>(
        "SELECT a.id,(SELECT display_name FROM identities WHERE account_id=a.id ORDER BY linked_at,platform LIMIT 1),
           h.action,h.name,h.next_name,h.happened_at
         FROM set_activity h LEFT JOIN accounts a ON a.id=h.actor AND a.deleted_at IS NULL
         WHERE h.set_id=$1 ORDER BY h.seq DESC LIMIT 100")
        .bind(id).fetch_all(&mut *tx).await.map_err(sqlx_error)?;
    let actions = rows
        .into_iter()
        .map(
            |(actor, actor_name, action, name, next_name, at)| SetActivity {
                actor_id: actor.map(ids::to_text),
                actor_name,
                action,
                name,
                next_name,
                at: views::time(at),
            },
        )
        .collect();
    let snapshots = if grant == Grant::Owner {
        let week = Week::load(state, &mut tx, caller, &set).await?;
        week.dates.iter().map(|&d| week.preview(d)).collect()
    } else {
        vec![]
    };
    tx.commit().await.map_err(sqlx_error)?;
    Ok(SetHistory {
        version: set.version.to_string(),
        actions,
        snapshots,
    })
}

/// What a restore counts as in set edits: it can change every slot of the set.
const RESTORE_EDITS: usize = 10;

/// Makes the set what it was at the snapshot `at`, but for the emotes that are gone or not
/// allowed any more (`unavailable` in its preview). False when there is nothing to change.
pub async fn restore(
    state: &AppState,
    caller: &Caller,
    raw: &str,
    at: &str,
    version: &str,
) -> ApiResult<bool> {
    let id = parse_id(raw)?;
    for _ in 0..RESTORE_EDITS {
        count_set_edit(state, caller)?;
    }
    let mut db = conn(state).await?;
    let mut tx = db.begin().await.map_err(sqlx_error)?;
    let set = load_set(&mut tx, id).await?;
    let grant = edit_grant_entries(state, &mut tx, caller, &set, EditorPermission::Emotes).await?;
    if grant != Grant::Owner {
        return Err(forbidden("Only the set owner can restore a snapshot."));
    }
    // Whoever holds the set's lock is changing it: there is nothing to wait for.
    let now: Option<i64> = sqlx::query_scalar(
        "SELECT version FROM emote_sets WHERE id=$1 FOR NO KEY UPDATE SKIP LOCKED",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(sqlx_error)?;
    if now.is_none_or(|now| now.to_string() != version) {
        return Err(conflict(
            "slot_changed",
            "This set changed. Refresh Activity and check the preview again.",
        ));
    }
    let set = load_set(&mut tx, id).await?;
    let week = Week::load(state, &mut tx, caller, &set).await?;
    let date = week
        .dates
        .iter()
        .copied()
        .find(|&d| views::time(d) == at)
        .ok_or_else(|| bad("invalid_input", "That snapshot is no longer available."))?;
    let change = week.change_to(week.at(date));
    if change.gone.is_empty() && change.back.is_empty() {
        return Ok(false);
    }
    if week.current.len() - change.gone.len() + change.back.len() > set.capacity as usize {
        return Err(set_full(set.capacity, week.current.len() as i64));
    }
    // The normal emotes are restored; the theme that is on comes back after.
    let theme = themes::pause(&mut tx, id).await?;
    sets::replace_slots(&mut tx, id, &change.gone, &change.back, caller.account_id)
        .await
        .map_err(db_error)?;
    themes::resume(&mut tx, id, theme).await?;
    themes::publish_switched(&mut tx, &set).await?;
    let left_out = (change.left_out > 0).then(|| format!("{} left out", change.left_out));
    log(&mut tx, caller, id, "restored", at, left_out.as_deref()).await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.restored",
        &set,
        Some(json!({"version":version})),
        Some(json!({
            "snapshot": at,
            "added": change.back.len(),
            "removed": change.gone.len(),
            "left_out": change.left_out,
        })),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}
