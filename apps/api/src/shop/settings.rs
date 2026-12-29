//! The shop's pause switch and banner (ADR 0076), set by staff with `shop.manage` or
//! `shop.status`.
//!
//! - **Paused:** `startCheckout` and `startCartCheckout` answer `shop_paused`. Items stay listed;
//!   payments of checkouts made before are still taken and fulfilled by the webhooks; refunds,
//!   redeem codes and subscriptions aren't affected.
//! - **Banner:** one line at the top of the shop page, with an optional link, a tone, on or off,
//!   and an optional start and end. Its version goes up when its text, link or tone changes, so
//!   the website shows a banner someone dismissed again once it says something new.
//!
//! Both are read straight from the database (one row); every change is audited
//! (`shop.paused`, `shop.resumed`, `shop.banner_changed`).

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use cyex_tv_auth::Caller;
use cyex_tv_db::{reads, shop_settings as db};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, ShopBanner, ShopBannerInput, ShopBannerTone, ShopSettings, ShopStatus,
};
use cyex_tv_shared::{permissions, text};
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};

use super::{staff_rate_limited, timestamp};
use crate::catalog::require_any;
use crate::errors::{self, Audit, bad, db_error, record_audit, sqlx_error};
use crate::state::AppState;
use crate::views::time;

/// The banner's line, at most.
pub const BANNER_TEXT_MAX: usize = 200;

/// New checkouts are refused while the shop is paused.
pub fn shop_paused() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "shop_paused",
        "The shop is paused for now, so nothing can be bought. Subscriptions aren't affected.",
    )
}

/// `shop_paused` while staff pause the shop.
pub async fn ensure_open(conn: &mut PgConnection) -> ApiResult<()> {
    if db::paused(conn).await.map_err(db_error)? {
        return Err(shop_paused());
    }
    Ok(())
}

fn banner_of(row: &db::Stored) -> Option<ShopBanner> {
    let text = row.banner_text.clone()?;
    Some(ShopBanner {
        text,
        link_url: row.banner_link.clone(),
        tone: ShopBannerTone::parse(&row.banner_tone),
        version: u32::try_from(row.banner_version).unwrap_or(0),
        enabled: row.banner_enabled,
        starts_at: row.banner_starts_at.map(time),
        ends_at: row.banner_ends_at.map(time),
    })
}

/// Whether the saved banner shows at `now`: there is one, it is on, and `now` is in its times.
pub fn banner_live(row: &db::Stored, now: DateTime<Utc>) -> bool {
    row.banner_text.is_some()
        && row.banner_enabled
        && row.banner_starts_at.is_none_or(|s| s <= now)
        && row.banner_ends_at.is_none_or(|e| now < e)
}

/// Where the shop stands, for everyone: paused or not, and the banner to show now.
pub async fn status(state: &AppState) -> ApiResult<ShopStatus> {
    let mut conn = errors::conn(state).await?;
    let row = db::get(&mut conn).await.map_err(db_error)?;
    let now = Utc::now();
    Ok(ShopStatus {
        paused: row.as_ref().is_some_and(|r| r.paused),
        banner: row
            .as_ref()
            .filter(|r| banner_live(r, now))
            .and_then(banner_of),
        provider: state.payment_provider.as_str().to_owned(),
    })
}

async fn view(conn: &mut PgConnection, row: Option<&db::Stored>) -> ApiResult<ShopSettings> {
    let Some(row) = row else {
        return Ok(ShopSettings {
            paused: false,
            paused_at: None,
            banner: None,
            banner_live: false,
            updated_at: None,
            updated_by: None,
        });
    };
    let updated_by = match row.updated_by {
        Some(by) => reads::summaries(conn, &[by])
            .await
            .map_err(db_error)?
            .get(&by)
            .map(AccountSummary::from),
        None => None,
    };
    Ok(ShopSettings {
        paused: row.paused,
        paused_at: row.paused_at.map(time),
        banner: banner_of(row),
        banner_live: banner_live(row, Utc::now()),
        updated_at: Some(time(row.updated_at)),
        updated_by,
    })
}

/// Who pauses the shop and sets its banner.
const STAFF: &[&str] = &[permissions::SHOP_MANAGE, permissions::SHOP_STATUS];

/// The settings as saved, for staff with `shop.manage` or `shop.status`.
pub async fn settings(state: &AppState, caller: &Caller) -> ApiResult<ShopSettings> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, STAFF).await?;
    let row = db::get(&mut conn).await.map_err(db_error)?;
    view(&mut conn, row.as_ref()).await
}

/// Pauses or resumes new checkouts. Needs `shop.manage` or `shop.status`; a change is audited (`shop.paused`,
/// `shop.resumed`), the same state again changes nothing.
pub async fn set_paused(
    state: &AppState,
    caller: &Caller,
    paused: bool,
) -> ApiResult<ShopSettings> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, STAFF).await?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::lock(&mut tx).await.map_err(db_error)?;
    let row = if before.as_ref().is_some_and(|b| b.paused == paused) {
        before
    } else {
        let row = db::set_paused(&mut tx, paused, caller.account_id)
            .await
            .map_err(db_error)?;
        record_audit(
            &mut tx,
            Some(caller.account_id),
            Audit::new(
                if paused {
                    "shop.paused"
                } else {
                    "shop.resumed"
                },
                "shop_settings",
                "shop",
            )
            .change(
                Some(json!({ "paused": !paused })),
                Some(json!({ "paused": paused })),
            ),
        )
        .await?;
        Some(row)
    };
    let out = view(&mut tx, row.as_ref()).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

