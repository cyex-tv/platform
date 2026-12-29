//! `POST /v1/emotes` through the real router, against a real Postgres and the in-memory store.
//! Every fixture image is made in code. Runs when `CYEX_TV_TEST_DATABASE_URL` is set (CI sets
//! it), skips otherwise.

mod common;

use std::io::Cursor;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::Duration;
use common::TestDb;
use cyex_tv_api::state::AppState;
use cyex_tv_auth::{Auth, AuthConfig, tokens};
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::sessions::{self, SessionKind};
use cyex_tv_db::{blocklist, emotes};
use cyex_tv_shared::model::Platform;
use cyex_tv_storage::Store;
use futures_util::{StreamExt, stream};
use http_body_util::BodyExt;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, ImageFormat, Rgba, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

// Fixtures

fn picture(w: u32, h: u32, seed: u8) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, seed, 255])
    })
}

fn encode(img: &RgbaImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn png(w: u32, h: u32, seed: u8) -> Vec<u8> {
    encode(&picture(w, h, seed), ImageFormat::Png)
}

/// [`png`] mirrored: it gets darker to the right, so its dHash has every bit set (the other way
/// round none is, and a hash with nothing set is never close to another).
fn png_mirrored(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let mut img = picture(w, h, seed);
    image::imageops::flip_horizontal_in_place(&mut img);
    encode(&img, ImageFormat::Png)
}

fn gif(w: u32, h: u32, frames: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        for i in 0..frames {
            enc.encode_frame(Frame::from_parts(
                picture(w, h, (i * 50) as u8),
                0,
                0,
                Delay::from_numer_denom_ms(60, 1),
            ))
            .unwrap();
        }
    }
    out
}

fn apng(w: u32, h: u32, frames: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_animated(frames, 0).unwrap();
        let mut writer = enc.write_header().unwrap();
        for i in 0..frames {
            writer
                .write_image_data(picture(w, h, (i * 60) as u8).as_raw())
                .unwrap();
        }
        writer.finish().unwrap();
    }
    out
}

// The harness

struct World {
    db: TestDb,
    app: Router,
    store: Store,
}

struct User {
    id: Uuid,
    token: String,
}

struct Reply {
    status: StatusCode,
    body: Value,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A valid small PNG padded to exactly `total` bytes with a private ancillary chunk after IHDR:
/// a big file that is still a valid (small) picture.
fn padded_png(seed: u8, total: usize) -> Vec<u8> {
    let small = png(64, 64, seed);
    let data_len = total - small.len() - 12;
    let mut chunk = Vec::with_capacity(data_len + 12);
    chunk.extend_from_slice(&u32::try_from(data_len).unwrap().to_be_bytes());
    chunk.extend_from_slice(b"prVt");
    chunk.resize(8 + data_len, 0x5a);
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    let mut out = small[..33].to_vec();
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&small[33..]);
    assert_eq!(out.len(), total);
    out
}

