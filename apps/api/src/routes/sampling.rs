//! Internal, opt-in estimates. Reporters never send chat text, aliases or viewer identities.
use crate::state::{AppState, MaybeCaller};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::post,
};
use cyex_tv_db::sampling::{self, Turn};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v1/usage/report", post(report))
        .route("/v1/usage/dashboard", post(dashboard))
        .layer(DefaultBodyLimit::max(16384))
}

fn parse(channel: &str) -> Result<(&str, &str), StatusCode> {
    let (platform, id) = channel.split_once(':').ok_or(StatusCode::BAD_REQUEST)?;
    if !matches!(platform, "twitch" | "kick")
        || !(1..=20).contains(&id.len())
        || !id.bytes().all(|n| n.is_ascii_digit())
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((platform, id))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    channel: String,
    ticket: Option<Uuid>,
    #[serde(default)]
    leave: bool,
    #[serde(default)]
    hits: Vec<(String, i32)>,
}
impl Batch {
    fn counts(&self) -> Result<Vec<(i64, i32)>, StatusCode> {
        if self.hits.len() > 256 || (self.ticket.is_none() && (self.leave || !self.hits.is_empty()))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        let mut hits = Vec::with_capacity(self.hits.len());
        for (key, count) in &self.hits {
            let id = key.parse::<i64>().map_err(|_| StatusCode::BAD_REQUEST)?;
            if id <= 0 || !(1..=10000).contains(count) {
                return Err(StatusCode::BAD_REQUEST);
            }
            hits.push((id, *count));
        }
        hits.sort_unstable();
        if hits.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(hits)
    }
}
async fn report(
    State(state): State<AppState>,
    Json(batch): Json<Batch>,
) -> Result<Json<Value>, StatusCode> {
    let (platform, channel) = parse(&batch.channel)?;
    let hits = batch.counts()?;
    let turn = sampling::report(
        &state.db,
        platform,
        channel,
        batch.ticket,
        batch.leave,
        &hits,
    )
    .await
    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(Json(match turn {
        Turn::Count(ticket) => json!({"ticket":ticket}),
        Turn::Wait => json!({"retry":30}),
        Turn::Off => json!({"retry":180}),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    channel: String,
    action: String,
}
async fn dashboard(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Json(q): Json<Query>,
) -> Result<Json<Value>, StatusCode> {
    let caller = caller
        .filter(|c| c.kind == cyex_tv_db::sessions::SessionKind::Site)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let (platform, channel) = parse(&q.channel)?;
    if !matches!(q.action.as_str(), "start" | "pause" | "clear" | "read") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let summary = sampling::dashboard(&state.db, caller.account_id, platform, channel, &q.action)
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?
        .ok_or(StatusCode::FORBIDDEN)?;
    let mut days = std::collections::BTreeMap::new();
    for row in summary.totals {
        days.entry(row.day)
            .or_insert_with(Vec::new)
            .push(json!({"id":row.id,"name":row.name,"count":row.uses}));
    }
    let days: Vec<_> = days
        .into_iter()
        .map(|(day, hits)| json!({"day":day,"hits":hits}))
        .collect();
    Ok(Json(
        json!({"enabled":summary.enabled,"active":summary.active,"days":days}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unowned_counts_duplicates_and_bad_channels() {
        let mut b = Batch {
            channel: "kick:1".into(),
            ticket: None,
            leave: false,
            hits: vec![("1".into(), 1)],
        };
        assert!(b.counts().is_err());
        b.ticket = Some(Uuid::nil());
        assert!(b.counts().is_ok());
        b.hits.push(("01".into(), 3));
        assert!(b.counts().is_err());
        assert!(parse("twitch:123").is_ok());
        assert!(parse("kick:").is_err());
        assert!(parse("other:456").is_err());
    }
}
