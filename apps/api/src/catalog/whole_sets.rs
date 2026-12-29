//! Whole sets in memory. A set's emotes are nearly all of it, and while an answer is made of them
//! each takes 20 to 30 KB: an instance (512 MB) has room for a few full sets at a time, not for a
//! hundred. So a set is opened without them ([`OpenSet`]), and whoever reads them takes a place
//! for each here first, and waits when there are none.
//!
//! The REST reads of the chat clients and GraphQL have places of their own, so neither waits for
//! the other; together they are 4.000 emotes, 80 to 120 MB. Reads of more than [`LANE`] emotes come
//! up one at a time ([`BIG`]), and the small ones that queued behind one get in before the next. One
//! of GraphQL takes every place of GraphQL (a set has at most [`WHOLE_SET_MAX`] emotes there), so the
//! chat clients read on next to it. One of REST takes every place of both, GraphQL's first: its
//! answers may hold theirs for seconds, and the chat clients read on meanwhile. A small read only
//! ever takes places of its own kind, so nobody who holds some waits for someone who waits for them.
//! Places are held while a set is read and written into the answer. What a GraphQL answer has
//! written already counts in its size (`gql::AnswerCap`).
//!
//! [`set_body`] makes the REST answer of a set, which a whole chat asks for at once. A big set is
//! read, written and packed [`views::PART`] emotes at a time, so 10.000 of them (about 60 MB of
//! JSON) are never in memory together: it only takes the places of one part, and [`PACKS`] of them
//! are made at a time.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use cyex_tv_shared::ratelimit::{OpenCap, OpenSlot};
use tokio::sync::{Mutex, MutexGuard, OwnedMutexGuard, Semaphore, SemaphorePermit};

use super::*;
use crate::emote_slots::WHOLE_SET_MAX;
use crate::public_ids;
use crate::read_cache::{Body, Packing};
use crate::views::{OpenSet, Parts};

/// The emotes of whole sets that REST reads hold at a time, and that GraphQL answers do. A read of
/// more takes every place of its kind, one of REST GraphQL's as well.
const LANE: u32 = 2_000;
/// A set with more emotes than this is packed while it is read: its JSON, 6 KB an emote, would
/// soon be too much for one entry of the read cache.
const PACK_FROM: u32 = 1_000;
/// The most emotes the whole sets of one GraphQL answer have together.
pub const ANSWER_EMOTES_MAX: u32 = 8_000;
/// GraphQL answers with whole sets that one account, or one IP signed out, gets at a time.
pub const WHOLE_SET_ANSWERS: u32 = 2;
/// How long a read waits for its places.
const WAIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });

/// Big REST answers packed at a time. What each does takes a processor for seconds.
const PACKS: usize = 2;
/// How long one waits for its turn. It holds nothing meanwhile and the whole chat waits for the
/// same one, so it may take longer than a read: after a restart many come up at once.
const PACK_WAIT: Duration = Duration::from_secs(60);
// Smaller sets are read next to them.
const _: () = assert!(PACKS * views::PART < LANE as usize);

static PACKING: Semaphore = Semaphore::const_new(PACKS);
static REST: Semaphore = Semaphore::const_new(LANE as usize);
static GQL: Semaphore = Semaphore::const_new(LANE as usize);
/// Held by the one read of more than [`LANE`] emotes that is on or waits for its places.
static BIG: Mutex<()> = Mutex::const_new(());

/// Whose places a read takes.
pub(crate) enum Reader<'a> {
    /// The REST reads'.
    Rest,
    /// GraphQL's, for a request of `person`, who has a cap on answers in `answers`.
    Gql {
        answers: &'a OpenCap,
        answer: &'a AnswerSets,
        person: String,
    },
    /// GraphQL's, for the one read that goes through all of an account's sets by itself.
    Export,
}

