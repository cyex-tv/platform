//! `resume` is bounded: a connection resumes once, and only when the old and current topics
//! together stay within the 500 limit; session IDs can't be told from one another, short sessions
//! aren't kept, and a frame has its limits. Real servers on 127.0.0.1, a real WebSocket client, a
//! real Postgres. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets it), skips otherwise.

use std::net::SocketAddr;
use std::time::Duration;

use cyex_tv_db::testing::TestDb;
use cyex_tv_events::{EventsState, router};
use cyex_tv_hub::Hub;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Server {
    addr: SocketAddr,
    stop: watch::Sender<bool>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Server {
    async fn start(db: &TestDb) -> Self {
        Self::keeping(db, Duration::ZERO).await
    }

    /// Keeps the sessions of connections that lived for `life`.
    async fn keeping(db: &TestDb, life: Duration) -> Self {
        let hub = Hub::new();
        let (stop, stopping) = watch::channel(false);
        let mut feeder_stop = stopping.clone();
        let feeder = tokio::spawn({
            let db = db.pool.clone();
            let hub = hub.clone();
            async move {
                cyex_tv_hub::feeder::run(db, hub, async move {
                    let _ = feeder_stop.wait_for(|s| *s).await;
                })
                .await
                .unwrap();
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app =
            router(EventsState::new(db.pool.clone(), hub, stopping).saving_sessions_after(life));
        let mut serve_stop = stop.subscribe();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = serve_stop.wait_for(|s| *s).await;
                })
                .await
                .unwrap();
        });
        // Let the feeder take its starting point before anything is written.
        tokio::time::sleep(Duration::from_millis(200)).await;
        Self {
            addr,
            stop,
            tasks: vec![feeder, server],
        }
    }

    async fn connect(&self) -> (Socket, Value) {
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{}/v1/events", self.addr))
            .await
            .unwrap();
        let hello = next(&mut ws).await;
        assert_eq!(hello["op"], "hello", "{hello}");
        (ws, hello["d"].clone())
    }

    async fn stop(self) {
        let _ = self.stop.send(true);
        for task in self.tasks {
            let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
        }
    }
}

async fn send(ws: &mut Socket, op: &str, d: Value) {
    ws.send(Message::Text(
        json!({ "op": op, "d": d }).to_string().into(),
    ))
    .await
    .unwrap();
}

/// The next frame that isn't a heartbeat.
async fn next(ws: &mut Socket) -> Value {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("a frame within 5 s")
            .expect("the socket is open")
            .unwrap();
        if let Message::Text(text) = msg {
            let v: Value = serde_json::from_str(&text).unwrap();
            if v["op"] != "heartbeat" {
                return v;
            }
        }
    }
}

/// Nothing more arrives for a moment.
async fn quiet(ws: &mut Socket) {
    if let Ok(Some(Ok(Message::Text(text)))) =
        tokio::time::timeout(Duration::from_millis(300), ws.next()).await
    {
        panic!("unexpected frame: {text}");
    }
}

/// After a resume: at most a `resync` (when the outbox holds older events), then nothing.
async fn settle(ws: &mut Socket) {
    if let Ok(Some(Ok(Message::Text(text)))) =
        tokio::time::timeout(Duration::from_millis(300), ws.next()).await
    {
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["d"]["type"], "resync", "{v}");
    }
    quiet(ws).await;
}

fn topics(platform: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("channel:{platform}:{i}")).collect()
}

