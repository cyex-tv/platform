//! What developer apps are used for, in numbers (ADR 0100): requests, sign-ins, calls refused for
//! a missing scope, and calls each scope allowed.
//!
//! Counted in memory per app and written per UTC day about every minute ([`AppUsage::flush`]), so
//! no request waits on it and none writes a row. Nothing here says who an app acted for. Built-in
//! apps (cyex deck) are left out: they have no row to count on.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use chrono::Utc;
use cyex_tv_auth::{Caller, app};
use cyex_tv_db::developer_apps;

/// What is counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric {
    Request,
    SignIn,
    /// A call outside the app's scopes.
    Refused,
    /// A call this scope allowed, and that worked.
    Scope(&'static str),
}

/// What a scope's calls are stored under.
pub const SCOPE_PREFIX: &str = "scope:";

impl Metric {
    pub fn key(self) -> String {
        match self {
            Self::Request => "requests".to_owned(),
            Self::SignIn => "sign_ins".to_owned(),
            Self::Refused => "refused".to_owned(),
            Self::Scope(id) => format!("{SCOPE_PREFIX}{id}"),
        }
    }
}

type Counts = HashMap<String, HashMap<Metric, i64>>;

/// Counts not yet written, by client ID. Only clients that signed someone in get here, so the map
/// is as small as the list of apps in use.
#[derive(Default)]
pub struct AppUsage {
    counts: Mutex<Counts>,
}

impl AppUsage {
    pub fn count(&self, client_id: &str, metric: Metric) {
        self.add(client_id, metric, 1);
    }

    fn add(&self, client_id: &str, metric: Metric, n: i64) {
        if !app::is_registered_id(client_id) {
            return;
        }
        let mut counts = self.counts.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(of) = counts.get_mut(client_id) {
            *of.entry(metric).or_default() += n;
        } else {
            counts.insert(client_id.to_owned(), HashMap::from([(metric, n)]));
        }
    }

    /// Counts one request, when it came from an app.
    pub fn request(&self, caller: Option<&Caller>) {
        if let Some(client) = caller.and_then(|c| c.app_client.as_deref()) {
            self.count(client, Metric::Request);
        }
    }

    fn take(&self) -> Counts {
        std::mem::take(&mut *self.counts.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Writes what was counted under today's UTC date. On a failure the counts are put back.
    pub async fn flush(&self, db: &sqlx::PgPool) -> Result<(), cyex_tv_db::DbError> {
        let taken = self.take();
        if taken.is_empty() {
            return Ok(());
        }
        let rows: Vec<developer_apps::UsageCount> = taken
            .iter()
            .flat_map(|(client, of)| of.iter().map(|(m, n)| (client.clone(), m.key(), *n)))
            .collect();
        let written = async {
            let mut conn = db.acquire().await?;
            developer_apps::add_usage(&mut conn, Utc::now().date_naive(), &rows).await
        }
        .await;
        if written.is_err() {
            for (client, of) in taken {
                for (metric, n) in of {
                    self.add(&client, metric, n);
                }
            }
        }
        written
    }
}

/// The scope behind a call an app session was let through with: the first of its scopes that
/// names it. `None` for what every app may do.
pub fn scope_used(scopes: &[String], parent: &str, field: &str) -> Option<&'static str> {
    scopes
        .iter()
        .filter_map(|id| app::scope(id))
        .find(|s| match parent {
            "Mutation" => s.mutations.contains(&field),
            "Query" => s.queries.contains(&field),
            _ => false,
        })
        .map(|s| s.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: &str = "cyex_app_aaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn counts_add_up_per_app_and_leave_built_ins_out() {
        let usage = AppUsage::default();
        usage.count(CLIENT, Metric::Request);
        usage.count(CLIENT, Metric::Request);
        usage.count(CLIENT, Metric::Scope("sets.emotes"));
        usage.count("cyex-deck", Metric::Request);
        let taken = usage.take();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[CLIENT][&Metric::Request], 2);
        assert_eq!(taken[CLIENT][&Metric::Scope("sets.emotes")], 1);
        assert!(usage.take().is_empty());
    }

    #[test]
    fn a_call_counts_for_the_scope_that_allows_it() {
        let all: Vec<String> = app::SCOPES.iter().map(|s| s.id.to_owned()).collect();
        let used = |parent, field| scope_used(&all, parent, field);
        assert_eq!(used("Mutation", "addSetEmote"), Some("sets.emotes"));
        assert_eq!(
            used("Mutation", "setActiveSet"),
            Some("channels.active_set")
        );
        assert_eq!(used("Query", "channelEditAccess"), Some("editors.read"));
        assert_eq!(
            used("Mutation", "selectCosmetics"),
            Some("cosmetics.select")
        );
        // What every app may read belongs to no scope, nor does a field further down.
        assert_eq!(used("Query", "me"), None);
        assert_eq!(used("Set", "addSetEmote"), None);
        assert_eq!(scope_used(&[], "Mutation", "addSetEmote"), None);
    }

    #[test]
    fn every_metric_fits_its_column() {
        for s in app::SCOPES {
            assert!(Metric::Scope(s.id).key().len() <= 64, "{}", s.id);
        }
    }
}