fn jpeg(w: u32, h: u32, seed: u8) -> Vec<u8> {
    let rgb = image::DynamicImage::ImageRgba8(picture(w, h, seed)).to_rgb8();
    let mut out = Cursor::new(Vec::new());
    rgb.write_to(&mut out, ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

const BOUNDARY: &str = "cyextvboundary7MA4YWxkTrZu0gW";

/// A multipart body: text fields, then the file if given.
fn form(fields: &[(&str, &str)], file: Option<&[u8]>) -> Vec<u8> {
    let mut body = Vec::new();
    // These tests upload many alike pictures from several accounts: skip the duplicate check's
    // pause (`looks_like_existing`). The duplicate-check tests in upload_flow.rs send
    // `upload_anyway` themselves, which turns this off.
    if !fields.iter().any(|(name, _)| *name == "upload_anyway") {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"upload_anyway\"\r\n\r\ntrue\r\n"
            )
            .as_bytes(),
        );
    }
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    if let Some(file) = file {
        body.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"emote.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

impl World {
    async fn new(with_store: bool) -> Option<Self> {
        let db = TestDb::new().await?;
        let auth = Arc::new(Auth::new(AuthConfig::from_source(|_| None).unwrap()).unwrap());
        let store = Store::memory();
        let mut state =
            AppState::new(db.pool.clone(), auth).with_cdn_url("https://cdn.example.test");
        if with_store {
            state = state.with_store(store.clone());
        }
        Some(Self {
            app: cyex_tv_api::app(state),
            db,
            store,
        })
    }

    async fn user(&self, twitch_id: &str) -> User {
        let mut conn = self.db.conn().await;
        let login = format!("user{twitch_id}");
        let signed = accounts::sign_in(
            &mut conn,
            Profile {
                platform: Platform::Twitch,
                platform_user_id: twitch_id,
                login: &login,
                display_name: &login,
                avatar: None,
            },
        )
        .await
        .unwrap();
        let token = tokens::random_token();
        sessions::create(
            &mut conn,
            &tokens::hash(&token),
            signed.account.id,
            SessionKind::Site,
            Duration::days(1),
        )
        .await
        .unwrap();
        User {
            id: signed.account.id,
            token,
        }
    }

    fn request(user: Option<&User>, body: Body) -> Request<Body> {
        let mut request = Request::post("/v1/emotes").header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        );
        if let Some(user) = user {
            request = request
                .header(
                    "cookie",
                    format!("{}={}", cyex_tv_auth::cookies::SESSION, user.token),
                )
                .header("origin", "https://cyex.tv");
        }
        request.body(body).unwrap()
    }

    async fn post(&self, user: Option<&User>, body: Vec<u8>) -> Reply {
        let response = self
            .app
            .clone()
            .oneshot(Self::request(user, Body::from(body)))
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn upload(&self, user: &User, name: &str, file: &[u8]) -> Reply {
        self.post(
            Some(user),
            form(&[("name", name), ("tags", "pog, Funny")], Some(file)),
        )
        .await
    }

    async fn count(&self, sql: &str) -> i64 {
        let mut conn = self.db.conn().await;
        sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap()
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// The tests

#[tokio::test]
async fn a_png_becomes_a_pending_emote_with_a_job() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1").await;
    let file = png(112, 112, 7);

    let r = w.upload(&alice, "alicePog", &file).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["name"], "alicePog");
    assert_eq!(r.body["state"], "pending");
    assert_eq!(r.body["animated"], false);
    assert_eq!(r.body["tags"], json!(["funny", "pog"]));
    assert_eq!(
        r.body["host"],
        format!("https://cdn.example.test/emotes/{}", sha_hex(&file))
    );
    assert_eq!(r.body["files"], json!([]));
    assert_eq!(r.body["owner"]["display_name"], "user1");

    // The original is stored privately, the file recorded, one transcode job queued.
    let key = format!("originals/{}", sha_hex(&file));
    assert_eq!(w.store.keys(), std::slice::from_ref(&key));
    let stored = w.store.get(&key).await.unwrap().unwrap();
    assert_eq!(stored.bytes.as_ref(), file.as_slice());
    assert_eq!(stored.content_type.as_deref(), Some("image/png"));
    assert_eq!(stored.cache_control, None);
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'emote.transcode'")
            .await,
        1
    );
    assert_eq!(w.count("SELECT count(*) FROM files WHERE width = 112 AND height = 112 AND frame_count = 1 AND dhash IS NOT NULL").await, 1);
    w.db.close().await;
}

#[tokio::test]
async fn an_upload_fires_the_campaign_rules_listening_to_uploads() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("1").await;
    // A rule on the first upload, counted every time it holds (ADR 0060).
    let doc = json!({
        "version": 1, "id": "first-upload", "name": "First upload", "event": "emotes.uploaded",
        "when": [{ "field": "uploads_total", "op": "eq", "value": 1 },
                 { "field": "by_editor", "op": "eq", "value": false }],
        "gives": { "campaigns_with_trigger": "emote_import" }, "once_per_account": false,
        "starts_at": null, "ends_at": null, "enabled": true,
    });
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_trigger)
             VALUES ('first-upload', 'First upload', 'emotes.uploaded', $1, true, 'emote_import')",
        )
        .bind(&doc)
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let r = w.upload(&alice, "alicePog", &png(112, 112, 7)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    let r = w.upload(&alice, "aliceTwo", &png(112, 112, 9)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(
        w.count("SELECT coalesce(sum(fired_count), 0)::bigint FROM campaign_rule_fires WHERE rule_id = 'first-upload'")
            .await,
        1,
        "only the first upload holds"
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_failing_campaign_rule_never_fails_the_upload() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("2").await;
    let doc = json!({
        "version": 1, "id": "failing-upload", "name": "Failing upload", "event": "emotes.uploaded",
        "when": [{ "field": "animated", "op": "eq", "value": false }],
        "gives": { "campaigns_with_trigger": "emote_import" },
        "once_per_account": true, "starts_at": null, "ends_at": null, "enabled": true,
    });
    {
        let mut conn = w.db.conn().await;
        sqlx::query(
            "INSERT INTO campaign_rules (id, name, event, doc, enabled, gives_trigger)
             VALUES ('failing-upload', 'Failing upload', 'emotes.uploaded', $1, true, 'emote_import')",
        )
        .bind(&doc)
        .execute(&mut *conn)
        .await
        .unwrap();
        // Only this test-only rule's fire fails (ADR 0060), in this test's own database.
        sqlx::query(
            "ALTER TABLE campaign_rule_fires ADD CONSTRAINT test_failing_upload
             CHECK (rule_id <> 'failing-upload') NOT VALID",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
    }
    let r = w.upload(&alice, "aliceSafe", &png(112, 112, 11)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(
        w.count("SELECT count(*) FROM emotes WHERE name = 'aliceSafe'")
            .await,
        1,
        "the emote is stored"
    );
    assert_eq!(
        w.count("SELECT count(*) FROM campaign_rule_fires").await,
        0,
        "the rule's savepoint was rolled back"
    );
    w.db.close().await;
}

#[tokio::test]
async fn flags_can_be_set_at_upload() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("11").await;

    // Each flag on its own, in the spellings a form sends.
    for (field, value, key) in [
        ("zero_width", "true", "zero_width"),
        ("private", "on", "private"),
    ] {
        let file = png(40, 40, field.len() as u8 + 30);
        let r = w
            .post(
                Some(&alice),
                form(&[("name", field), (field, value)], Some(&file)),
            )
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{field}: {:?}", r.body);
        for other in ["zero_width", "private", "nsfw"] {
            assert_eq!(
                r.body["flags"][other],
                other == key,
                "{field} sets only {key}"
            );
        }
        let id = r.body["id"].as_str().unwrap().to_owned();
        let stored: (bool, bool, bool) = {
            let mut conn = w.db.conn().await;
            sqlx::query_as(
                "SELECT zero_width, private, nsfw FROM emotes WHERE id = (SELECT id FROM emotes WHERE name = $1)",
            )
            .bind(field)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
        };
        let want = (key == "zero_width", key == "private", key == "nsfw");
        assert_eq!(stored, want, "{field} ({id}) is stored");
    }

    // Both at once; explicit false and an empty field are off.
    let r = w
        .post(
            Some(&alice),
            form(
                &[("name", "allOn"), ("zero_width", "TRUE"), ("private", "1")],
                Some(&png(40, 40, 50)),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(
        r.body["flags"],
        json!({ "zero_width": true, "private": true, "nsfw": false, "wide": false })
    );

    // NSFW emotes aren't allowed (ADR 0020, amendment 2026/11/22): `nsfw` on is refused with a
    // clear message and nothing is stored; `nsfw` off is still taken (old clients).
    for value in ["1", "true", "on"] {
        let r = w
            .post(
                Some(&alice),
                form(
                    &[("name", "lewdTry"), ("nsfw", value)],
                    Some(&png(40, 40, 53)),
                ),
            )
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{value}: {:?}", r.body);
        assert_eq!(r.body["error"], "nsfw_not_allowed");
        assert!(
            r.body["message"]
                .as_str()
                .unwrap()
                .contains("NSFW emotes aren't allowed")
        );
    }
    assert_eq!(
        w.count("SELECT count(*) FROM emotes WHERE name = 'lewdTry'")
            .await,
        0
    );
    let r = w
        .post(
            Some(&alice),
            form(
                &[
                    ("name", "allOff"),
                    ("zero_width", "false"),
                    ("private", ""),
                    ("nsfw", "0"),
                ],
                Some(&png(40, 40, 51)),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(
        r.body["flags"],
        json!({ "zero_width": false, "private": false, "nsfw": false, "wide": false })
    );

    // Without the fields, nothing changes from before: all off.
    let r = w.upload(&alice, "plain", &png(40, 40, 52)).await;
    assert_eq!(
        r.body["flags"],
        json!({ "zero_width": false, "private": false, "nsfw": false, "wide": false })
    );
    w.db.close().await;
}

#[tokio::test]
async fn animated_and_webp_uploads() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("2").await;
    for (name, file, animated, mime) in [
        ("apngOne", apng(48, 48, 5), true, "image/png"),
        ("gifOne", gif(40, 32, 6), true, "image/gif"),
        (
            "webpOne",
            encode(&picture(64, 64, 3), ImageFormat::WebP),
            false,
            "image/webp",
        ),
    ] {
        let r = w.upload(&alice, name, &file).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{name}: {:?}", r.body);
        assert_eq!(r.body["animated"], animated, "{name}");
        let key = format!("originals/{}", sha_hex(&file));
        let stored = w.store.get(&key).await.unwrap().unwrap();
        assert_eq!(stored.content_type.as_deref(), Some(mime), "{name}");
    }
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE frame_count = 5")
            .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE frame_count = 6")
            .await,
        1
    );
    w.db.close().await;
}

#[tokio::test]
async fn a_duplicate_reuses_the_file() {
    let Some(w) = World::new(true).await else {
        return;
    };
    // The same account uploads its own picture again: the emote is new, the file is shared.
    let alice = w.user("3").await;
    let file = png(64, 64, 9);
    let first = w.upload(&alice, "first", &file).await;
    let second = w.upload(&alice, "second", &file).await;
    assert_eq!(first.status, StatusCode::ACCEPTED);
    assert_eq!(second.status, StatusCode::ACCEPTED);
    assert_ne!(first.body["id"], second.body["id"]);
    assert_eq!(first.body["host"], second.body["host"]);
    assert_eq!(w.count("SELECT count(*) FROM files").await, 1);
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 2);
    assert_eq!(w.count("SELECT count(*) FROM jobs").await, 1);
    assert_eq!(w.store.keys().len(), 1);
    w.db.close().await;
}

/// Makes alice's first emote public (what an approval does), so anyone can see it.
async fn list_all(w: &World) {
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE emotes SET state = 'approved', listing_review = 'approved'")
        .execute(&mut *conn)
        .await
        .unwrap();
}

#[tokio::test]
async fn the_same_picture_as_someone_elses_emote_is_refused() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("61").await;
    let bob = w.user("62").await;
    let file = png(64, 64, 61);
    assert_eq!(
        w.upload(&alice, "first", &file).await.status,
        StatusCode::ACCEPTED
    );

    // The same file: refused, though alice's emote is still in review (nothing is named).
    let r = w.upload(&bob, "copy", &file).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(r.body["error"], "duplicate_emote");
    assert!(r.body.get("matches").is_none(), "{}", r.body);
    // `upload_anyway` never overrides it.
    let r = w
        .post(
            Some(&bob),
            form(&[("name", "copy"), ("upload_anyway", "true")], Some(&file)),
        )
        .await;
    assert_eq!(r.body["error"], "duplicate_emote");

    // Once it is listed, the answer names it, with the picture's similarity.
    list_all(&w).await;
    let r = w.upload(&bob, "copy", &file).await;
    assert_eq!(r.body["error"], "duplicate_emote");
    assert_eq!(r.body["matches"][0]["emote"]["name"], "first");
    assert_eq!(r.body["matches"][0]["similarity"], 100);

    // The same decoded pixels in another file (lossless WebP instead of PNG) are the same picture.
    let webp = encode(&picture(64, 64, 61), ImageFormat::WebP);
    let r = w.upload(&bob, "copy", &webp).await;
    assert_eq!(r.body["error"], "duplicate_emote", "{}", r.body);

    // Your own emotes never count: alice can upload her picture again.
    assert_eq!(
        w.upload(&alice, "again", &file).await.status,
        StatusCode::ACCEPTED
    );
    // Nothing was stored for the refused uploads.
    assert_eq!(
        w.count("SELECT count(*) FROM emotes WHERE name = 'copy'")
            .await,
        0
    );
    w.db.close().await;
}

/// Sets the dHash of every stored file but `file`'s to `file`'s own with the `flip` bits flipped.
async fn set_other_hashes(w: &World, file: &[u8], flip: i64) {
    let probe = cyex_tv_media::probe(file, &cyex_tv_media::Limits::emote()).unwrap();
    let own = i64::from_ne_bytes(probe.frame_hashes[0].to_ne_bytes());
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE files SET dhash = $1 WHERE sha256 <> $2")
        .bind(own ^ flip)
        .bind(&Sha256::digest(file)[..])
        .execute(&mut *conn)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_picture_90_percent_alike_asks_first() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("63").await;
    let bob = w.user("64").await;
    assert_eq!(
        w.upload(&alice, "original", &png_mirrored(64, 64, 70))
            .await
            .status,
        StatusCode::ACCEPTED
    );
    list_all(&w).await;
    // Bob's picture is another file with other pixels, but the same picture to the eye. The test
    // sets alice's hash a chosen number of bits away from his, so the edge is exact.
    let ask = |file: &[u8], anyway: &str| {
        form(
            &[("name", "lookalike"), ("upload_anyway", anyway)],
            Some(file),
        )
    };
    let file = png_mirrored(64, 64, 71);
    set_other_hashes(&w, &file, 0b11_1111).await;

    // 6 of 64 bits differ: 90% alike, so it asks.
    let r = w.post(Some(&bob), ask(&file, "false")).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.body);
    assert_eq!(r.body["error"], "looks_like_existing");
    assert_eq!(r.body["matches"][0]["emote"]["name"], "original");
    assert_eq!(r.body["matches"][0]["similarity"], 91);
    assert_eq!(
        w.count("SELECT count(*) FROM emotes WHERE name = 'lookalike'")
            .await,
        0
    );
    // "Upload anyway" sends it again with the field.
    let r = w.post(Some(&bob), ask(&file, "true")).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);

    // 7 bits differ: below 90%, nothing is said. (Bob's own emote is still in review, so it isn't
    // named either.)
    let carol = w.user("65").await;
    let other = png_mirrored(64, 64, 72);
    set_other_hashes(&w, &other, 0b111_1111).await;
    let r = w.post(Some(&carol), ask(&other, "false")).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    w.db.close().await;
}

#[tokio::test]
async fn the_bytes_of_a_purged_file_are_stored_again() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("41").await;
    let bob = w.user("42").await;
    let file = png(64, 64, 41);
    assert_eq!(
        w.upload(&alice, "first", &file).await.status,
        StatusCode::ACCEPTED
    );
    // Alice's account went, and its file with it (the worker deleted the objects).
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE emotes SET deleted_at = now()")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query("UPDATE files SET purged_at = now(), variants = '[]'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    for key in w.store.keys() {
        w.store.delete(&key).await.unwrap();
    }
    assert!(w.store.keys().is_empty());
    // Bob uploads the same bytes: the original is stored again and transcoded again.
    assert_eq!(
        w.upload(&bob, "again", &file).await.status,
        StatusCode::ACCEPTED
    );
    assert_eq!(w.count("SELECT count(*) FROM files").await, 1);
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE purged_at IS NULL")
            .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'emote.transcode'")
            .await,
        2
    );
    assert_eq!(w.store.keys().len(), 1);
    w.db.close().await;
}