/// Places for emotes, free again when it is dropped.
#[derive(Default)]
pub(crate) struct Places {
    /// Dropped before `_big`, so whoever waits for them is ahead of the next big read.
    _held: Vec<SemaphorePermit<'static>>,
    _big: Option<MutexGuard<'static, ()>>,
    _turn: Option<OwnedMutexGuard<Option<OpenSlot>>>,
}

fn busy() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "busy",
        "Too many big sets are being read right now. Try again in a moment.",
    )
    .retry_after(5)
}

/// Places for `emotes` in `lane`. More than it has are all of its places, after all of `also`.
async fn take(
    lane: &'static Semaphore,
    also: Option<&'static Semaphore>,
    emotes: u32,
) -> ApiResult<Places> {
    let mut places = Places::default();
    let taking = async {
        if emotes > LANE {
            places._big = Some(BIG.lock().await);
            for lane in also.into_iter().chain([lane]) {
                places._held.push(lane.acquire_many(LANE).await.ok()?);
            }
        } else {
            places._held.push(lane.acquire_many(emotes).await.ok()?);
        }
        Some(())
    };
    match tokio::time::timeout(WAIT, taking).await {
        Ok(Some(())) => Ok(places),
        _ => Err(busy()),
    }
}

impl Reader<'_> {
    /// Places for `emotes`; `busy` when there are none for [`WAIT`]. A GraphQL request reads one
    /// thing at a time, and first waits until its person has fewer than [`WHOLE_SET_ANSWERS`]
    /// other answers.
    pub(crate) async fn places(&self, emotes: u32) -> ApiResult<Places> {
        if emotes == 0 {
            return Ok(Places::default());
        }
        let mut turn = None;
        if let Self::Gql {
            answers,
            answer,
            person,
        } = self
        {
            let mut own = answer.turn.clone().lock_owned().await;
            if own.is_none() {
                let slot = tokio::time::timeout(WAIT, answers.take(person)).await;
                *own = Some(slot.map_err(|_| busy())?);
            }
            turn = Some(own);
        }
        let taking = match self {
            Self::Rest => take(&REST, Some(&GQL), emotes),
            Self::Gql { .. } | Self::Export => take(&GQL, None, emotes),
        };
        let mut places = taking.await?;
        places._turn = turn;
        Ok(places)
    }
}

fn emotes_of(sets: &[OpenSet]) -> u32 {
    sets.iter()
        .map(|set| set.facts().slots_used)
        .fold(0, u32::saturating_add)
}

/// Reads the emotes of `sets`. Keep the places until the sets are written into the answer.
pub(crate) async fn whole_sets(
    state: &AppState,
    reader: &Reader<'_>,
    sets: Vec<OpenSet>,
) -> ApiResult<(Vec<EmoteSet>, Places)> {
    if sets.is_empty() {
        return Ok((Vec::new(), Places::default()));
    }
    let emotes = emotes_of(&sets);
    let places = reader.places(emotes).await?;
    let mut conn = conn(state).await?;
    if emotes as usize <= views::PART {
        let whole = views::with_emotes(&mut conn, sets, &state.cdn_url).await;
        return Ok((whole.map_err(db_error)?, places));
    }
    let mut tx = snapshot(&mut conn).await?;
    let whole = views::with_emotes(&mut tx, sets, &state.cdn_url)
        .await
        .map_err(db_error)?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok((whole, places))
}

/// A transaction whose reads all see the same moment.
async fn snapshot(conn: &mut PgConnection) -> ApiResult<sqlx::Transaction<'_, sqlx::Postgres>> {
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(sqlx_error)?;
    Ok(tx)
}

/// [`whole_sets`] for one.
pub(crate) async fn whole_set(
    state: &AppState,
    reader: &Reader<'_>,
    set: OpenSet,
) -> ApiResult<(EmoteSet, Places)> {
    let (mut sets, places) = whole_sets(state, reader, vec![set]).await?;
    Ok((sets.pop().ok_or_else(ApiError::internal)?, places))
}

