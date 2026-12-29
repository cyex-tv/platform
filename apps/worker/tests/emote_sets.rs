//! The jobs for emotes in very many sets (`emote.clear_sets`, `emote.announce`,
//! `emote.restore_sets`) against a real Postgres. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI
//! sets it), skips otherwise.

use std::time::Duration;

use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::emotes::{self, EmotePatch, NewEmote};
use cyex_tv_db::sets::{self, NewMember};
use cyex_tv_db::testing::TestDb;
use cyex_tv_shared::model::{EmoteState, Platform};
use cyex_tv_worker::{Ctx, Limits, Outcome, main_handlers, run_one};
use uuid::Uuid;

/// Channel sets of someone else, each holding the emote under two names, besides one personal set.
const SETS: i64 = 60;

struct World {
    db: TestDb,
    emote: Uuid,
}

impl World {
    async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let mut conn = db.conn().await;
        let owner = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: "1",
                login: "a",
                display_name: "a",
                avatar: None,
            },
        )
        .await
        .unwrap()
        .account
        .id;
        let emote = emotes::create(
            &mut conn,
            &NewEmote {
                owner_account_id: owner,
                name: "wave",
                ..NewEmote::default()
            },
        )
        .await
        .unwrap()
        .id;
        emotes::set_state(&mut conn, emote, EmoteState::Approved)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO emote_sets (id, owner_account_id, name, kind, capacity, visibility)
             SELECT gen_random_uuid(), $1, 's' || g, 'channel', 1000, 'listed'
               FROM generate_series(1, $2) g",
        )
        .bind(owner)
        .bind(SETS)
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO emote_set_members (set_id, emote_id, name)
             SELECT s.id, $1, n FROM emote_sets s, unnest(ARRAY['one', 'two']) n
              WHERE s.kind = 'channel'",
        )
        .bind(emote)
        .execute(&mut *conn)
        .await
        .unwrap();
        let personal = sets::ensure_personal(&mut conn, owner).await.unwrap();
        sets::add_member(
            &mut conn,
            personal.id,
            NewMember {
                emote_id: emote,
                name: None,
                added_by: None,
            },
        )
        .await
        .unwrap();
        drop(conn);
        Some(Self { db, emote })
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }

    async fn events(&self, event_type: &str) -> i64 {
        self.count(&format!(
            "SELECT count(*) FROM events_outbox WHERE type = '{event_type}'"
        ))
        .await
    }

    /// Runs the one job that is due.
    async fn work(&self) {
        let ctx = Ctx {
            db: self.db.pool.clone(),
            store: None,
            purge: None,
            polar: None,
            stripe: None,
        };
        let limits = Limits {
            lease: Duration::from_secs(60),
            timeout: Duration::from_secs(60),
            poll: Duration::from_millis(50),
        };
        let (_, outcome) = run_one(&ctx, &main_handlers(), limits)
            .await
            .unwrap()
            .expect("a job is due");
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(
            self.count("SELECT count(*) FROM jobs WHERE state <> 'done'")
                .await,
            0
        );
    }
}

#[tokio::test]
async fn a_deleted_emote_leaves_its_sets_and_comes_back_into_them() {
    let Some(w) = World::new().await else { return };
    let members = "SELECT count(*) FROM emote_set_members";
    let kept = "SELECT count(*) FROM emote_deleted_members";
    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    emotes::defer_set_versions(&mut tx, true).await.unwrap();
    assert!(emotes::delete(&mut tx, w.emote).await.unwrap());
    emotes::clear_later(&mut tx, &[w.emote]).await.unwrap();
    tx.commit().await.unwrap();
    drop(conn);
    w.work().await;
    assert_eq!(w.count(members).await, 0);
    assert_eq!(w.count(kept).await, 2 * SETS + 1);
    // One event a set, however many slots it had.
    assert_eq!(w.events("set.emote_removed").await, SETS);
    assert_eq!(w.events("personal.updated").await, 1);

    let mut conn = w.db.conn().await;
    assert!(emotes::undelete(&mut conn, w.emote).await.unwrap());
    emotes::restore_later(&mut conn, w.emote).await.unwrap();
    drop(conn);
    w.work().await;
    assert_eq!(w.count(members).await, 2 * SETS + 1);
    assert_eq!(w.count(kept).await, 0);
    assert_eq!(w.events("set.emote_added").await, 2 * SETS);
    assert_eq!(w.events("personal.updated").await, 2);
    w.db.close().await;
}