#[tokio::test]
async fn avif_uploads_are_taken_as_they_are() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("6").await;
    let still: &[u8] = include_bytes!("../../../crates/media/tests/avif/square-72.avif");
    let moving: &[u8] = include_bytes!("../../../crates/media/tests/avif/square-anim-72.avif");
    for (name, file) in [("still", still), ("moving", moving)] {
        let r = w.upload(&alice, name, file).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{name}");
    }
    // The originals are the uploads' bytes, kept as AVIF.
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE mime = 'image/avif'")
            .await,
        2
    );
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE frame_count = 4")
            .await,
        1
    );
    assert_eq!(w.store.keys().len(), 2);
    w.db.close().await;
}

#[tokio::test]
async fn bad_files_are_refused() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("5").await;
    let mut corrupt = png(80, 80, 1);
    corrupt.truncate(corrupt.len() / 2);
    let svg = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>".to_vec();
    let video = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00isommp42".to_vec();
    let mut oversized = png(16, 16, 1);
    oversized.resize(8 * 1024 * 1024 + 1, 0);

    for (case, file, status, code) in [
        (
            "svg",
            svg,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_format",
        ),
        (
            "video",
            video,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported_format",
        ),
        (
            "corrupt",
            corrupt,
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_image",
        ),
        (
            "oversized",
            oversized,
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
        ),
        (
            "too wide",
            png(1001, 8, 1),
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
        ),
        // The 4:1 shape rule stays the upload's: a 6:1 picture is refused here, even though the
        // worker makes the files of a stored 6:1 original again.
        (
            "wider than 4:1",
            png(240, 40, 2),
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_dimensions",
        ),
        // The 1:8 rule is the upload's too: taller than 1:8 is refused.
        (
            "taller than 1:8",
            png(40, 321, 3),
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_dimensions",
        ),
    ] {
        let r = w.upload(&alice, "nope", &file).await;
        assert_eq!(r.status, status, "{case}: {:?}", r.body);
        assert_eq!(r.body["error"], code, "{case}");
        if case == "oversized" {
            // Said plainly, with the limit in it.
            assert_eq!(r.body["message"], "File exceeds the 8 MB upload limit.",);
            // And the numbers: the cap, and what was sent.
            assert_eq!(r.body["details"]["limit"], 8 * 1024 * 1024, "{:?}", r.body);
            assert!(
                r.body["details"]["current"].as_u64().unwrap() > 8 * 1024 * 1024,
                "{:?}",
                r.body
            );
        }
        if code == "invalid_image" {
            // The decoder's own words stay in the logs.
            assert_eq!(
                r.body["message"],
                "This file isn't a valid image. Try a PNG, APNG, GIF, WebP, JPEG, or AVIF that opens normally.",
                "{case}"
            );
        }
    }
    // Nothing was kept from any of them.
    assert!(w.store.keys().is_empty());
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 0);
    assert_eq!(w.count("SELECT count(*) FROM files").await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn bad_forms_and_callers() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("6").await;
    let file = png(32, 32, 2);

    let r = w.post(None, form(&[("name", "x")], Some(&file))).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("signed_out"))
    );
    for (fields, file, code) in [
        (vec![("tags", "a")], Some(file.as_slice()), "bad_form"),
        (vec![("name", "x")], None, "bad_form"),
        (
            vec![("name", "x"), ("colour", "red")],
            Some(file.as_slice()),
            "bad_form",
        ),
        (
            vec![("name", "x"), ("nsfw", "yes")],
            Some(file.as_slice()),
            "bad_form",
        ),
        (
            vec![("name", "two words")],
            Some(file.as_slice()),
            "bad_name",
        ),
        (
            vec![("name", "ok"), ("tags", "no spaces please")],
            Some(file.as_slice()),
            "bad_tag",
        ),
    ] {
        let r = w.post(Some(&alice), form(&fields, file)).await;
        assert_eq!(
            r.status,
            StatusCode::BAD_REQUEST,
            "{fields:?}: {:?}",
            r.body
        );
        assert_eq!(r.body["error"], code, "{fields:?}");
    }

    // A restricted account can't upload.
    let mut conn = w.db.conn().await;
    accounts::set_restricted(&mut conn, alice.id, true)
        .await
        .unwrap();
    drop(conn);
    let r = w.upload(&alice, "ok", &file).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::FORBIDDEN, Some("restricted"))
    );
    w.db.close().await;
}

