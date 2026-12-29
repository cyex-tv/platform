//! Snowflake public IDs at the API's edges (ADR 0027). Accounts, emotes and sets are shown by
//! their Snowflake and taken by it or by their old ULID; everything inside works on uuids.
//!
//! GraphQL: [`PublicIds`] reads the Snowflake-shaped strings of a request (its text and
//! variables), looks them up once, and runs the request with them, so `ids::from_text` and
//! `errors::parse_id` take both forms in every resolver. The answer's ID fields then get the
//! Snowflakes in place of ULIDs. REST: [`publish`] translates a JSON answer, and
//! [`canonical`] an ID from a path or form.
//!
//! A row keeps its Snowflake for life, so each instance remembers the pairs it has looked up
//! ([`IdMap`], in `AppState`) and asks the database only for the ones it hasn't seen.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_graphql::extensions::{
    Extension, ExtensionContext, ExtensionFactory, NextExecute, NextParseQuery, NextPrepareRequest,
};
use async_graphql::parser::types::ExecutableDocument;
use async_graphql::{
    Error, ErrorExtensions, Name, Pos, Request, ServerError, ServerResult, Value as GqlValue,
    Variables,
};
use cyex_tv_db::public_ids;
use cyex_tv_shared::error::ApiError;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::errors::{conn, db_error};
use crate::state::AppState;

/// How many Snowflake and row ID pairs an instance remembers ([`IdMap`]): about 15 MB when full.
pub const ID_MAP_ENTRIES: usize = 200_000;

#[derive(Default)]
struct Pairs {
    rows: HashMap<i64, Uuid>,
    publics: HashMap<Uuid, i64>,
}

/// The Snowflake and row ID pairs this instance has looked up, both ways. A row's Snowflake
/// never changes, so a pair found once stays true. Only pairs that exist are kept: an ID that
/// names nothing is asked for again each time, so a row made a moment later is found at once.
/// Bounded: when full, half of the pairs go.
pub struct IdMap {
    max: usize,
    pairs: Mutex<Pairs>,
}

impl IdMap {
    pub fn new(max: usize) -> Self {
        Self {
            max: max.max(2),
            pairs: Mutex::new(Pairs::default()),
        }
    }

    fn pairs(&self) -> MutexGuard<'_, Pairs> {
        self.pairs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The rows of the Snowflakes it knows, and the Snowflakes it doesn't.
    pub fn rows(&self, publics: &[i64]) -> (HashMap<i64, Uuid>, Vec<i64>) {
        let pairs = self.pairs();
        let mut known = HashMap::new();
        let mut unknown = Vec::new();
        for public in publics {
            match pairs.rows.get(public) {
                Some(id) => {
                    known.insert(*public, *id);
                }
                None => unknown.push(*public),
            }
        }
        (known, unknown)
    }

    /// The Snowflakes of the rows it knows, and the rows it doesn't.
    pub fn publics(&self, ids: &[Uuid]) -> (HashMap<Uuid, i64>, Vec<Uuid>) {
        let pairs = self.pairs();
        let mut known = HashMap::new();
        let mut unknown = Vec::new();
        for id in ids {
            match pairs.publics.get(id) {
                Some(public) => {
                    known.insert(*id, *public);
                }
                None => unknown.push(*id),
            }
        }
        (known, unknown)
    }

    /// Remembers pairs the database answered.
    pub fn learn(&self, found: impl IntoIterator<Item = (i64, Uuid)>) {
        let mut pairs = self.pairs();
        for (public, id) in found {
            if pairs.rows.contains_key(&public) {
                continue;
            }
            if pairs.rows.len() >= self.max {
                let Pairs { rows, publics } = &mut *pairs;
                let mut nth = 0_usize;
                rows.retain(|_, row| {
                    nth += 1;
                    let keep = nth.is_multiple_of(2);
                    if !keep {
                        publics.remove(row);
                    }
                    keep
                });
            }
            pairs.rows.insert(public, id);
            pairs.publics.insert(id, public);
        }
    }