/// An emote that isn't deleted any more keeps its slots: a restore came before the job.
#[tokio::test]
async fn an_emote_that_is_live_again_stays_in_its_sets() {
    let Some(w) = World::new().await else { return };
    let mut conn = w.db.conn().await;
    emotes::clear_later(&mut conn, &[w.emote]).await.unwrap();
    drop(conn);
    w.work().await;
    assert_eq!(
        w.count("SELECT count(*) FROM emote_set_members").await,
        2 * SETS + 1
    );
    w.db.close().await;
}

/// A public emote shows while it waits for review, so its sets hear of it when it goes private.
/// The events are public: one that was private all along is told of to nobody.
#[tokio::test]
async fn a_change_is_told_when_the_emote_showed_before_or_shows_now() {
    let Some(w) = World::new().await else { return };
    let [hidden, shown] = [true, false].map(|private| EmotePatch {
        private: Some(private),
        ..EmotePatch::default()
    });
    let renamed = EmotePatch {
        name: Some("wave2"),
        ..EmotePatch::default()
    };
    {
        let mut conn = w.db.conn().await;
        emotes::set_state(&mut conn, w.emote, EmoteState::Pending)
            .await
            .unwrap();
    }
    // Each round: the changes its one job covers, and whether the sets hear of them.
    let rounds = [
        (vec![&hidden], true),
        (vec![&renamed], false),
        (vec![&shown], true),
        (vec![&hidden], true),
        // Queued for a change nobody could see, then shown and hidden again before it ran.
        (vec![&renamed, &shown, &hidden], true),
    ];
    let mut told = 0;
    for (n, (changes, tells)) in rounds.iter().enumerate() {
        let mut conn = w.db.conn().await;
        let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
        emotes::defer_set_versions(&mut tx, true).await.unwrap();
        for change in changes {
            emotes::announce_later(&mut tx, w.emote).await.unwrap();
            emotes::update(&mut tx, w.emote, change).await.unwrap();
        }
        tx.commit().await.unwrap();
        drop(conn);
        w.work().await;
        told += if *tells { SETS } else { 0 };
        assert_eq!(w.events("emote.updated").await, told, "round {n}");
    }
    w.db.close().await;
}

#[tokio::test]
async fn a_change_reaches_every_set_once() {
    let Some(w) = World::new().await else { return };
    let versions = "SELECT sum(version)::bigint FROM emote_sets";
    let before = w.count(versions).await;
    let mut conn = w.db.conn().await;
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    emotes::defer_set_versions(&mut tx, true).await.unwrap();
    for name in ["wave2", "wave3"] {
        emotes::update(
            &mut tx,
            w.emote,
            &EmotePatch {
                name: Some(name),
                ..EmotePatch::default()
            },
        )
        .await
        .unwrap();
        // The second change is covered by the job that waits for the first.
        emotes::announce_later(&mut tx, w.emote).await.unwrap();
    }
    tx.commit().await.unwrap();
    drop(conn);
    assert_eq!(w.count(versions).await, before);
    w.work().await;
    assert_eq!(w.count(versions).await, before + SETS + 1);
    assert_eq!(
        w.count("SELECT count(*) FROM emote_set_changes WHERE kind = 'emote' AND name IS NULL")
            .await,
        SETS + 1
    );
    assert_eq!(w.events("emote.updated").await, SETS);
    assert_eq!(w.events("personal.updated").await, 1);
    w.db.close().await;
}