#[tokio::test]
async fn blocked_images_and_near_copies_are_refused() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("7").await;
    let banned = png(100, 100, 42);
    let sha: [u8; 32] = Sha256::digest(&banned).into();
    let mut conn = w.db.conn().await;
    blocklist::add(&mut conn, Some(&sha), None, "test: exact", None)
        .await
        .unwrap();
    // A near copy is blocked through the dHash of the original: the mirrored picture, since the
    // other way round no bit is set and a hash like that says nothing.
    let mut near_source = picture(100, 100, 200);
    image::imageops::flip_horizontal_in_place(&mut near_source);
    let hash = cyex_tv_media::dhash(&near_source);
    blocklist::add(
        &mut conn,
        None,
        Some(i64::from_ne_bytes(hash.to_ne_bytes())),
        "test: near",
        None,
    )
    .await
    .unwrap();
    drop(conn);

    let r = w.upload(&alice, "banned", &banned).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("blocked"))
    );
    let mut near = near_source.clone();
    near.put_pixel(50, 50, Rgba([0, 0, 0, 255]));
    let r = w
        .upload(&alice, "near", &encode(&near, ImageFormat::Png))
        .await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("blocked"))
    );
    // Something else entirely goes through: the mirror image, whose dHash is far away.
    let other = picture(100, 100, 200);
    assert!(cyex_tv_media::distance(cyex_tv_media::dhash(&other), hash) > 20);
    let r = w
        .upload(&alice, "fine", &encode(&other, ImageFormat::Png))
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    w.db.close().await;
}