    pub fn len(&self) -> usize {
        self.pairs().rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for IdMap {
    fn default() -> Self {
        Self::new(ID_MAP_ENTRIES)
    }
}

/// The schema extension that translates IDs both ways.
pub struct PublicIds;

impl ExtensionFactory for PublicIds {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(PublicIdsRequest::default())
    }
}

#[derive(Default)]
struct PublicIdsRequest {
    /// The request's Snowflake-shaped strings, read while parsing.
    found: Mutex<Vec<i64>>,
    /// The request's ULID-shaped strings (at most [`MAX_ULIDS`]): old-form IDs, or other ULIDs.
    ulids: Mutex<Vec<Uuid>>,
}

/// How many ULID-shaped strings of a request are checked for the sunset notice.
const MAX_ULIDS: usize = 100;

/// The most different Snowflakes one request may name (`too_many` past it): each is looked up in
/// three tables. The longest list a field takes has 1.000 entries.
pub const MAX_SNOWFLAKES: usize = 2_000;

fn too_many_snowflakes(asked: usize) -> ServerError {
    let refused = crate::catalog::too_many_ids("IDs", MAX_SNOWFLAKES, asked);
    Error::new(refused.message)
        .extend_with(|_, e| {
            e.set("code", refused.code);
            e.set("limit", cyex_tv_shared::limit_errors::n(MAX_SNOWFLAKES));
            e.set("current", cyex_tv_shared::limit_errors::n(asked));
        })
        .into_server_error(Pos::default())
}

fn ulids_in(value: &GqlValue, out: &mut Vec<Uuid>) {
    match value {
        GqlValue::String(s) => out.extend(ulid_of(s)),
        GqlValue::List(items) => items.iter().for_each(|v| ulids_in(v, out)),
        GqlValue::Object(map) => map.values().for_each(|v| ulids_in(v, out)),
        _ => {}
    }
}

/// ULID-shaped string literals (`"01J…"`) in GraphQL text.
fn ulid_literals_in(text: &str, out: &mut Vec<Uuid>) {
    out.extend(text.split('"').skip(1).step_by(2).filter_map(ulid_of));
}

fn strings_in(value: &GqlValue, out: &mut Vec<i64>) {
    match value {
        GqlValue::String(s) => out.extend(public_ids::parse(s)),
        GqlValue::List(items) => items.iter().for_each(|v| strings_in(v, out)),
        GqlValue::Object(map) => map.values().for_each(|v| strings_in(v, out)),
        _ => {}
    }
}

#[async_trait::async_trait]
impl Extension for PublicIdsRequest {
    /// Each request also gets its [`AnswerSets`], which counts the whole sets it asks for.
    ///
    /// [`AnswerSets`]: crate::catalog::AnswerSets
    async fn prepare_request(
        &self,
        ctx: &ExtensionContext<'_>,
        request: Request,
        next: NextPrepareRequest<'_>,
    ) -> ServerResult<Request> {
        next.run(ctx, request.data(crate::catalog::AnswerSets::default()))
            .await
    }

    async fn parse_query(
        &self,
        ctx: &ExtensionContext<'_>,
        query: &str,
        variables: &Variables,
        next: NextParseQuery<'_>,
    ) -> ServerResult<ExecutableDocument> {
        let mut found = Vec::new();
        public_ids::literals_in(query, &mut found);
        for value in variables.values() {
            strings_in(value, &mut found);
        }
        found.sort_unstable();
        found.dedup();
        if found.len() > MAX_SNOWFLAKES {
            return Err(too_many_snowflakes(found.len()));
        }
        if let Ok(mut slot) = self.found.lock() {
            *slot = found;
        }
        let mut ulids = Vec::new();
        ulid_literals_in(query, &mut ulids);
        for value in variables.values() {
            ulids_in(value, &mut ulids);
        }
        ulids.sort_unstable();
        ulids.dedup();
        ulids.truncate(MAX_ULIDS);
        if let Ok(mut slot) = self.ulids.lock() {
            *slot = ulids;
        }
        next.run(ctx, query, variables).await
    }