/// A set's REST answer (`GET /v1/sets/{id}`), which its full resync is made of too.
pub(crate) async fn set_body(state: &AppState, set: OpenSet) -> ApiResult<Arc<Body>> {
    if set.facts().slots_used > PACK_FROM {
        // On its own, so it is finished and kept even when whoever asked first is gone.
        let state = state.clone();
        let build = tokio::spawn(async move { packed_body(&state, &set).await });
        return build.await.map_err(|_| ApiError::internal())?;
    }
    let (set, _places) = whole_set(state, &Reader::Rest, set).await?;
    let published = public_ids::publish(state, &set).await?;
    drop(set);
    let resync = resync_start(&published)?;
    let json = serde_json::to_vec(&published).map_err(|_| ApiError::internal())?;
    Ok(Arc::new(Body::of_set(json, resync.into())))
}

async fn packed_body(state: &AppState, set: &OpenSet) -> ApiResult<Arc<Body>> {
    let (id, facts) = (set.id(), set.facts());
    if let Some(body) = state.reads.same_set(id, facts) {
        return Ok(body);
    }
    let turn = tokio::time::timeout(PACK_WAIT, PACKING.acquire()).await;
    let _turn = turn.map_err(|_| busy())?.map_err(|_| busy())?;
    let _places = Reader::Rest.places(views::PART as u32).await?;
    // Someone else may have built it while this one waited.
    if let Some(body) = state.reads.same_set(id, facts) {
        return Ok(body);
    }
    let failed = |_| ApiError::internal();
    let mut conn = conn(state).await?;
    let mut tx = snapshot(&mut conn).await?;
    let mut published = public_ids::publish_on(state, &mut tx, facts).await?;
    let resync = resync_start(&published)?;
    if let Some(fields) = published.as_object_mut() {
        fields.remove("emotes");
    }
    let mut start = serde_json::to_vec(&published).map_err(|_| ApiError::internal())?;
    start.pop();
    start.extend_from_slice(b",\"emotes\":[");
    let mut packing = Packing::default();
    packing.add(&start).map_err(failed)?;
    let mut parts = Parts::of(set);
    let mut first = true;
    while let Some(emotes) = parts
        .next(&mut tx, &state.cdn_url)
        .await
        .map_err(db_error)?
    {
        if emotes.is_empty() {
            continue;
        }
        let emotes = public_ids::publish_on(state, &mut tx, &emotes).await?;
        let list = serde_json::to_vec(&emotes).map_err(|_| ApiError::internal())?;
        if !first {
            packing.add(b",").map_err(failed)?;
        }
        first = false;
        // Without the brackets of the part's own list.
        packing.add(&list[1..list.len() - 1]).map_err(failed)?;
    }
    tx.commit().await.map_err(sqlx_error)?;
    packing.add(b"]}").map_err(failed)?;
    let body = Arc::new(packing.finish(resync.into()).map_err(failed)?);
    state.reads.keep_set(id, facts.clone(), body.clone());
    Ok(body)
}

/// The JSON of a set's full resync (`GET /v1/sets/{id}?since=`) up to where the set goes, from the
/// set as it is answered. After the set comes the version it was asked from.
fn resync_start(set: &serde_json::Value) -> ApiResult<Vec<u8>> {
    let text = |field: &str| set[field].as_str().unwrap_or_default().to_owned();
    let mut answer = json!(SetChanges {
        id: text("id"),
        version: set["version"].as_i64().unwrap_or_default(),
        since: 0,
        full: true,
        set: None,
        name: text("name"),
        added: Vec::new(),
        renamed: Vec::new(),
        updated: Vec::new(),
        removed_ids: Vec::new(),
        removed_names: Vec::new(),
    });
    if let Some(fields) = answer.as_object_mut() {
        fields.remove("since");
        fields.remove("set");
    }
    let mut start = serde_json::to_vec(&answer).map_err(|_| ApiError::internal())?;
    start.pop();
    start.extend_from_slice(b",\"set\":");
    Ok(start)
}