/// A picture whose dHash has nothing set (blank, one flat colour, dark text on a see-through
/// ground) is blocked by its bytes and pixels only: no other blank frame counts as a copy of it.
#[tokio::test]
async fn a_blank_picture_on_the_list_blocks_only_itself() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("8").await;
    let blank = png(64, 64, 9);
    let probe = cyex_tv_media::probe(&blank, &cyex_tv_media::Limits::emote()).unwrap();
    assert_eq!(probe.frame_hashes, [0]);
    let sha: [u8; 32] = Sha256::digest(&blank).into();
    let mut conn = w.db.conn().await;
    blocklist::add(&mut conn, Some(&sha), Some(0), "test: blank", None)
        .await
        .unwrap();
    assert_eq!(
        w.count("SELECT count(*) FROM blocked_images WHERE dhash IS NOT NULL")
            .await,
        0
    );
    let near = blocklist::check_picture(&mut conn, &[0; 32], None, &[0, 0b1])
        .await
        .unwrap();
    assert_eq!(near, None);
    drop(conn);
    let r = w.upload(&alice, "blank", &blank).await;
    assert_eq!(r.body["error"], "blocked", "{}", r.body);
    // Every frame of this one hashes to nothing too.
    let r = w.upload(&alice, "fades", &gif(64, 64, 3)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);

    // The same pixels saved another way are the same picture.
    let mut conn = w.db.conn().await;
    sqlx::query("UPDATE blocked_images SET pixel_hash = $1")
        .bind(&probe.pixel_hash[..])
        .execute(&mut *conn)
        .await
        .unwrap();
    let again = blocklist::check_picture(&mut conn, &[0; 32], Some(&probe.pixel_hash), &[])
        .await
        .unwrap();
    assert_eq!(again.as_deref(), Some("test: blank"));
    drop(conn);
    w.db.close().await;
}

