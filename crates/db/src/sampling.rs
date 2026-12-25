//! Coarse, opt-in usage estimates. A rotating ticket fences off retries, stale tabs and other replicas.
use crate::error::DbResult;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub async fn prune(conn: &mut PgConnection) -> DbResult<u64> {
    Ok(
        sqlx::query(
            "DELETE FROM channel_samples WHERE day < (now() AT TIME ZONE 'UTC')::date - 29",
        )
        .execute(conn)
        .await?
        .rows_affected(),
    )
}

pub enum Turn {
    Count(Uuid),
    Wait,
    Off,
}

pub async fn report(
    db: &PgPool,
    platform: &str,
    channel: &str,
    ticket: Option<Uuid>,
    leave: bool,
    hits: &[(i64, i32)],
) -> DbResult<Turn> {
    // Standbys do one indexed read without locking or writing the active channel.
    let state:Option<(Uuid,bool)>=sqlx::query_as(
        "SELECT c.id, s.expires > clock_timestamp() AND s.ticket IS NOT NULL
         FROM channels c JOIN channel_sampling s ON s.channel_id=c.id
         WHERE c.platform=$1 AND c.platform_channel_id=$2 AND s.enabled AND c.active_set_id IS NOT NULL")
        .bind(platform).bind(channel).fetch_optional(db).await?;
    let Some((id, busy)) = state else {
        return Ok(Turn::Off);
    };
    if busy && ticket.is_none() {
        return Ok(Turn::Wait);
    }
    let mut tx = db.begin().await?;
    let row: Option<(Option<Uuid>,)> = sqlx::query_as(
        "UPDATE channel_sampling SET
           ticket=CASE WHEN $3 THEN NULL ELSE gen_random_uuid() END,
           expires=CASE WHEN $3 THEN NULL ELSE clock_timestamp()+interval '55 seconds' END
         WHERE channel_id=$1 AND enabled AND (
           ($2::uuid IS NULL AND (ticket IS NULL OR expires <= clock_timestamp()))
           OR (ticket=$2 AND expires > clock_timestamp()))
         RETURNING ticket",
    )
    .bind(id)
    .bind(ticket)
    .bind(leave)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((next,)) = row else {
        return Ok(Turn::Wait);
    };
    if ticket.is_some() && !hits.is_empty() {
        let (ids, counts): (Vec<i64>, Vec<i32>) = hits.iter().copied().unzip();
        sqlx::query(
            "INSERT INTO channel_samples(channel_id,day,emote_id,name,uses)
             SELECT DISTINCT ON (e.id) c.id,(now() AT TIME ZONE 'UTC')::date,e.id,m.name,h.n
             FROM channels c CROSS JOIN unnest($2::bigint[], $3::int[]) AS h(public_id,n)
             JOIN emotes e ON e.public_id=h.public_id
             JOIN emote_set_members m ON m.emote_id=e.id
             WHERE c.id=$1 AND m.set_id=c.active_set_id
             -- Once per emote: a set can hold it under two names (ADR 0071).
             ORDER BY e.id,m.name
             ON CONFLICT(channel_id,day,emote_id) DO UPDATE SET
             uses=channel_samples.uses+excluded.uses,name=excluded.name",
        )
        .bind(id)
        .bind(ids)
        .bind(counts)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(next.map_or(Turn::Off, Turn::Count))
}

#[derive(sqlx::FromRow)]
pub struct Total {
    pub day: i32,
    pub id: String,
    pub name: String,
    pub uses: i64,
}

pub struct Summary {
    pub enabled: bool,
    pub active: bool,
    pub totals: Vec<Total>,
}

pub async fn dashboard(
    db: &PgPool,
    owner: Uuid,
    platform: &str,
    channel: &str,
    action: &str,
) -> DbResult<Option<Summary>> {
    let mut tx = db.begin().await?;
    let id:Option<Uuid>=sqlx::query_scalar(
        "SELECT id FROM channels WHERE account_id=$1 AND platform=$2 AND platform_channel_id=$3 FOR SHARE")
        .bind(owner).bind(platform).bind(channel).fetch_optional(&mut *tx).await?;
    let Some(id) = id else { return Ok(None) };
    match action {
        "start" => {
            sqlx::query(
                "INSERT INTO channel_sampling(channel_id) VALUES ($1)
            ON CONFLICT(channel_id) DO UPDATE SET enabled=true",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        "pause" => {
            sqlx::query("UPDATE channel_sampling SET enabled=false,ticket=NULL,expires=NULL WHERE channel_id=$1")
            .bind(id).execute(&mut *tx).await?;
        }
        "clear" => {
            sqlx::query("DELETE FROM channel_sampling WHERE channel_id=$1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        _ => {}
    }
    let (enabled, active) = sqlx::query_as::<_, (bool, bool)>(
        "SELECT enabled,coalesce(expires > now(),false)
        FROM channel_sampling WHERE channel_id=$1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or_default();
    let totals = sqlx::query_as::<_, Total>(
        "SELECT day - DATE '1970-01-01' AS day, e.public_id::text AS id,s.name,s.uses
        FROM channel_samples s JOIN emotes e ON e.id=s.emote_id
        WHERE channel_id=$1 AND day >= (now() AT TIME ZONE 'UTC')::date - 29 ORDER BY day",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(Summary {
        enabled,
        active,
        totals,
    }))
}
