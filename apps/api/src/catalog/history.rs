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
}
impl Week {
    async fn load(conn: &mut PgConnection, id: Uuid) -> ApiResult<Self> {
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
        let frozen=sqlx::query_as::<_,(DateTime<Utc>,sqlx::types::Json<Slots>)>("SELECT midnight,slots FROM set_midnights WHERE set_id=$1 AND midnight >= set_midnight()-interval '144 hours'")
            .bind(id).fetch_all(conn).await.map_err(sqlx_error)?.into_iter().collect();
        Ok(Self {
            dates,
            current,
            frozen,
        })
    }
    fn at(&self, date: DateTime<Utc>) -> &Slots {
        self.frozen
            .range(date..)
            .next()
            .map_or(&self.current, |(_, slots)| &slots.0)
    }
    fn preview(&self, date: DateTime<Utc>) -> SetSnapshot {
        let target = self.at(date);
        let same = target
            .iter()
            .filter(|(name, id)| self.current.get(*name) == Some(*id))
            .count();
        SetSnapshot {
            at: views::time(date),
            total: target.len() as i32,
            added: (target.len() - same) as i32,
            removed: (self.current.len() - same) as i32,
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
    let grant = edit_grant_entries(&mut tx, caller, &set, EditorPermission::Emotes).await?;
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
        let week = Week::load(&mut tx, id).await?;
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

pub async fn restore(
    state: &AppState,
    caller: &Caller,
    raw: &str,
    at: &str,
    version: &str,
) -> ApiResult<bool> {
    let id = parse_id(raw)?;
    let blocked = crate::name_settings::blocked_now(state).await?;
    let mut db = conn(state).await?;
    let mut tx = db.begin().await.map_err(sqlx_error)?;
    sqlx::query("SELECT id FROM emote_sets WHERE id=$1 FOR NO KEY UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(sqlx_error)?
        .ok_or_else(not_found)?;
    let set = load_set(&mut tx, id).await?;
    let grant = edit_grant_entries(&mut tx, caller, &set, EditorPermission::Emotes).await?;
    if grant != Grant::Owner {
        return Err(forbidden("Only the set owner can restore a snapshot."));
    }
    if version != set.version.to_string() {
        return Err(conflict(
            "slot_changed",
            "This set changed. Refresh Activity and check the preview again.",
        ));
    }
    let week = Week::load(&mut tx, id).await?;
    let date = week
        .dates
        .iter()
        .copied()
        .find(|&d| views::time(d) == at)
        .ok_or_else(|| bad("invalid_input", "That snapshot is no longer available."))?;
    let target = week.at(date);
    if *target == week.current {
        return Ok(false);
    }
    if target.len() > set.capacity as usize {
        return Err(set_full(set.capacity, week.current.len() as i64));
    }
    // The normal emotes are restored; the theme that is on comes back after.
    let theme = themes::pause(&mut tx, id).await?;
    for (name, &emote) in &week.current {
        if target.get(name) == Some(&emote) {
            continue;
        }
        sets::remove_member(&mut tx, id, emote, Some(name))
            .await
            .map_err(db_error)?;
        publish_member_event(&mut tx, &set, EventType::SetEmoteRemoved, emote, Some(name)).await?;
    }
    for (name, &emote_id) in target {
        if week.current.get(name) == Some(&emote_id) {
            continue;
        }
        member_name(name, &blocked)?;
        member_writes::check_add(&mut tx, caller, &set, grant, emote_id).await?;
        sets::add_member(
            &mut tx,
            id,
            NewMember {
                emote_id,
                name: Some(name),
                added_by: Some(caller.account_id),
            },
        )
        .await
        .map_err(db_error)?;
        publish_member_event(
            &mut tx,
            &set,
            EventType::SetEmoteAdded,
            emote_id,
            Some(name),
        )
        .await?;
    }
    themes::resume(&mut tx, &set, theme).await?;
    log(&mut tx, caller, id, "restored", at, None).await?;
    audit_if_permission(
        &mut tx,
        caller,
        grant,
        "set.restored",
        &set,
        Some(json!({"version":version})),
        Some(json!({"snapshot":at})),
    )
    .await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(true)
}