/// A name Twitch reads as a cheer would spend the Bits of whoever types it.
#[tokio::test]
async fn a_cheer_code_is_no_emote_name() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("9").await;
    let file = png(64, 64, 10);
    for name in ["Cheer500", "bobrossCheer5000"] {
        let r = w.upload(&alice, name, &file).await;
        assert_eq!(
            (r.status, r.body["error"].as_str()),
            (StatusCode::BAD_REQUEST, Some("bad_name")),
            "{name}"
        );
    }
    let r = w.upload(&alice, "Cheer", &file).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.body);
    w.db.close().await;
}

#[tokio::test]
async fn uploads_are_rate_limited_per_account() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("8").await;
    let bob = w.user("9").await;
    let mut conn = w.db.conn().await;
    for i in 0..20 {
        emotes::create(
            &mut conn,
            &emotes::NewEmote {
                owner_account_id: alice.id,
                name: &format!("e{i}"),
                ..emotes::NewEmote::default()
            },
        )
        .await
        .unwrap();
    }
    drop(conn);
    let r = w.upload(&alice, "one_more", &png(20, 20, 1)).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::TOO_MANY_REQUESTS, Some("rate_limited"))
    );
    // Bob has his own allowance.
    let r = w.upload(&bob, "bobs", &png(20, 20, 1)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    w.db.close().await;
}

#[tokio::test]
async fn without_storage_uploads_are_unavailable() {
    let Some(w) = World::new(false).await else {
        return;
    };
    let alice = w.user("10").await;
    let r = w.upload(&alice, "ok", &png(20, 20, 1)).await;
    assert_eq!(
        (r.status, r.body["error"].as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, Some("unavailable"))
    );
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn files_up_to_8_mb_and_jpeg_are_taken() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("81").await;

    // Over the old 5 MB, under 8 MB: taken, and the original is kept as sent.
    let six = padded_png(81, 6 * 1024 * 1024);
    let r = w.upload(&alice, "sixMegs", &six).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    let stored = w
        .store
        .get(&format!("originals/{}", sha_hex(&six)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.bytes.len(), six.len());

    // Exactly 8 MB is the most; one byte more is refused before it is decoded.
    let full = padded_png(82, 8 * 1024 * 1024);
    let r = w.upload(&alice, "eightMegs", &full).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    let over = padded_png(83, 8 * 1024 * 1024 + 1);
    let r = w.upload(&alice, "overEight", &over).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE, "{:?}", r.body);
    assert_eq!(r.body["error"], "too_large");
    assert_eq!(r.body["message"], "File exceeds the 8 MB upload limit.");

    // JPEG: a still emote, stored as image/jpeg, transcoded like any other.
    let file = jpeg(96, 64, 84);
    let r = w.upload(&alice, "jpegOne", &file).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["animated"], false);
    let stored = w
        .store
        .get(&format!("originals/{}", sha_hex(&file)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.content_type.as_deref(), Some("image/jpeg"));
    assert_eq!(
        w.count(
            "SELECT count(*) FROM files WHERE mime = 'image/jpeg' AND width = 96 AND height = 64"
        )
        .await,
        1
    );
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'emote.transcode'")
            .await,
        3
    );
    // Only the over-limit file left nothing behind.
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 3);
    w.db.close().await;
}