    async fn execute(
        &self,
        ctx: &ExtensionContext<'_>,
        operation_name: Option<&str>,
        next: NextExecute<'_>,
    ) -> async_graphql::Response {
        let Some(state) = ctx.data_opt::<AppState>() else {
            return next.run(ctx, operation_name).await;
        };
        let found = self
            .found
            .lock()
            .map(|mut slot| std::mem::take(&mut *slot))
            .unwrap_or_default();
        let resolved = match resolve(state, &found).await {
            Ok(resolved) => resolved,
            // Unresolved Snowflakes name nothing: the resolvers answer `not_found`.
            Err(err) => {
                tracing::warn!(code = err.code, "resolving public IDs failed");
                HashMap::new()
            }
        };
        let mut response = public_ids::resolving(resolved, next.run(ctx, operation_name)).await;
        let ulids = self
            .ulids
            .lock()
            .map(|mut slot| std::mem::take(&mut *slot))
            .unwrap_or_default();
        // The old ID form first, then what the resolvers noted (a deprecated query, ADR 0087).
        let mut deprecations = Vec::new();
        if old_form_used(state, &ulids).await {
            deprecations.push(crate::meta::ULID_ID_INPUT);
        }
        for id in crate::meta::noted() {
            if !deprecations.contains(&id) {
                deprecations.push(id);
            }
        }
        if !deprecations.is_empty() {
            response.extensions.insert(
                "deprecations".to_owned(),
                GqlValue::List(
                    deprecations
                        .into_iter()
                        .map(|id| GqlValue::String(id.to_owned()))
                        .collect(),
                ),
            );
        }
        if let Err(err) = publish_value(state, &mut response.data).await {
            // The ULIDs stay: still valid IDs, only in the old form.
            tracing::warn!(code = err.code, "translating public IDs failed");
        }
        response
    }
}

/// Whether any of these ULIDs names an account, emote or set (other ULIDs are not deprecated),
/// which is then noted for the request's `Deprecation` headers (ADR 0027).
async fn old_form_used(state: &AppState, ulids: &[Uuid]) -> bool {
    if ulids.is_empty() {
        return false;
    }
    let used = publics(state, ulids)
        .await
        .is_ok_and(|found| !found.is_empty());
    if used {
        crate::meta::note(crate::meta::ULID_ID_INPUT);
    }
    used
}

/// The rows of these Snowflakes, among accounts, emotes and sets; unknown ones are left out.
/// The pairs this instance has seen come from its [`IdMap`]; only the others are looked up.
async fn resolve(state: &AppState, found: &[i64]) -> Result<HashMap<i64, Uuid>, ApiError> {
    if found.is_empty() {
        return Ok(HashMap::new());
    }
    let (mut known, unknown) = state.ids.rows(found);
    if unknown.is_empty() {
        return Ok(known);
    }
    let mut conn = conn(state).await?;
    let fresh = public_ids::resolve(&mut conn, &unknown)
        .await
        .map_err(db_error)?;
    drop(conn);
    state
        .ids
        .learn(fresh.iter().map(|(public, id)| (*public, *id)));
    known.extend(fresh);
    Ok(known)
}

/// The Snowflakes of these rows, among accounts, emotes and sets; other IDs are left out. The
/// pairs this instance has seen come from its [`IdMap`]; only the others are looked up.
pub async fn publics(state: &AppState, ids: &[Uuid]) -> Result<HashMap<Uuid, i64>, ApiError> {
    let (known, unknown) = state.ids.publics(ids);
    if unknown.is_empty() {
        return Ok(known);
    }
    let mut conn = conn(state).await?;
    look_up(state, &mut conn, known, &unknown).await
}

/// [`publics`] for a caller that holds a connection already.
pub async fn publics_on(
    state: &AppState,
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, i64>, ApiError> {
    let (known, unknown) = state.ids.publics(ids);
    if unknown.is_empty() {
        return Ok(known);
    }
    look_up(state, conn, known, &unknown).await
}

/// `known` and what the database has for `unknown`, which the [`IdMap`] then remembers.
async fn look_up(
    state: &AppState,
    conn: &mut PgConnection,
    mut known: HashMap<Uuid, i64>,
    unknown: &[Uuid],
) -> Result<HashMap<Uuid, i64>, ApiError> {
    let fresh = public_ids::publics(conn, unknown).await.map_err(db_error)?;
    state
        .ids
        .learn(fresh.iter().map(|(id, public)| (*public, *id)));
    known.extend(fresh);
    Ok(known)
}

fn ulid_of(text: &str) -> Option<Uuid> {
    cyex_tv_db::ids::is_ulid(text)
        .then(|| cyex_tv_db::ids::from_text(text))
        .flatten()
}

fn embedded(text: &str) -> Option<serde_json::Value> {
    let trimmed = text.trim_start();
    (trimmed.starts_with('{') || trimmed.starts_with('['))
        .then(|| serde_json::from_str(text).ok())
        .flatten()
}

fn collect(value: &GqlValue, out: &mut HashSet<Uuid>) {
    match value {
        GqlValue::Object(map) => {
            for (key, v) in map {
                let key = key.as_str();
                match v {
                    GqlValue::String(s) if public_ids::is_id_key(key) => out.extend(ulid_of(s)),
                    GqlValue::List(items) if public_ids::is_id_key(key) => {
                        for item in items {
                            match item {
                                GqlValue::String(s) => out.extend(ulid_of(s)),
                                other => collect(other, out),
                            }
                        }
                    }
                    GqlValue::String(s) if public_ids::is_embedded_json_key(key) => {
                        if let Some(inner) = embedded(s) {
                            public_ids::collect_json(&inner, out);
                        }
                    }
                    other => collect(other, out),
                }
            }
        }
        GqlValue::List(items) => items.iter().for_each(|v| collect(v, out)),
        _ => {}
    }
}

fn swap(text: &mut String, map: &HashMap<Uuid, i64>) {
    if let Some(public) = ulid_of(text).and_then(|id| map.get(&id)) {
        *text = public.to_string();
    }
}

fn replace(value: &mut GqlValue, map: &HashMap<Uuid, i64>) {
    match value {
        GqlValue::Object(obj) => {
            for (key, v) in obj.iter_mut() {
                let key: &Name = key;
                let id_key = public_ids::is_id_key(key.as_str());
                let json_key = public_ids::is_embedded_json_key(key.as_str());
                match v {
                    GqlValue::String(s) if id_key => swap(s, map),
                    GqlValue::List(items) if id_key => {
                        for item in items {
                            match item {
                                GqlValue::String(s) => swap(s, map),
                                other => replace(other, map),
                            }
                        }
                    }
                    GqlValue::String(s) if json_key => {
                        if let Some(mut inner) = embedded(s) {
                            public_ids::replace_json(&mut inner, map);
                            if let Ok(text) = serde_json::to_string(&inner) {
                                *s = text;
                            }
                        }
                    }
                    other => replace(other, map),
                }
            }
        }
        GqlValue::List(items) => items.iter_mut().for_each(|v| replace(v, map)),
        _ => {}
    }
}

/// Translates a GraphQL answer in place.
pub async fn publish_value(state: &AppState, value: &mut GqlValue) -> Result<(), ApiError> {
    let mut found = HashSet::new();
    collect(value, &mut found);
    if found.is_empty() {
        return Ok(());
    }
    let found: Vec<Uuid> = found.into_iter().collect();
    let map = publics(state, &found).await?;
    if !map.is_empty() {
        replace(value, &map);
    }
    Ok(())
}

/// `value` as JSON, and the rows its ID fields name.
fn with_rows<T: Serialize>(value: &T) -> Result<(serde_json::Value, Vec<Uuid>), ApiError> {
    let json = serde_json::to_value(value).map_err(|_| ApiError::internal())?;
    let mut found = HashSet::new();
    public_ids::collect_json(&json, &mut found);
    Ok((json, found.into_iter().collect()))
}

/// A REST answer as JSON, with Snowflakes in its ID fields.
pub async fn publish<T: Serialize>(
    state: &AppState,
    value: &T,
) -> Result<serde_json::Value, ApiError> {
    let (mut json, found) = with_rows(value)?;
    let map = publics(state, &found).await?;
    if !map.is_empty() {
        public_ids::replace_json(&mut json, &map);
    }
    Ok(json)
}

/// [`publish`] for a caller that holds a connection already: taking a second one from the pool
/// while holding the first can leave every request waiting for the others.
pub async fn publish_on<T: Serialize>(
    state: &AppState,
    conn: &mut PgConnection,
    value: &T,
) -> Result<serde_json::Value, ApiError> {
    let (mut json, found) = with_rows(value)?;
    let map = publics_on(state, conn, &found).await?;
    if !map.is_empty() {
        public_ids::replace_json(&mut json, &map);
    }
    Ok(json)
}

/// An ID from a REST path or form, as the ULID text the handlers parse: a known Snowflake
/// becomes its row's ULID; anything else is passed on as it came.
pub async fn canonical(state: &AppState, text: &str) -> Result<String, ApiError> {
    let Some(public) = public_ids::parse(text.trim()) else {
        if let Some(id) = ulid_of(text.trim()) {
            old_form_used(state, &[id]).await;
        }
        return Ok(text.to_owned());
    };
    Ok(resolve(state, &[public])
        .await?
        .get(&public)
        .map_or_else(|| text.to_owned(), |id| cyex_tv_db::ids::to_text(*id)))
}

/// [`canonical`] for many IDs in one lookup (the bulk reads, ADR 0035), in the order given.
pub async fn canonical_many(state: &AppState, texts: &[String]) -> Result<Vec<String>, ApiError> {
    let publics: Vec<i64> = texts
        .iter()
        .filter_map(|t| public_ids::parse(t.trim()))
        .collect();
    let ulids: Vec<Uuid> = texts.iter().filter_map(|t| ulid_of(t.trim())).collect();
    if !ulids.is_empty() {
        old_form_used(state, &ulids).await;
    }
    if publics.is_empty() {
        return Ok(texts.to_vec());
    }
    let map = resolve(state, &publics).await?;
    Ok(texts
        .iter()
        .map(|t| {
            public_ids::parse(t.trim())
                .and_then(|p| map.get(&p))
                .map_or_else(|| t.clone(), |id| cyex_tv_db::ids::to_text(*id))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use async_graphql::indexmap::IndexMap;

    use super::*;

    fn object(fields: Vec<(&str, GqlValue)>) -> GqlValue {
        GqlValue::Object(
            fields
                .into_iter()
                .map(|(k, v)| (Name::new(k), v))
                .collect::<IndexMap<_, _>>(),
        )
    }

    #[test]
    fn graphql_answers_are_translated_in_id_fields_only() {
        let set = cyex_tv_db::ids::new_id();
        let role = cyex_tv_db::ids::new_id();
        let s = cyex_tv_db::ids::to_text(set);
        let r = cyex_tv_db::ids::to_text(role);
        let mut value = object(vec![(
            "data",
            object(vec![
                ("id", GqlValue::String(s.clone())),
                ("name", GqlValue::String(s.clone())),
                ("roleId", GqlValue::String(r.clone())),
                (
                    "setIds",
                    GqlValue::List(vec![GqlValue::String(s.clone()), GqlValue::Null]),
                ),
                ("after", GqlValue::String(format!(r#"{{"set_id":"{s}"}}"#))),
            ]),
        )]);
        let mut found = HashSet::new();
        collect(&value, &mut found);
        assert_eq!(found, HashSet::from([set, role]));
        replace(&mut value, &HashMap::from([(set, 99)]));
        let GqlValue::Object(top) = &value else {
            unreachable!()
        };
        let GqlValue::Object(d) = &top["data"] else {
            unreachable!()
        };
        assert_eq!(d["id"], GqlValue::String("99".into()));
        assert_eq!(d["name"], GqlValue::String(s), "only ID fields change");
        assert_eq!(d["roleId"], GqlValue::String(r));
        assert_eq!(
            d["setIds"],
            GqlValue::List(vec![GqlValue::String("99".into()), GqlValue::Null])
        );
        assert_eq!(d["after"], GqlValue::String(r#"{"set_id":"99"}"#.into()));
    }

    #[test]
    fn the_id_map_answers_what_it_learned_both_ways_and_nothing_else() {
        let map = IdMap::new(100);
        let (a, b, c) = (
            cyex_tv_db::ids::new_id(),
            cyex_tv_db::ids::new_id(),
            cyex_tv_db::ids::new_id(),
        );
        assert_eq!(map.rows(&[1, 2]), (HashMap::new(), vec![1, 2]));
        map.learn([(1, a), (2, b)]);
        assert_eq!(map.len(), 2);
        // Known ones are answered; the unknown one is what the database is asked for.
        let (known, unknown) = map.rows(&[1, 3, 2]);
        assert_eq!(known, HashMap::from([(1, a), (2, b)]));
        assert_eq!(unknown, vec![3]);
        let (known, unknown) = map.publics(&[c, b, a]);
        assert_eq!(known, HashMap::from([(a, 1), (b, 2)]));
        assert_eq!(unknown, vec![c]);
        // An ID that named nothing is not remembered: it is asked for again, and found once
        // its row exists.
        let (_, unknown) = map.rows(&[3]);
        assert_eq!(unknown, vec![3]);
        map.learn([(3, c)]);
        assert_eq!(map.rows(&[3]), (HashMap::from([(3, c)]), Vec::new()));
        assert_eq!(map.publics(&[c]), (HashMap::from([(c, 3)]), Vec::new()));
    }

    #[test]
    fn the_id_map_stays_bounded_and_consistent() {
        let map = IdMap::new(64);
        let ids: Vec<Uuid> = (0..1000).map(|_| cyex_tv_db::ids::new_id()).collect();
        for (n, id) in ids.iter().enumerate() {
            map.learn([(n as i64, *id)]);
            assert!(map.len() <= 64);
        }
        assert!(map.len() >= 32, "only half goes when it is full");
        let pairs = map.pairs();
        assert_eq!(pairs.rows.len(), pairs.publics.len());
        for (public, id) in &pairs.rows {
            assert_eq!(pairs.publics.get(id), Some(public));
            assert_eq!(ids[usize::try_from(*public).unwrap()], *id);
        }
        drop(pairs);
        // The newest pair is always there.
        assert_eq!(map.rows(&[999]).0.get(&999), Some(&ids[999]));
        // Learning a known pair again changes nothing.
        let before = map.len();
        map.learn([(999, ids[999])]);
        assert_eq!(map.len(), before);
    }

    /// An instance with no database to reach: whatever answers here came from the map.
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
    async fn known_ids_are_translated_without_the_database() {
        let state = offline_state();
        let set = cyex_tv_db::ids::new_id();
        let owner = cyex_tv_db::ids::new_id();
        let ulid = cyex_tv_db::ids::to_text(set);
        state.ids.learn([(41, set), (42, owner)]);

        // A path's Snowflake becomes its row's ULID.
        assert_eq!(canonical(&state, "41").await.unwrap(), ulid);
        assert_eq!(
            canonical_many(&state, &["41".to_owned(), "x".to_owned(), "42".to_owned()])
                .await
                .unwrap(),
            vec![
                ulid.clone(),
                "x".to_owned(),
                cyex_tv_db::ids::to_text(owner)
            ]
        );
        // An answer's ULIDs become their Snowflakes.
        let answer = serde_json::json!({
            "id": ulid,
            "name": "Main",
            "owner": { "id": cyex_tv_db::ids::to_text(owner) },
        });
        assert_eq!(
            publish(&state, &answer).await.unwrap(),
            serde_json::json!({ "id": "41", "name": "Main", "owner": { "id": "42" } })
        );
        let mut value = object(vec![("setId", GqlValue::String(ulid.clone()))]);
        publish_value(&state, &mut value).await.unwrap();
        assert_eq!(
            value,
            object(vec![("setId", GqlValue::String("41".into()))])
        );
        assert_eq!(
            publics(&state, &[set]).await.unwrap(),
            HashMap::from([(set, 41)])
        );
        // An answer without IDs needs nothing.
        let plain = serde_json::json!({ "name": "Main" });
        assert_eq!(publish(&state, &plain).await.unwrap(), plain);

        // One the map doesn't know still goes to the database (unreachable here), and is not
        // remembered as missing.
        assert!(canonical(&state, "43").await.is_err());
        let unknown =
            serde_json::json!({ "id": cyex_tv_db::ids::to_text(cyex_tv_db::ids::new_id()) });
        assert!(publish(&state, &unknown).await.is_err());
        assert_eq!(state.ids.len(), 2);
    }

    #[test]
    fn variables_are_read_for_snowflakes() {
        let mut out = Vec::new();
        strings_in(
            &object(vec![
                ("setId", GqlValue::String("1314628736410763264".into())),
                (
                    "ids",
                    GqlValue::List(vec![GqlValue::String("12".into()), GqlValue::Null]),
                ),
                ("name", GqlValue::String("wave".into())),
            ]),
            &mut out,
        );
        assert_eq!(out, vec![1_314_628_736_410_763_264, 12]);
    }
}
