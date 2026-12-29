//! `searchEmotes` (ADR 0004), through `cyex_tv_db::search::EmoteSearch`, `searchAccounts` and
//! `quickSearch`.

use std::collections::HashMap;

use cyex_tv_auth::Caller;
use cyex_tv_db::search::{ACCOUNT_QUERY_MIN, Query, clean_tags};
use cyex_tv_db::{ids, reads};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    AccountHit, AccountResults, AccountSummary, EmoteFlag, EmoteSort, EmoteTrending,
    PublicIdentity, QuickSearch, SearchResults, TrendingWindow,
};
use cyex_tv_shared::permissions;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::catalog::db_error;
use crate::cursor;
use crate::errors::sqlx_error;
use crate::limits;
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// `emoteTrending` ranks the top this many emotes.
pub const TRENDING_TOP: i64 = 100;

#[derive(Clone, Debug, Default)]
pub struct Params<'a> {
    pub text: &'a str,
    pub animated: Option<bool>,
    pub owner: Option<&'a str>,
    pub nsfw: bool,
    pub flags: &'a [EmoteFlag],
    pub tags: &'a [String],
    pub exact: bool,
    pub window: TrendingWindow,
    pub sort: EmoteSort,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    /// A cursor (`next` of the page before); `page` is ignored with it.
    pub after: Option<&'a str>,
    /// Deleted emotes match too. The caller must hold `emotes.view_deleted`
    /// ([`require_view_deleted`] before searching).
    pub include_deleted: bool,
}

/// Passes when `caller` may see deleted emotes (`emotes.view_deleted`), `403 forbidden`
/// otherwise (signed out included).
pub async fn require_view_deleted(state: &AppState, caller: Option<&Caller>) -> ApiResult<()> {
    let Some(caller) = caller else {
        return Err(crate::catalog::forbidden("Requires emotes.view_deleted."));
    };
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    crate::catalog::require_any(&mut conn, caller, &[permissions::EMOTES_VIEW_DELETED]).await
}

/// The emotes `ids`, deleted ones too when `include_deleted`, in no particular order.
async fn emote_rows(
    conn: &mut PgConnection,
    ids: &[Uuid],
    include_deleted: bool,
) -> ApiResult<Vec<reads::EmoteRow>> {
    if include_deleted {
        reads::emotes_with_deleted(conn, ids).await
    } else {
        reads::emotes(conn, ids).await
    }
    .map_err(db_error)
}

/// `searchAccounts`: live accounts by Twitch or Kick login or display name, public fields only.
/// A leading `@` is ignored; a query under two characters finds nobody. Limited per account, or
/// per IP when signed out. Matches are counted up to 1000 (`total_capped`), so the pages end there; a page past the last is empty.
pub async fn accounts(
    state: &AppState,
    caller: Option<&Caller>,
    ip: &str,
    text: &str,
    page: Option<u32>,
    per_page: Option<u32>,
    after: Option<&str>,
) -> ApiResult<AccountResults> {
    let paged = Paged::SearchAccounts.paging(page, per_page);
    // A page past the last one comes back empty (with the real total), not as the last page.
    let (page, per_page) = (paged.page, paged.per_page);
    let empty = || AccountResults {
        items: Vec::new(),
        total: 0,
        total_capped: false,
        page,
        per_page,
        next: None,
    };
    let text = text.trim().trim_start_matches('@').trim();
    let scope = format!(
        "searchAccounts|{}",
        text.to_lowercase().chars().take(64).collect::<String>()
    );
    let after = cursor::decode(after, &scope, &cyex_tv_db::search::account_keys())?;
    if text.chars().count() < ACCOUNT_QUERY_MIN {
        return Ok(empty());
    }
    limits::account_search(state, caller, ip)?;
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    // A numbered page past `MAX_PAGE` reads one row for the total, and drops it; a cursor has no
    // such limit.
    let past_end = after.is_none() && paged.past_end();
    let (limit, offset) = if past_end {
        (1, 0)
    } else if after.is_some() {
        (paged.limit, 0)
    } else {
        (paged.limit, paged.offset)
    };
    let hits = cyex_tv_db::search::accounts_page(&mut conn, text, limit, offset, after.as_deref())
        .await
        .map_err(db_error)?;
    let items = if past_end {
        Vec::new()
    } else {
        account_hits(&mut conn, &hits.ids).await?
    };
    Ok(AccountResults {
        items,
        total: u64::try_from(hits.total).unwrap_or(0),
        total_capped: hits.capped,
        page,
        per_page,
        next: if past_end {
            None
        } else {
            cursor::next(&scope, hits.next.as_ref())
        },
    })
}