#[tokio::test]
async fn the_upload_dialog_flags_arrive_together() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("85").await;
    // What the website's upload dialog sends: Overlaying (zero-width) and Private at once.
    let r = w
        .post(
            Some(&alice),
            form(
                &[
                    ("name", "rainOver"),
                    ("tags", "rain,weather,overlay"),
                    ("zero_width", "true"),
                    ("private", "true"),
                    ("visibility", "private"),
                ],
                Some(&png(40, 40, 85)),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["flags"]["zero_width"], true);
    assert_eq!(r.body["flags"]["nsfw"], false);
    assert_eq!(r.body["flags"]["private"], true);
    assert_eq!(r.body["visibility"], "private");
    assert_eq!(r.body["tags"], json!(["overlay", "rain", "weather"]));
    let stored: (bool, bool, bool, bool) = {
        let mut conn = w.db.conn().await;
        sqlx::query_as(
            "SELECT zero_width, nsfw, private, unlisted FROM emotes WHERE name = 'rainOver'",
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap()
    };
    assert_eq!(stored, (true, false, true, false));
    w.db.close().await;
}

/// Uploads are public unless private (ADR 0020, amendment 2026/11/22): `unlisted` is a
/// moderator's call, refused for anyone without `emotes.flags` or `emotes.edit_any`.
#[tokio::test]
async fn only_staff_upload_unlisted() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("86").await;
    let r = w
        .post(
            Some(&alice),
            form(
                &[("name", "hideMe"), ("visibility", "unlisted")],
                Some(&png(40, 40, 86)),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
    assert_eq!(r.body["error"], "bad_visibility");
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 0);

    let staff = w.user("87").await;
    let mut conn = w.db.conn().await;
    let role = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "Flags",
            description: None,
            position: 5,
            permissions: &["emotes.flags"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::assign(&mut conn, staff.id, role.id, None)
        .await
        .unwrap();
    drop(conn);
    let r = w
        .post(
            Some(&staff),
            form(
                &[("name", "hideMe"), ("visibility", "unlisted")],
                Some(&png(40, 40, 87)),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["visibility"], "unlisted");
    w.db.close().await;
}

/// Uploads at the same time can't overshoot the hourly limit: with one left, of four at once
/// exactly one gets in.
#[tokio::test]
async fn concurrent_uploads_respect_the_hourly_limit() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("10").await;
    let mut conn = w.db.conn().await;
    for i in 0..19 {
        emotes::create(
            &mut conn,
            &emotes::NewEmote {
                owner_account_id: alice.id,
                name: &format!("e{i}"),
                ..emotes::NewEmote::default()
            },
        )
        .await
        .unwrap();
    }
    drop(conn);
    let (a, b, c, d) = (
        png(20, 20, 11),
        png(20, 20, 12),
        png(20, 20, 13),
        png(20, 20, 14),
    );
    let got = tokio::join!(
        w.upload(&alice, "racea", &a),
        w.upload(&alice, "raceb", &b),
        w.upload(&alice, "racec", &c),
        w.upload(&alice, "raced", &d),
    );
    let statuses = [got.0.status, got.1.status, got.2.status, got.3.status];
    let accepted = statuses
        .iter()
        .filter(|s| **s == StatusCode::ACCEPTED)
        .count();
    assert_eq!(accepted, 1, "{statuses:?}");
    assert!(
        statuses
            .iter()
            .all(|s| *s == StatusCode::ACCEPTED || *s == StatusCode::TOO_MANY_REQUESTS),
        "{statuses:?}"
    );
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 20);
    w.db.close().await;
}

/// Uploads that are slow to come don't keep others from uploading: each holds what it has sent.
#[tokio::test]
async fn slow_uploads_do_not_keep_others_out() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let mut start = form(&[("name", "slowPog")], Some(&png(20, 20, 1)));
    start.truncate(start.len() - 100);
    let mut waiting = Vec::new();
    for n in 0..5 {
        let user = w.user(&format!("80{n}")).await;
        for _ in 0..4 {
            let start = start.clone();
            let (read, reading) = tokio::sync::oneshot::channel();
            let start = stream::once(async move { Ok::<_, std::io::Error>(start) });
            // The rest never comes.
            let rest = stream::once(async move {
                let _ = read.send(());
                std::future::pending().await
            });
            let body = Body::from_stream(start.chain(rest));
            let request = World::request(Some(&user), body);
            waiting.push(tokio::spawn(w.app.clone().oneshot(request)));
            reading.await.expect("read up to where it stops");
        }
    }
    let alice = w.user("81").await;
    let r = w.upload(&alice, "quickPog", &png(30, 30, 9)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    for upload in waiting {
        assert!(!upload.is_finished());
        upload.abort();
        let _ = upload.await;
    }
    w.db.close().await;
}

/// A text field longer than its cap is refused, however long it is.
#[tokio::test]
async fn over_long_text_fields_are_refused() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("11").await;
    let file = png(20, 20, 3);
    let long = "a".repeat(200_000);
    for key in ["name", "tags", "owner_id", "visibility", "nsfw"] {
        let mut fields = vec![(key, long.as_str())];
        if key != "name" {
            fields.push(("name", "ok"));
        }
        let r = w.post(Some(&alice), form(&fields, Some(&file))).await;
        assert_eq!(
            (r.status, r.body["error"].as_str()),
            (StatusCode::BAD_REQUEST, Some("bad_form")),
            "{key}"
        );
    }
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 0);
    w.db.close().await;
}

