//! A database and a store with a picture for every job that makes pictures, each queued.
#![allow(dead_code)]

use std::path::PathBuf;
use std::time::Duration;

use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::avatars::{self, NewAvatar};
use cyex_tv_db::cosmetics::{self, NewImage};
use cyex_tv_db::files::{self, NewFile};
use cyex_tv_db::testing::TestDb;
use cyex_tv_db::{ids, jobs};
use cyex_tv_shared::model::{CosmeticKind, Platform};
use cyex_tv_storage::{
    Put, Store, avatar_original_key, cosmetic_original_key, original_key, sigv4,
};
use cyex_tv_worker::make_process::Maker;
use cyex_tv_worker::{
    Ctx, Handlers, Limits, Outcome, avatars as avatar_jobs, avif_backfill,
    cosmetics as cosmetic_jobs, paint_avif, run_one, transcode,
};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// With the worker's real binary.
pub fn maker() -> Maker {
    Maker::new(PathBuf::from(env!("CARGO_BIN_EXE_cyex-tv-worker")))
}

/// An animated square of moving stripes; `seed` makes it another file.
pub fn gif(side: u32, frames: u32, seed: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut out, 30);
    encoder.set_repeat(Repeat::Infinite).unwrap();
    for frame in 0..frames {
        let picture = RgbaImage::from_fn(side, side, |x, y| {
            let stripe = |at: u32| (at / 16 % 8 * 32) as u8;
            Rgba([stripe(x + frame * 5), stripe(y), seed, 255])
        });
        let delay = Delay::from_numer_denom_ms(80, 1);
        encoder
            .encode_frame(Frame::from_parts(picture, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    out
}

/// What the queued pictures are.
pub struct Pictures {
    pub emote: Uuid,
    pub avatar: Uuid,
    pub badge: Uuid,
    pub paint: Uuid,
}

pub struct World {
    pub db: TestDb,
    pub store: Store,
    pub ctx: Ctx,
}

fn sha256(bytes: &[u8]) -> ([u8; 32], String) {
    let sha: [u8; 32] = Sha256::digest(bytes).into();
    (sha, sigv4::hex(&sha))
}

fn names(files: &Value) -> Vec<String> {
    let files = files.as_array().unwrap();
    files
        .iter()
        .map(|file| file["name"].as_str().unwrap().to_owned())
        .collect()
}

impl World {
    pub async fn new() -> Option<Self> {
        let db = TestDb::new().await?;
        let store = Store::memory();
        let ctx = Ctx {
            db: db.pool.clone(),
            store: Some(store.clone()),
            purge: None,
            polar: None,
            stripe: None,
        };
        Some(Self { db, store, ctx })
    }

    /// Runs the next job, if one is due.
    pub async fn run(&self, timeout: Duration) -> Option<(i64, Outcome)> {
        let handlers = Handlers::default()
            .on(transcode::KIND, transcode::run)
            .on(avatar_jobs::TRANSCODE, avatar_jobs::transcode)
            .on(cosmetic_jobs::KIND, cosmetic_jobs::run)
            .on(paint_avif::KIND, paint_avif::run)
            .on(avif_backfill::KIND, avif_backfill::run);
        let limits = Limits {
            lease: Duration::from_secs(120),
            timeout,
            poll: Duration::from_millis(50),
        };
        run_one(&self.ctx, &handlers, limits).await.unwrap()
    }

    pub async fn job(&self, id: i64) -> jobs::Job {
        let mut conn = self.db.conn().await;
        jobs::get(&mut conn, id).await.unwrap().unwrap()
    }

    pub async fn enqueue(&self, kind: &str, payload: &Value) -> i64 {
        let mut conn = self.db.conn().await;
        jobs::enqueue(&mut conn, kind, payload, 5).await.unwrap()
    }

    /// Makes every retry due now, instead of after its backoff.
    pub async fn make_due(&self) {
        sqlx::query("UPDATE jobs SET run_after = now()")
            .execute(&self.db.pool)
            .await
            .unwrap();
    }

    async fn put(&self, key: &str, bytes: Vec<u8>) {
        let put = Put {
            content_type: "image/gif",
            cache_control: None,
        };
        self.store.put(key, bytes.into(), put).await.unwrap();
    }

    async fn emote(&self, bytes: Vec<u8>) -> Uuid {
        let (sha, hex) = sha256(&bytes);
        let key = original_key(&hex);
        self.put(&key, bytes).await;
        let new = NewFile {
            sha256: &sha,
            dhash: None,
            mime: "image/gif",
            width: 64,
            height: 64,
            frame_count: 3,
            storage_key: &key,
        };
        let mut conn = self.db.conn().await;
        let (file, _) = files::insert_or_get(&mut conn, &new).await.unwrap();
        file.id
    }

    pub async fn avatar(&self, bytes: Vec<u8>) -> Uuid {
        let (sha, hex) = sha256(&bytes);
        self.put(&avatar_original_key(&hex), bytes).await;
        let mut conn = self.db.conn().await;
        let profile = Profile {
            platform: Platform::Twitch,
            platform_user_id: "9201",
            login: "pictured",
            display_name: "pictured",
            avatar: None,
        };
        let signed = accounts::sign_in(&mut conn, profile).await.unwrap();
        let new = NewAvatar {
            sha256: &sha,
            mime: "image/gif",
            width: 64,
            height: 64,
            frame_count: 3,
            animated: true,
        };
        let inserted = avatars::insert(&mut conn, signed.account.id, &new).await;
        inserted.unwrap().avatar.id
    }

    pub async fn cosmetic(&self, kind: CosmeticKind, bytes: Vec<u8>) -> Uuid {
        let (sha, hex) = sha256(&bytes);
        let key = cosmetic_original_key(&hex);
        self.put(&key, bytes).await;
        let new = NewImage {
            kind,
            sha256: &sha,
            mime: "image/gif",
            width: 64,
            height: 64,
            frame_count: 3,
            animated: true,
            storage_key: &key,
            created_by: None,
        };
        let mut conn = self.db.conn().await;
        let (image, _) = cosmetics::insert_image(&mut conn, &new).await.unwrap();
        image.id
    }

    /// A paint whose WebP files are there and large, so it gets the larger AVIF sizes.
    pub async fn large_paint(&self, bytes: Vec<u8>) -> Uuid {
        let paint = self.cosmetic(CosmeticKind::Paint, bytes).await;
        let webp = ["2x", "4x"].map(|stem| {
            json!({ "name": format!("{stem}.webp"), "format": "webp", "scale": 2, "width": 64,
                "height": 64, "size": paint_avif::MIN_WEBP_BYTES, "is_static": false, "url": "",
                "mime": "" })
        });
        let mut conn = self.db.conn().await;
        cosmetics::set_image_variants(&mut conn, paint, &json!(webp))
            .await
            .unwrap();
        paint
    }

    /// Queues a picture of each kind.
    pub async fn queue_pictures(&self) -> Pictures {
        let emote = self.emote(gif(64, 3, 1)).await;
        let avatar = self.avatar(gif(64, 3, 2)).await;
        let badge = self.cosmetic(CosmeticKind::Badge, gif(72, 3, 3)).await;
        let paint = self.large_paint(gif(64, 3, 4)).await;
        for (kind, name, id) in [
            (transcode::KIND, "file_id", emote),
            (avatar_jobs::TRANSCODE, "avatar_id", avatar),
            (cosmetic_jobs::KIND, "image_id", badge),
            (paint_avif::KIND, "image_id", paint),
        ] {
            let mut payload = json!({});
            payload[name] = json!(ids::to_text(id));
            self.enqueue(kind, &payload).await;
        }
        Pictures {
            emote,
            avatar,
            badge,
            paint,
        }
    }

    pub async fn emote_files(&self, id: Uuid) -> Vec<String> {
        let mut conn = self.db.conn().await;
        let file = files::get(&mut conn, id).await.unwrap().unwrap();
        names(&file.variants)
    }

    /// A profile picture's state, and what it says when it failed.
    pub async fn avatar_state(&self, id: Uuid) -> (String, Option<String>) {
        let mut conn = self.db.conn().await;
        let avatar = avatars::get(&mut conn, id).await.unwrap().unwrap();
        (avatar.state, avatar.error)
    }

    pub async fn cosmetic_files(&self, id: Uuid) -> Vec<String> {
        let mut conn = self.db.conn().await;
        let image = cosmetics::get_image(&mut conn, id).await.unwrap().unwrap();
        names(&image.variants)
    }
}