/// A session subscribed to `topics`, then left.
/// A closed connection's session id, returned once the session is in the database: the server
/// saves it after the close, so resuming straight away could race the save.
async fn old_session(server: &Server, db: &TestDb, topics: &[String]) -> String {
    let (mut ws, hello) = server.connect().await;
    send(&mut ws, "subscribe", json!({ "topics": topics })).await;
    let ack = next(&mut ws).await;
    assert_eq!(
        ack["d"]["topics"].as_array().unwrap().len(),
        topics.len(),
        "{ack}"
    );
    ws.close(None).await.unwrap();
    let session = hello["session_id"].as_str().unwrap().to_owned();
    let id = cyex_tv_db::ids::from_text(&session).expect("a session id");
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let mut conn = db.conn().await;
        let found =
            cyex_tv_db::event_sessions::topics(&mut conn, id, chrono::Duration::seconds(60))
                .await
                .unwrap();
        drop(conn);
        if found.is_some_and(|(saved, _)| saved.len() == topics.len()) {
            return session;
        }
        assert!(
            std::time::Instant::now() < until,
            "the session was never saved"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn a_connection_resumes_once() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let server = Server::start(&db).await;
    let first = old_session(&server, &db, &topics("twitch", 3)).await;
    let second = old_session(&server, &db, &topics("kick", 3)).await;

    let (mut ws, _) = server.connect().await;
    send(
        &mut ws,
        "resume",
        json!({ "session_id": first, "last_event_id": 0 }),
    )
    .await;
    let ack = next(&mut ws).await;
    assert_eq!(ack["d"]["session_id"], first.as_str(), "{ack}");
    settle(&mut ws).await;

    // A second resume on the same connection is refused, and takes nothing over.
    for session in [&second, &first] {
        send(
            &mut ws,
            "resume",
            json!({ "session_id": session, "last_event_id": 0 }),
        )
        .await;
        let refused = next(&mut ws).await;
        assert_eq!(refused["op"], "ack", "{refused}");
        assert_eq!(refused["d"]["op"], "resume");
        assert_eq!(refused["d"]["error"], "already_resumed", "{refused}");
        assert!(refused["d"]["topics"].is_null(), "{refused}");
    }
    quiet(&mut ws).await;

    // The connection kept the first session's three topics and nothing more.
    let fill = topics("twitch", 500);
    send(&mut ws, "subscribe", json!({ "topics": fill[3..300] })).await;
    assert_eq!(
        next(&mut ws).await["d"]["topics"].as_array().unwrap().len(),
        297
    );
    send(&mut ws, "subscribe", json!({ "topics": fill[300..] })).await;
    let ack = next(&mut ws).await;
    assert_eq!(ack["d"]["topics"].as_array().unwrap().len(), 200, "{ack}");
    assert!(ack["d"]["errors"].as_object().unwrap().is_empty(), "{ack}");
    server.stop().await;
    db.close().await;
}

#[tokio::test]
async fn resume_past_the_topic_limit_is_refused() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let server = Server::start(&db).await;
    let old = topics("twitch", 300);
    let session = old_session(&server, &db, &old).await;

    let (mut ws, _) = server.connect().await;
    let current = topics("kick", 300);
    send(&mut ws, "subscribe", json!({ "topics": current })).await;
    assert_eq!(
        next(&mut ws).await["d"]["topics"].as_array().unwrap().len(),
        300
    );
    send(
        &mut ws,
        "resume",
        json!({ "session_id": session, "last_event_id": 0 }),
    )
    .await;
    let refused = next(&mut ws).await;
    assert_eq!(refused["d"]["op"], "resume", "{refused}");
    assert_eq!(refused["d"]["error"], "too_many_topics", "{refused}");
    quiet(&mut ws).await;

    // Still 300 topics: room for exactly 200 more.
    send(
        &mut ws,
        "subscribe",
        json!({ "topics": topics("kick", 501)[300..] }),
    )
    .await;
    let ack = next(&mut ws).await;
    assert_eq!(ack["d"]["topics"].as_array().unwrap().len(), 200, "{ack}");
    assert_eq!(ack["d"]["errors"]["channel:kick:500"], "too_many_topics");

    // Topics the connection already has don't count twice: 300 old + 200 overlapping fits.
    let (mut ws, _) = server.connect().await;
    send(&mut ws, "subscribe", json!({ "topics": old[..200] })).await;
    next(&mut ws).await;
    send(
        &mut ws,
        "subscribe",
        json!({ "topics": topics("kick", 200) }),
    )
    .await;
    next(&mut ws).await;
    send(
        &mut ws,
        "resume",
        json!({ "session_id": session, "last_event_id": 0 }),
    )
    .await;
    let ack = next(&mut ws).await;
    assert_eq!(ack["d"]["session_id"], session.as_str(), "{ack}");
    server.stop().await;
    db.close().await;
}