#[tokio::test]
async fn known_bytes_whose_original_is_gone_are_stored_and_made_again() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("43").await;
    let file = png(64, 64, 43);
    assert_eq!(
        w.upload(&alice, "first", &file).await.status,
        StatusCode::ACCEPTED
    );
    // Its files were made, then the storage moved and took everything with it.
    {
        let mut conn = w.db.conn().await;
        sqlx::query("UPDATE files SET variants = '[{\"name\":\"1x.webp\",\"format\":\"webp\",\"scale\":1,\"width\":32,\"height\":32,\"size\":10,\"is_static\":false}]'")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    for key in w.store.keys() {
        w.store.delete(&key).await.unwrap();
    }
    // The same bytes again: the original is back, the old files forgotten, a new job queued.
    let r = w.upload(&alice, "again", &file).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    assert_eq!(r.body["files"], json!([]));
    assert_eq!(
        w.store.keys(),
        vec![format!("originals/{}", sha_hex(&file))]
    );
    assert_eq!(
        w.count("SELECT count(*) FROM jobs WHERE kind = 'emote.transcode'")
            .await,
        2
    );
    assert_eq!(
        w.count("SELECT count(*) FROM files WHERE variants = '[]'::jsonb")
            .await,
        1
    );
    w.db.close().await;
}

/// Whoever uploads one emote doesn't wait for all of someone else's.
#[tokio::test]
async fn accounts_take_turns_with_their_uploads() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let (alice, bob) = (w.user("45").await, w.user("46").await);
    for (user, seed) in [(&alice, 45), (&alice, 46), (&bob, 47)] {
        let r = w.upload(user, "mine", &png(64, 64, seed)).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    }
    let mut conn = w.db.conn().await;
    let places: Vec<i64> =
        sqlx::query_scalar("SELECT place FROM jobs WHERE kind = 'emote.transcode' ORDER BY id")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert_eq!(places, [3, 4, 3]);
    drop(conn);
    w.db.close().await;
}

/// An import can stop between recording a file and asking for its pictures.
#[tokio::test]
async fn known_bytes_without_pictures_get_them_made() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let alice = w.user("44").await;
    let file = png(64, 64, 44);
    let made = "SELECT count(*) FROM jobs WHERE kind = 'emote.transcode'";
    // Uploaded after `sql`, which leaves this many jobs behind.
    for (sql, jobs) in [
        ("SELECT 1", 1),
        ("DELETE FROM jobs", 1),
        (
            "UPDATE files SET variants = '[{\"name\":\"1x.webp\",\"format\":\"webp\",\"scale\":1,\"width\":32,\"height\":32,\"size\":10,\"is_static\":false}]'",
            1,
        ),
    ] {
        let mut conn = w.db.conn().await;
        sqlx::query(sql).execute(&mut *conn).await.unwrap();
        drop(conn);
        let r = w.upload(&alice, "same", &file).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
        assert_eq!(w.count(made).await, jobs, "after {sql}");
    }
    w.db.close().await;
}

/// A role above User that denies `emotes.upload` stops uploads User allows; a role above that one
/// allowing it again lets them through (ADR 0010, amendment 2026/11/22).
#[tokio::test]
async fn a_role_that_denies_uploading_stops_uploads() {
    let Some(w) = World::new(true).await else {
        return;
    };
    let muted = w.user("71").await;
    let mut conn = w.db.conn().await;
    let role = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "Muted",
            description: None,
            position: 5,
            permissions: &[],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::set_effects(&mut conn, role.id, &[], &["emotes.upload"])
        .await
        .unwrap();
    cyex_tv_db::roles::assign(&mut conn, muted.id, role.id, None)
        .await
        .unwrap();
    drop(conn);

    let r = w.upload(&muted, "mutedPog", &png(112, 112, 3)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{:?}", r.body);
    assert_eq!(r.body["error"], "forbidden", "{:?}", r.body);
    assert_eq!(w.count("SELECT count(*) FROM emotes").await, 0);

    // A more senior role that allows it wins over the Deny below.
    let mut conn = w.db.conn().await;
    let trusted = cyex_tv_db::roles::create(
        &mut conn,
        &cyex_tv_db::roles::NewRole {
            name: "Trusted",
            description: None,
            position: 9,
            permissions: &["emotes.upload"],
            created_by: None,
        },
    )
    .await
    .unwrap();
    cyex_tv_db::roles::assign(&mut conn, muted.id, trusted.id, None)
        .await
        .unwrap();
    drop(conn);
    let r = w.upload(&muted, "mutedPog", &png(112, 112, 3)).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.body);
    w.db.close().await;
}