/// The banner staff wrote, checked: one line of 1 to 200 characters, an optional link
/// (`https://` or a path on cyex.tv), and an end in the future after the start.
pub fn banner_fields(input: &ShopBannerInput, now: DateTime<Utc>) -> ApiResult<db::Banner> {
    let body = input.text.trim();
    let len = body.chars().count();
    if len == 0 || len > BANNER_TEXT_MAX || text::has_unsafe(body, false) {
        return Err(bad(
            "bad_text",
            "The banner must be a single line of 1 to 200 characters.",
        ));
    }
    let link = crate::site::link(input.link_url.as_deref())?;
    let starts_at = timestamp(input.starts_at.as_deref())?;
    let ends_at = timestamp(input.ends_at.as_deref())?;
    if let Some(end) = ends_at {
        if end <= now {
            return Err(bad("bad_time", "End time must be in the future."));
        }
        if starts_at.is_some_and(|s| end <= s) {
            return Err(bad("bad_time", "End time must be after the start time."));
        }
    }
    Ok(db::Banner {
        text: body.to_owned(),
        link,
        tone: input
            .tone
            .unwrap_or(ShopBannerTone::Info)
            .as_str()
            .to_owned(),
        enabled: input.enabled.unwrap_or(true),
        starts_at,
        ends_at,
    })
}

fn banner_json(row: Option<&db::Stored>) -> Value {
    row.and_then(banner_of).map_or(Value::Null, |b| {
        serde_json::to_value(b).unwrap_or(Value::Null)
    })
}

/// Saves the shop banner, or removes it (`input` null). Needs `shop.manage` or `shop.status`; audited
/// (`shop.banner_changed`).
pub async fn set_banner(
    state: &AppState,
    caller: &Caller,
    input: Option<&ShopBannerInput>,
) -> ApiResult<ShopSettings> {
    let mut conn = errors::conn(state).await?;
    require_any(&mut conn, caller, STAFF).await?;
    let fields = input.map(|i| banner_fields(i, Utc::now())).transpose()?;
    staff_rate_limited(state, caller)?;
    let mut tx = conn.begin().await.map_err(sqlx_error)?;
    let before = db::lock(&mut tx).await.map_err(db_error)?;
    let row = db::set_banner(&mut tx, fields.as_ref(), caller.account_id)
        .await
        .map_err(db_error)?;
    record_audit(
        &mut tx,
        Some(caller.account_id),
        Audit::new("shop.banner_changed", "shop_settings", "shop").change(
            Some(banner_json(before.as_ref())),
            Some(banner_json(Some(&row))),
        ),
    )
    .await?;
    let out = view(&mut tx, Some(&row)).await?;
    tx.commit().await.map_err(sqlx_error)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(text: &str) -> ShopBannerInput {
        ShopBannerInput {
            text: text.to_owned(),
            link_url: None,
            tone: None,
            enabled: None,
            starts_at: None,
            ends_at: None,
        }
    }

    fn stored(now: DateTime<Utc>) -> db::Stored {
        db::Stored {
            paused: false,
            paused_at: None,
            banner_text: Some("Winter sale".into()),
            banner_link: None,
            banner_tone: "info".into(),
            banner_enabled: true,
            banner_starts_at: None,
            banner_ends_at: None,
            banner_version: 3,
            updated_at: now,
            updated_by: None,
        }
    }

    #[test]
    fn banners_are_checked() {
        let now = Utc::now();
        let ok = banner_fields(&input("  Winter sale  "), now).unwrap();
        assert_eq!(ok.text, "Winter sale");
        assert_eq!((ok.tone.as_str(), ok.enabled), ("info", true));
        assert_eq!(
            banner_fields(&input(" "), now).unwrap_err().code,
            "bad_text"
        );
        assert_eq!(
            banner_fields(&input(&"x".repeat(201)), now)
                .unwrap_err()
                .code,
            "bad_text"
        );
        assert_eq!(
            banner_fields(&input("two\nlines"), now).unwrap_err().code,
            "bad_text"
        );
        let mut linked = input("Sale");
        linked.link_url = Some("javascript:alert(1)".into());
        assert_eq!(banner_fields(&linked, now).unwrap_err().code, "bad_link");
        linked.link_url = Some("/shop".into());
        assert_eq!(
            banner_fields(&linked, now).unwrap().link.as_deref(),
            Some("/shop")
        );
        let mut past = input("Sale");
        past.ends_at = Some("2020-01-01T00:00:00Z".into());
        assert_eq!(banner_fields(&past, now).unwrap_err().code, "bad_time");
        let mut backwards = input("Sale");
        backwards.starts_at = Some("2999-01-02T00:00:00Z".into());
        backwards.ends_at = Some("2999-01-01T00:00:00Z".into());
        assert_eq!(banner_fields(&backwards, now).unwrap_err().code, "bad_time");
    }

    #[test]
    fn a_banner_shows_when_on_and_in_its_times() {
        let now = Utc::now();
        let row = stored(now);
        assert!(banner_live(&row, now));
        let mut off = stored(now);
        off.banner_enabled = false;
        assert!(!banner_live(&off, now));
        let mut later = stored(now);
        later.banner_starts_at = Some(now + chrono::Duration::hours(1));
        assert!(!banner_live(&later, now));
        let mut over = stored(now);
        over.banner_ends_at = Some(now);
        assert!(!banner_live(&over, now));
        let mut none = stored(now);
        none.banner_text = None;
        assert!(!banner_live(&none, now));
        assert_eq!(banner_of(&row).unwrap().version, 3);
        assert!(banner_of(&none).is_none());
    }

    #[test]
    fn paused_says_so() {
        let err = shop_paused();
        assert_eq!(err.code, "shop_paused");
        assert!(err.message.contains("Subscriptions"));
    }
}