/// Whether the session has a row.
async fn kept(db: &TestDb, session: &str) -> bool {
    let id = cyex_tv_db::ids::from_text(session).expect("a session id");
    let mut conn = db.conn().await;
    cyex_tv_db::event_sessions::topics(&mut conn, id, chrono::Duration::hours(1))
        .await
        .unwrap()
        .is_some()
}

/// Knowing a session's ID is enough to resume it, so one says nothing about the next.
#[tokio::test]
async fn session_ids_are_random() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let server = Server::start(&db).await;
    for _ in 0..3 {
        let (_ws, hello) = server.connect().await;
        let session = hello["session_id"].as_str().unwrap();
        let id = cyex_tv_db::ids::from_text(session).expect("a session id");
        assert_eq!(id.get_version_num(), 4, "{session}");
    }
    server.stop().await;
    db.close().await;
}

#[tokio::test]
async fn a_frame_names_at_most_five_hundred_topics() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let server = Server::start(&db).await;
    let (mut ws, _) = server.connect().await;
    let many: Vec<String> = (0..501).map(|i| format!("user:kick:{i}")).collect();
    for op in ["subscribe", "unsubscribe"] {
        send(&mut ws, op, json!({ "topics": many })).await;
        let ack = next(&mut ws).await;
        assert_eq!(ack["d"]["op"], op, "{ack}");
        assert_eq!(ack["d"]["topics"], json!(many[..500]), "{ack}");
        assert_eq!(
            ack["d"]["errors"],
            json!({ "user:kick:500": "too_many_topics" }),
            "{ack}"
        );
    }
    server.stop().await;
    db.close().await;
}

/// A set's old name costs a lookup, so a connection gets one of those a second.
#[tokio::test]
async fn old_names_are_looked_up_once_a_second() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let server = Server::start(&db).await;
    let (mut ws, _) = server.connect().await;
    let old_name = || {
        format!(
            "set:{}",
            cyex_tv_db::ids::to_text(cyex_tv_db::ids::new_id())
        )
    };
    send(&mut ws, "unsubscribe", json!({ "topics": [old_name()] })).await;
    next(&mut ws).await;
    let answered = std::time::Instant::now();
    send(&mut ws, "unsubscribe", json!({ "topics": [old_name()] })).await;
    let ack = next(&mut ws).await;
    assert_eq!(ack["d"]["op"], "unsubscribe", "{ack}");
    let waited = answered.elapsed();
    assert!(waited >= Duration::from_millis(900), "{waited:?}");
    server.stop().await;
    db.close().await;
}

#[tokio::test]
async fn only_sessions_that_lasted_are_kept() {
    let Some(db) = TestDb::new().await else {
        return;
    };
    let life = Duration::from_secs(4);
    let server = Server::keeping(&db, life).await;
    // Long enough for a save, too short for a session to keep.
    let (mut ws, hello) = server.connect().await;
    let short = hello["session_id"].as_str().unwrap().to_owned();
    send(
        &mut ws,
        "subscribe",
        json!({ "topics": topics("twitch", 3) }),
    )
    .await;
    next(&mut ws).await;
    tokio::time::sleep(cyex_tv_events::SAVE_DELAY).await;
    ws.close(None).await.unwrap();

    let (mut ws, hello) = server.connect().await;
    let long = hello["session_id"].as_str().unwrap().to_owned();
    send(
        &mut ws,
        "subscribe",
        json!({ "topics": topics("twitch", 3) }),
    )
    .await;
    next(&mut ws).await;
    let until = std::time::Instant::now() + life + Duration::from_secs(5);
    while !kept(&db, &long).await {
        assert!(std::time::Instant::now() < until, "never saved");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!kept(&db, &short).await);
    let (mut again, _) = server.connect().await;
    send(
        &mut again,
        "resume",
        json!({ "session_id": short, "last_event_id": 0 }),
    )
    .await;
    let refused = next(&mut again).await;
    assert_eq!(refused["d"]["error"], "unknown_session", "{refused}");
    server.stop().await;
    db.close().await;
}