/// The public view of the accounts `ids`, in that order. Accounts that vanished are skipped.
pub(crate) async fn account_hits(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> ApiResult<Vec<AccountHit>> {
    let summaries = reads::summaries(conn, ids).await.map_err(db_error)?;
    let mut identities = cyex_tv_db::accounts::identities_many(conn, ids)
        .await
        .map_err(db_error)?;
    Ok(ids
        .iter()
        .filter_map(|id| {
            let s = summaries.get(id)?;
            Some(AccountHit {
                account: AccountSummary::from(s),
                identities: identities
                    .remove(id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|i| i.platform.has_channel())
                    .map(|i| PublicIdentity {
                        platform: i.platform,
                        login: i.login,
                        display_name: i.display_name,
                        platform_user_id: None,
                    })
                    .collect(),
            })
        })
        .collect())
}

/// Emotes shown by `quickSearch`.
pub const QUICK_EMOTES: i64 = 5;
/// Accounts shown by `quickSearch`.
pub const QUICK_USERS: i64 = 3;

/// `quickSearch`: the top 5 emotes (`cyex_tv_db::search::quick`) and the top 3 accounts
/// (`searchAccounts` ranking; a leading `@` is ignored, under two characters finds no one).
/// Public. Limited per account, or per IP when signed out.
pub async fn quick(
    state: &AppState,
    caller: Option<&Caller>,
    ip: &str,
    text: &str,
    include_deleted: bool,
) -> ApiResult<QuickSearch> {
    limits::quick_search(state, caller, ip)?;
    if include_deleted {
        require_view_deleted(state, caller).await?;
    }
    // The same for everyone, so it may be shared for a moment (`short_cache`). Never the staff
    // view with deleted emotes: that one is read each time.
    let key = (!include_deleted && state.quick_searches.is_on()).then(|| quick_key(text));
    if let Some(kept) = key.as_ref().and_then(|k| state.quick_searches.get(k)) {
        return Ok(kept);
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let ids = cyex_tv_db::search::quick_with(&mut conn, text, QUICK_EMOTES, include_deleted)
        .await
        .map_err(db_error)?;
    let rows = emote_rows(&mut conn, &ids, include_deleted).await?;
    let mut by_id: HashMap<_, _> = rows.into_iter().map(|r| (r.id, r)).collect();
    let ordered: Vec<reads::EmoteRow> = ids.iter().filter_map(|id| by_id.remove(id)).collect();
    let emotes = views::emotes(&mut conn, &ordered, &state.cdn_url)
        .await
        .map_err(db_error)?;
    let name = text.trim().trim_start_matches('@').trim();
    let users = if name.chars().count() < ACCOUNT_QUERY_MIN {
        Vec::new()
    } else {
        let hits = cyex_tv_db::search::accounts(&mut conn, name, QUICK_USERS, 0)
            .await
            .map_err(db_error)?;
        account_hits(&mut conn, &hits.ids).await?
    };
    let found = QuickSearch { emotes, users };
    if let Some(key) = key {
        state.quick_searches.put(key, found.clone());
    }
    Ok(found)
}

/// What a header search is kept under: the text as the search reads it (trimmed, at most 100
/// characters; its case matters to the ranking).
fn quick_key(text: &str) -> String {
    text.trim().chars().take(100).collect()
}

/// What a search's total is kept under: the text and every filter that decides which emotes
/// match. Not the order or the page: they show the same matches. `owner` is the owner filter
/// as parsed.
fn total_key(p: &Params<'_>, owner: Option<Uuid>) -> String {
    let text: String = p.text.trim().chars().take(100).collect();
    format!(
        "{:?}|{:?}|{:?}|{:?}|{}|{}|{text}",
        p.animated, owner, p.flags, p.tags, p.exact, p.include_deleted
    )
}

/// The list identity a `searchEmotes` cursor is bound to: its order and every filter.
fn search_scope(p: &Params<'_>) -> String {
    let text: String = p.text.trim().chars().take(100).collect();
    let window = if matches!(p.sort, EmoteSort::Trending) {
        format!("{:?}", p.window)
    } else {
        String::new()
    };
    format!(
        "searchEmotes|{:?}|{window}|{text}|{:?}|{}|{:?}|{:?}|{}{}",
        p.sort,
        p.animated,
        p.owner.map(str::trim).unwrap_or_default(),
        p.flags,
        p.tags,
        p.exact,
        // Only when set, so cursors made before it still work.
        if p.include_deleted { "|deleted" } else { "" }
    )
}

pub async fn search(state: &AppState, p: &Params<'_>) -> ApiResult<SearchResults> {
    let paged = Paged::SearchEmotes.paging(p.page, p.per_page);
    let (page, per_page) = (paged.page, paged.per_page);
    let empty = || SearchResults {
        items: Vec::new(),
        total: 0,
        page,
        per_page,
        next: None,
    };
    // The tags as the search reads them, before they go into a key or a cursor's scope. One that
    // no emote can have matches nothing.
    let Some(tags) = clean_tags(p.tags) else {
        return Ok(empty());
    };
    let p = &Params {
        tags: &tags,
        ..p.clone()
    };
    let scope = search_scope(p);
    let text_is_empty = p.text.trim().is_empty();
    let keys = cyex_tv_db::search::emote_keys(p.sort, text_is_empty);
    let after = cursor::decode(p.after, &scope, &keys)?;
    // A numbered page past `MAX_PAGE` reads nothing; a cursor has no such limit.
    let past_end = after.is_none() && paged.past_end();
    // An owner ID that isn't one matches nothing.
    let owner = match p.owner.map(str::trim).filter(|o| !o.is_empty()) {
        Some(raw) => match ids::from_text(raw) {
            Some(id) => Some(id),
            None => return Ok(empty()),
        },
        None => None,
    };
    // The count of every match is the costly part of a deep search and changes slowly: it may
    // be a little old (`short_cache`), the page itself never is. A trending search counts in
    // its page read, so there is nothing to keep for it.
    let total_key = (state.search_totals.is_on() && !matches!(p.sort, EmoteSort::Trending))
        .then(|| total_key(p, owner));
    let known_total = total_key
        .as_ref()
        .and_then(|key| state.search_totals.get(key));
    let mut conn = state.db.acquire().await.map_err(|e| db_error(e.into()))?;
    let (hits, counted) = cyex_tv_db::search::search_with_total(
        &mut conn,
        &Query {
            text: p.text,
            animated: p.animated,
            owner,
            nsfw: p.nsfw,
            flags: p.flags,
            tags: p.tags,
            exact: p.exact,
            window: p.window,
            sort: p.sort,
            // Past `MAX_PAGE`, one row is read for the total, and dropped.
            limit: if past_end { 1 } else { i64::from(per_page) },
            offset: if after.is_some() { 0 } else { paged.offset },
            after: after.as_deref(),
            include_deleted: p.include_deleted,
        },
        known_total,
    )
    .await
    .map_err(db_error)?;
    if let (Some(key), Some(total)) = (total_key, counted) {
        state.search_totals.put(key, total);
    }
    // The statistics page counts searches by text, and the ones that found nothing (ADR 0072):
    // the first page of a search with nothing but text, in memory only.
    if !text_is_empty
        && after.is_none()
        && p.page.unwrap_or(1) <= 1
        && p.owner.is_none()
        && p.animated.is_none()
        && p.flags.is_empty()
        && p.tags.is_empty()
        && !p.include_deleted
    {
        state
            .telemetry
            .search(p.text, !hits.ids.is_empty() || hits.total > 0);
    }
    if past_end {
        return Ok(SearchResults {
            total: u64::try_from(hits.total).unwrap_or(0),
            ..empty()
        });
    }

    let rows = emote_rows(&mut conn, &hits.ids, p.include_deleted).await?;
    // Back into rank order.
    let mut by_id: HashMap<_, _> = rows.into_iter().map(|r| (r.id, r)).collect();
    let ordered: Vec<reads::EmoteRow> = hits.ids.iter().filter_map(|id| by_id.remove(id)).collect();
    Ok(SearchResults {
        items: views::emotes(&mut conn, &ordered, &state.cdn_url)
            .await
            .map_err(db_error)?,
        total: u64::try_from(hits.total).unwrap_or(0),
        page,
        per_page,
        next: cursor::next(&scope, hits.next.as_ref()),
    })
}

/// The key the trending top of a window is kept under.
fn trending_key(window: TrendingWindow) -> String {
    window.days().to_string()
}

/// The top 100 of the `TRENDING` sort in `window`, in order: each emote's ID and net adds. The
/// same for everyone, so it may be a little old, and one read of it serves all who wait.
async fn trending_top(state: &AppState, window: TrendingWindow) -> ApiResult<Vec<(String, i64)>> {
    static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    let key = trending_key(window);
    if let Some(kept) = state.trending_tops.get(&key) {
        return Ok(kept);
    }
    let _turn = TURN.lock().await;
    if let Some(kept) = state.trending_tops.get(&key) {
        return Ok(kept);
    }
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let top: Vec<(String, i64)> =
        cyex_tv_db::search::trending_top(&mut conn, window.days(), TRENDING_TOP)
            .await
            .map_err(db_error)?
            .into_iter()
            .map(|(id, net)| (ids::to_text(id), net))
            .collect();
    state.trending_tops.put(key, top.clone());
    Ok(top)
}

/// `emoteTrending`: where the emote stands among the top 100 of the `TRENDING` sort in `window`.
/// Null when the ID isn't one, the emote isn't approved and listed, or it is not in the top 100.
pub async fn trending(
    state: &AppState,
    id: &str,
    window: Option<TrendingWindow>,
) -> ApiResult<Option<EmoteTrending>> {
    let window = window.unwrap_or_default();
    let Some(id) = ids::from_text(id.trim()).map(ids::to_text) else {
        return Ok(None);
    };
    let top = trending_top(state, window).await?;
    Ok(top
        .iter()
        .zip(1..)
        .find(|((emote, _), _)| *emote == id)
        .map(|((_, net), rank)| EmoteTrending {
            rank,
            channels: u32::try_from(*net).unwrap_or(u32::MAX),
            window,
        }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_total_is_kept_per_text_and_filters_not_per_order_or_page() {
        let base = Params {
            text: " pog ",
            ..Params::default()
        };
        let key = total_key(&base, None);
        // The same matches: another order, another page, the retired `nsfw`, outer spaces.
        for same in [
            Params {
                sort: EmoteSort::New,
                ..base.clone()
            },
            Params {
                page: Some(3),
                per_page: Some(10),
                after: Some("cursor"),
                ..base.clone()
            },
            Params {
                text: "pog",
                nsfw: true,
                ..base.clone()
            },
        ] {
            assert_eq!(total_key(&same, None), key);
        }
        // Other matches: each filter, the text and its case, and the staff view.
        let tags = ["poggers".to_owned()];
        let owner = Some(cyex_tv_db::ids::new_id());
        let others = [
            total_key(
                &Params {
                    text: "Pog",
                    ..base.clone()
                },
                None,
            ),
            total_key(
                &Params {
                    animated: Some(true),
                    ..base.clone()
                },
                None,
            ),
            total_key(
                &Params {
                    flags: &[EmoteFlag::ZeroWidth],
                    ..base.clone()
                },
                None,
            ),
            total_key(
                &Params {
                    tags: &tags,
                    ..base.clone()
                },
                None,
            ),
            total_key(
                &Params {
                    exact: true,
                    ..base.clone()
                },
                None,
            ),
            total_key(
                &Params {
                    include_deleted: true,
                    ..base.clone()
                },
                None,
            ),
            total_key(&base, owner),
        ];
        for (i, other) in others.iter().enumerate() {
            assert_ne!(other, &key, "{i}");
            assert!(others[i + 1..].iter().all(|o| o != other), "{i}");
        }
        assert_eq!(quick_key("  pog "), "pog");
        assert_ne!(quick_key("Pog"), quick_key("pog"));
        assert_eq!(quick_key(&"x".repeat(150)).len(), 100);
    }

    /// An instance with no database to reach: whatever answers here was kept.
    fn offline_state() -> AppState {
        let cfg = cyex_tv_shared::config::Config::from_source(
            |name| match name {
                "CYEX_TV_DATABASE_URL" => {
                    Some("postgres://nobody:nothing@127.0.0.1:1/none".to_owned())
                }
                "CYEX_TV_DB_ACQUIRE_TIMEOUT_MS" => Some("300".to_owned()),
                _ => None,
            },
            std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
        )
        .unwrap();
        let auth =
            cyex_tv_auth::Auth::new(cyex_tv_auth::AuthConfig::from_source(|_| None).unwrap())
                .unwrap();
        AppState::new(cyex_tv_db::connect_lazy(&cfg).unwrap(), Arc::new(auth))
    }

    #[tokio::test]
    async fn a_kept_header_search_is_answered_without_the_database() {
        let kept = QuickSearch {
            emotes: Vec::new(),
            users: Vec::new(),
        };
        let long = Duration::from_secs(60);
        let state = offline_state().with_search_caches(Duration::ZERO, long);
        state.quick_searches.put(quick_key("pog"), kept.clone());
        assert_eq!(
            quick(&state, None, "203.0.113.1", " pog ", false)
                .await
                .unwrap(),
            kept
        );
        // Another text, and the staff view with deleted emotes, are never answered from it.
        assert!(
            quick(&state, None, "203.0.113.1", "kek", false)
                .await
                .is_err()
        );
        assert!(
            quick(&state, None, "203.0.113.1", "pog", true)
                .await
                .is_err()
        );
        // Off (the default): the same question goes to the database.
        let off = offline_state();
        off.quick_searches.put(quick_key("pog"), kept);
        assert!(
            quick(&off, None, "203.0.113.1", "pog", false)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_kept_trending_top_answers_for_every_emote_without_the_database() {
        let [first, second, other] = [1, 2, 3].map(|n| ids::to_text(Uuid::from_u128(n)));
        let id = second.clone();
        let kept = vec![(first, 50), (second, 42)];
        let long = Duration::from_secs(60);
        let state = offline_state().with_hot_caches(long, Duration::ZERO);
        state
            .trending_tops
            .put(trending_key(TrendingWindow::default()), kept.clone());
        let found = trending(&state, &id, None).await.unwrap().unwrap();
        assert_eq!((found.rank, found.channels), (2, 42));
        // An emote that isn't in the top needs no look at the database either.
        assert!(trending(&state, &other, None).await.unwrap().is_none());
        // Another window is another question, and goes to the database.
        assert!(
            trending(&state, &id, Some(TrendingWindow::Day))
                .await
                .is_err()
        );
        // Off (the default): the same question goes to the database.
        let off = offline_state();
        off.trending_tops
            .put(trending_key(TrendingWindow::default()), kept);
        assert!(trending(&off, &id, None).await.is_err());
    }
}