/// The whole sets a GraphQL answer is made of: `public_ids::PublicIds` gives each request one of
/// these.
#[derive(Default)]
pub struct AnswerSets {
    /// The emotes of the sets asked for so far.
    emotes: std::sync::Mutex<u32>,
    /// Held by the one read that is on, with the request's place among its person's answers.
    turn: Arc<Mutex<Option<OpenSlot>>>,
}

impl AnswerSets {
    /// Counts `sets` to the answer, which has at most [`ANSWER_EMOTES_MAX`] emotes in whole sets
    /// (`too_many`); a set alone may have more, up to [`WHOLE_SET_MAX`].
    pub(crate) fn count(&self, sets: &[OpenSet]) -> ApiResult<()> {
        self.add(emotes_of(sets), sets.len() == 1)
    }

    fn add(&self, emotes: u32, one_set: bool) -> ApiResult<()> {
        let mut so_far = self
            .emotes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let together = so_far.saturating_add(emotes);
        let alone = one_set && *so_far == 0;
        if alone && emotes > WHOLE_SET_MAX {
            return Err(ApiError::limit(
                "too_many",
                format!(
                    "This set has more than {} emotes. Read them in pages.",
                    dotted(WHOLE_SET_MAX)
                ),
                WHOLE_SET_MAX,
                emotes,
            ));
        }
        if together > ANSWER_EMOTES_MAX && !alone {
            return Err(ApiError::limit(
                "too_many",
                format!(
                    "These sets have more than {} emotes together. Ask for fewer sets at once, or read their emotes in pages.",
                    dotted(ANSWER_EMOTES_MAX)
                ),
                ANSWER_EMOTES_MAX,
                together,
            ));
        }
        *so_far = together;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The places are the process's, so the tests take turns with them.
    static ALONE: Mutex<()> = Mutex::const_new(());

    async fn ask(
        answers: &OpenCap,
        answer: &AnswerSets,
        person: &str,
        emotes: u32,
    ) -> ApiResult<Places> {
        let reader = Reader::Gql {
            answers,
            answer,
            person: person.to_owned(),
        };
        reader.places(emotes).await
    }

    /// Whether `taking` is still waiting a moment later.
    async fn waits(taking: &mut (impl Future<Output = ApiResult<Places>> + Unpin)) -> bool {
        tokio::time::timeout(Duration::from_millis(50), taking)
            .await
            .is_err()
    }

    #[test]
    fn a_resync_starts_with_everything_but_the_set_and_since() {
        let set = json!({ "id": "7", "name": "a \"b\"", "version": 3, "emotes": [] });
        let mut text = resync_start(&set).unwrap();
        text.extend(serde_json::to_vec(&set).unwrap());
        text.extend(b",\"since\":9}");
        let answer: serde_json::Value = serde_json::from_slice(&text).unwrap();
        assert_eq!(
            answer,
            json!({
                "id": "7", "version": 3, "since": 9, "full": true, "set": set, "name": "a \"b\"",
                "added": [], "renamed": [], "updated": [], "removed_ids": [], "removed_names": [],
            })
        );
    }

    /// A slot whose emote is animated and has every file, with a path nobody else's has.
    fn full_slot(n: usize) -> SetEmote {
        use cyex_tv_shared::model::{
            AccountSummary, Emote, EmoteApprovals, EmoteFile, EmoteFlags, EmoteProcessing,
            EmoteState, EmoteVisibility, ImageFormat,
        };
        use sha2::Digest;
        let hash = |text: String| -> String {
            let hash = sha2::Sha256::digest(text);
            hash.iter().map(|b| format!("{b:02x}")).collect()
        };
        let person = |n: usize| AccountSummary {
            id: (820_000_000_000_000_000 + n * 7_919).to_string(),
            display_name: format!("Person_{n}"),
            avatar: Some(format!(
                "https://static-cdn.jtvnw.net/jtv_user_pictures/{}-300x300.png",
                &hash(format!("avatar {n}"))[..36]
            )),
            avatar_custom: None,
            avatar_platform: Some(format!(
                "https://static-cdn.jtvnw.net/jtv_user_pictures/{}-300x300.png",
                &hash(format!("avatar {n}"))[..36]
            )),
        };
        let host = format!("https://cdn.cyex.tv/emotes/{}", hash(format!("emote {n}")));
        let mut files = Vec::new();
        for (scale, side) in [(1, 32), (2, 64), (3, 96), (4, 128), (8, 256)] {
            for (format, kind) in [(ImageFormat::Webp, "webp"), (ImageFormat::Avif, "avif")] {
                for (is_static, still) in [(false, ""), (true, "_static")] {
                    files.push(EmoteFile {
                        name: format!("{scale}x{still}.{kind}"),
                        format,
                        scale,
                        width: side,
                        height: side,
                        size: u32::try_from(1_000 + n * 7_919 % 90_000).unwrap() * u32::from(scale),
                        is_static,
                        url: String::new(),
                        mime: String::new(),
                    });
                }
            }
        }
        let owner = person(n % 3_000);
        SetEmote {
            name: format!("emoteName{n}"),
            zero_width: false,
            added_by: Some(owner.id.clone()),
            added_by_user: Some(person(n % 5)),
            added_at: "2026-12-29T12:00:00.123456Z".to_owned(),
            emote: Emote {
                id: (810_000_000_000_000_000 + n * 104_729).to_string(),
                name: format!("emoteName{n}"),
                owner: Some(owner),
                state: EmoteState::Approved,
                processing: EmoteProcessing::Ready,
                flags: EmoteFlags::default(),
                visibility: EmoteVisibility::Public,
                approvals: EmoteApprovals::default(),
                animated: true,
                tags: vec![format!("tag{}", n % 400), "reaction".to_owned()],
                files: EmoteFile::with_urls(files, &host),
                host,
                created_at: "2026-12-01T12:00:00.123456Z".to_owned(),
                channel_count: u32::try_from(n % 1_000).unwrap(),
                merged_into: None,
                deleted: None,
                upload_country: None,
                upload_region: None,
                name_script: None,
                frame_count: None,
            },
        }
    }

    /// What a slot takes in memory: itself, its files and the texts of those.
    fn memory_of(slot: &SetEmote) -> usize {
        let files: usize = slot
            .emote
            .files
            .iter()
            .map(|f| std::mem::size_of_val(f) + f.name.len() + f.url.len() + f.mime.len())
            .sum();
        std::mem::size_of_val(slot) + files
    }

    /// 10.000 emotes with every file: about 60 MB of JSON and 70 MB of structs, which nothing holds
    /// at once, and a packed body the read cache keeps for everyone.
    #[test]
    fn a_set_of_10_000_emotes_is_packed_small_enough_to_be_shared() {
        let mut packing = Packing::default();
        let (mut json, mut memory) = (0, 0);
        for first in (0..10_000).step_by(views::PART) {
            let part: Vec<SetEmote> = (first..first + views::PART).map(full_slot).collect();
            memory += part.iter().map(memory_of).sum::<usize>();
            let text = serde_json::to_vec(&part).unwrap();
            json += text.len();
            packing.add(&text).unwrap();
        }
        let body = Arc::new(packing.finish(bytes::Bytes::new()).unwrap());
        let packed = body.gzip().unwrap().len();
        const MB: usize = 1024 * 1024;
        println!("10.000 emotes: {json} B of JSON, {memory} B of structs, {packed} B packed");
        assert!((40 * MB..80 * MB).contains(&json), "{json}");
        assert!((40 * MB..100 * MB).contains(&memory), "{memory}");
        assert!(packed < 8 * MB, "{packed}");
        // A set that isn't packed fits an entry of the cache as well.
        let plain = json / 10_000 * PACK_FROM as usize;
        assert!(
            plain + plain / 4 < crate::read_cache::MAX_BYTES / 4,
            "{plain}"
        );

        let cache = crate::read_cache::ReadCache::new(Duration::from_secs(60));
        cache.put("set:big", Some(body.clone()));
        assert_eq!(cache.peek("set:big"), Some(Some(body.clone())));
        let id = ids::new_id();
        let facts: EmoteSet = serde_json::from_value(json!({
            "id": "1", "name": "Big", "kind": "channel", "owner": null, "capacity": 10_000,
            "emotes": [], "slots_used": 10_000, "version": 5,
        }))
        .unwrap();
        cache.keep_set(id, facts.clone(), body.clone());
        assert!(cache.same_set(id, &facts).is_some());
        // An emote changed somewhere leaves it; a change that names the set doesn't.
        cache.clear();
        assert!(cache.same_set(id, &facts).is_some());
        cache.forget(&crate::read_cache::set_key(id));
        assert!(cache.same_set(id, &facts).is_none());
        cache.keep_set(id, facts.clone(), body);
        let newer = EmoteSet {
            version: 6,
            ..facts
        };
        assert!(cache.same_set(id, &newer).is_none());
    }

    #[tokio::test]
    async fn rest_and_graphql_reads_dont_wait_for_each_other() {
        let _alone = ALONE.lock().await;
        let answers = OpenCap::new(WHOLE_SET_ANSWERS);
        let (one, two) = (AnswerSets::default(), AnswerSets::default());
        let gql = ask(&answers, &one, "a", LANE).await.unwrap();
        let mut next_gql = Box::pin(ask(&answers, &two, "b", 1));
        assert!(waits(&mut next_gql).await);
        // One without emotes needs none.
        ask(&answers, &two, "c", 0).await.unwrap();
        let rest = Reader::Rest.places(LANE).await.unwrap();
        let mut next_rest = Box::pin(async { Reader::Rest.places(1).await });
        assert!(waits(&mut next_rest).await);
        drop(gql);
        next_gql.await.unwrap();
        assert!(waits(&mut next_rest).await);
        drop(rest);
        next_rest.await.unwrap();

        // Nor for a big one of GraphQL, which only other GraphQL reads and big ones wait for.
        let big = ask(&answers, &one, "a", WHOLE_SET_MAX).await.unwrap();
        let rest = Reader::Rest.places(LANE).await.unwrap();
        let mut small = Box::pin(ask(&answers, &two, "b", 1));
        assert!(waits(&mut small).await);
        drop(rest);
        let mut big_rest = Box::pin(async { Reader::Rest.places(LANE + 1).await });
        assert!(waits(&mut big_rest).await);
        // Waiting for its turn, that one keeps no small one out.
        drop(Reader::Rest.places(LANE).await.unwrap());
        drop(big);
        drop(small.await.unwrap());
        drop(big_rest.await.unwrap());
    }

    #[tokio::test]
    async fn a_big_rest_read_is_alone_and_small_ones_go_before_the_next() {
        let _alone = ALONE.lock().await;
        let answers = OpenCap::new(WHOLE_SET_ANSWERS);
        let [one, two] = std::array::from_fn(|_| AnswerSets::default());
        // It waits for whoever is reading, of either kind.
        let small = Reader::Export.places(1).await.unwrap();
        let mut big = Box::pin(async { Reader::Rest.places(LANE + 1).await });
        assert!(waits(&mut big).await);
        drop(small);
        let big = big.await.unwrap();
        // Then nobody else reads, big or small, over REST or GraphQL.
        let mut next = Box::pin(ask(&answers, &one, "a", 10_000));
        assert!(waits(&mut next).await);
        let mut rest = Box::pin(async { Reader::Rest.places(1).await });
        let mut gql = Box::pin(ask(&answers, &two, "b", 1));
        assert!(waits(&mut rest).await);
        assert!(waits(&mut gql).await);
        drop(big);
        // The next big one was there first, and still the small ones don't wait for it.
        let (rest, gql) = (rest.await.unwrap(), gql.await.unwrap());
        assert!(waits(&mut next).await);
        drop((rest, gql));
        drop(next.await.unwrap());
        // Given up while it waits, it leaves every place free.
        let small = Reader::Export.places(1).await.unwrap();
        let mut gone = Box::pin(async { Reader::Rest.places(LANE + 1).await });
        assert!(waits(&mut gone).await);
        drop(gone);
        drop(Reader::Rest.places(LANE).await.unwrap());
        drop(small);
    }

    #[tokio::test]
    async fn nobody_waits_longer_than_a_while_and_they_get_busy() {
        let _alone = ALONE.lock().await;
        let big = Reader::Rest.places(LANE + 1).await.unwrap();
        let small = async { Reader::Export.places(1).await };
        let next = async { Reader::Rest.places(9_000).await };
        let (small, next) = tokio::join!(small, next);
        assert_eq!(small.err().map(|e| e.code), Some("busy"));
        assert_eq!(next.err().map(|e| e.code), Some("busy"));
        drop(big);
        drop(Reader::Export.places(LANE + 1).await.unwrap());
    }

    #[tokio::test]
    async fn big_and_small_reads_of_both_kinds_all_get_through() {
        let _alone = ALONE.lock().await;
        let answers = OpenCap::new(WHOLE_SET_ANSWERS);
        let gql = async |person: &str, emotes: u32| {
            let answer = AnswerSets::default();
            for _ in 0..5 {
                let _places = ask(&answers, &answer, person, emotes).await.unwrap();
                tokio::task::yield_now().await;
            }
        };
        let rest = async |emotes: u32| {
            for _ in 0..5 {
                let _places = Reader::Rest.places(emotes).await.unwrap();
                tokio::task::yield_now().await;
            }
        };
        tokio::join!(
            gql("a", 10_000),
            gql("a", 1_500),
            gql("b", LANE),
            rest(10_000),
            rest(LANE),
            rest(1),
        );
    }

    #[tokio::test]
    async fn a_person_has_two_answers_at_a_time_and_others_dont_wait() {
        let _alone = ALONE.lock().await;
        let answers = OpenCap::new(WHOLE_SET_ANSWERS);
        let [one, two, three, other] = std::array::from_fn(|_| AnswerSets::default());
        // A request reads one thing at a time.
        let first = ask(&answers, &one, "a", 1).await.unwrap();
        let mut second = Box::pin(ask(&answers, &one, "a", 1));
        assert!(waits(&mut second).await);
        drop(first);
        drop(second.await.unwrap());
        drop(ask(&answers, &two, "a", 1).await.unwrap());
        // Neither answer is out yet, so the third waits. Someone else's doesn't.
        let mut third = Box::pin(ask(&answers, &three, "a", 1));
        assert!(waits(&mut third).await);
        drop(ask(&answers, &other, "b", 1).await.unwrap());
        drop(one);
        third.await.unwrap();
    }

    #[tokio::test]
    async fn answers_of_several_big_sets_all_get_through() {
        let _alone = ALONE.lock().await;
        let answers = OpenCap::new(WHOLE_SET_ANSWERS);
        let read = async |person: &str| {
            let answer = AnswerSets::default();
            for _ in 0..5 {
                let _places = ask(&answers, &answer, person, LANE).await.unwrap();
                tokio::task::yield_now().await;
            }
        };
        tokio::join!(read("a"), read("a"), read("a"), read("b"));
    }

    #[test]
    fn an_answer_has_a_most_of_emotes_in_whole_sets_and_one_set_alone_a_higher_one() {
        let answer = AnswerSets::default();
        answer.add(ANSWER_EMOTES_MAX, false).unwrap();
        let err = answer.add(1, true).unwrap_err();
        assert_eq!(err.code, "too_many");
        assert!(
            AnswerSets::default()
                .add(ANSWER_EMOTES_MAX + 1, false)
                .is_err()
        );
        AnswerSets::default().add(WHOLE_SET_MAX, true).unwrap();
        let err = AnswerSets::default()
            .add(WHOLE_SET_MAX + 1, true)
            .unwrap_err();
        assert_eq!(err.code, "too_many");
    }
}
