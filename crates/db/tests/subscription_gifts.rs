//! Gifted subscriptions (ADR 0053) against a real Postgres: the gift row and its checks, gifted
//! periods (stacked, once per gift, revoked without leaving a gap), settling once, what the
//! recipient sees, and the plan of a Polar subscription.

mod common;

use chrono::{Duration, Utc};
use common::TestDb;
use cyex_tv_db::accounts::{self, Profile};
use cyex_tv_db::ids::new_id;
use cyex_tv_db::polar_subscriptions::{self as polar, NewCheckout};
use cyex_tv_db::subscription_gifts::{self as gifts, Kind, NewGift, Paid};
use cyex_tv_db::subscriptions::{self, Plan, Source, SubscriptionRow};
use cyex_tv_shared::model::Platform;
use sqlx::PgConnection;
use uuid::Uuid;

macro_rules! db {
    () => {
        match TestDb::new().await {
            Some(db) => db,
            None => return,
        }
    };
}

async fn account(conn: &mut PgConnection, id: &str) -> Uuid {
    accounts::sign_in(
        conn,
        Profile {
            platform: Platform::Twitch,
            platform_user_id: id,
            login: &format!("gift{id}"),
            display_name: &format!("gift{id}"),
            avatar: None,
        },
    )
    .await
    .unwrap()
    .account
    .id
}

async fn gift(conn: &mut PgConnection, buyer: Uuid, recipient: Uuid, kind: Kind, n: u32) -> Uuid {
    gifts::insert(
        conn,
        NewGift {
            provider: "polar",
            id: new_id(),
            buyer,
            recipient,
            kind,
            anonymous: false,
            product_id: "prod_test_gift",
            checkout_id: &format!("checkout_test_g{n}"),
            checkout_url: Some("https://buy.polar.sh/polar_c_test"),
            checkout_expires_at: Some(Utc::now() + Duration::hours(1)),
            currency: Some("USD"),
        },
    )
    .await
    .unwrap()
    .id
}

/// Days given at once, as a trial's or staff's are.
async fn given(conn: &mut PgConnection, account: Uuid, days: i32) -> SubscriptionRow {
    let source = Source {
        kind: "staff",
        code_id: None,
        batch_id: None,
    };
    subscriptions::grant(conn, account, days, source)
        .await
        .unwrap()
}

fn paid(order: &str) -> Paid<'_> {
    Paid {
        polar_order_id: order,
        amount_cents: Some(399),
        currency: Some("USD"),
    }
}

/// Live periods of an account, oldest first: start, end.
async fn live(
    conn: &mut PgConnection,
    account: Uuid,
) -> Vec<(chrono::DateTime<Utc>, chrono::DateTime<Utc>)> {
    sqlx::query_as(
        "SELECT starts_at, ends_at FROM account_subscriptions
          WHERE account_id = $1 AND revoked_at IS NULL ORDER BY starts_at, id",
    )
    .bind(account)
    .fetch_all(conn)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_gift_to_yourself_is_refused_by_the_database() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9900").await;
    let err = gifts::insert(
        &mut c,
        NewGift {
            provider: "polar",
            id: new_id(),
            buyer: a,
            recipient: a,
            kind: Kind::Month,
            anonymous: false,
            product_id: "prod_test_gift",
            checkout_id: "checkout_test_self",
            checkout_url: None,
            checkout_expires_at: None,
            currency: None,
        },
    )
    .await
    .unwrap_err();
    assert!(
        err.to_string().contains("subscription_gifts_not_self"),
        "{err}"
    );
    // Kind and length go together.
    let b = account(&mut c, "9901").await;
    let err = sqlx::query(
        "INSERT INTO subscription_gifts (id, buyer_id, recipient_id, kind, months, days,
                                         product_id, checkout_id, anonymous)
         VALUES ($1, $2, $3, 'month', 1, 365, 'p', 'checkout_test_len', false)",
    )
    .bind(new_id())
    .bind(a)
    .bind(b)
    .execute(&mut *c)
    .await
    .unwrap_err();
    assert!(err.to_string().contains("check"), "{err}");
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn gifted_days_come_after_paid_time_once_per_gift() {
    let db = db!();
    let mut c = db.conn().await;
    let buyer = account(&mut c, "9910").await;
    let to = account(&mut c, "9911").await;
    // Paid time running for 10 more days.
    let paid_end = Utc::now() + Duration::days(10);
    sqlx::query(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES ($1, $2, 'subscriber', 'staff', now() - interval '20 days', $3)",
    )
    .bind(new_id())
    .bind(to)
    .bind(paid_end)
    .execute(&mut *c)
    .await
    .unwrap();

    let g = gift(&mut c, buyer, to, Kind::Month, 1).await;
    let period = subscriptions::grant_gift(&mut c, to, g, Kind::Month.days(), true)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(period.gift_id, Some(g));
    assert!((period.starts_at - paid_end).num_seconds().abs() < 1);
    // A gifted month is active 31 days; the next period stacks on its 30 (owner, 2026/12/22).
    assert_eq!((period.ends_at - period.starts_at).num_days(), 31);
    let billed = period.billing_ends_at.unwrap();
    assert_eq!((billed - period.starts_at).num_days(), 30);
    // The same gift again gives nothing more.
    assert!(
        subscriptions::grant_gift(&mut c, to, g, 30, true)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(live(&mut c, to).await.len(), 2);
    assert_eq!(
        subscriptions::of_gift(&mut c, g).await.unwrap().unwrap().id,
        period.id
    );

    // A year from another gift stacks after the month.
    let y = gift(&mut c, buyer, to, Kind::Year, 2).await;
    let year = subscriptions::grant_gift(&mut c, to, y, Kind::Year.days(), false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(year.starts_at, billed);
    assert_eq!((year.ends_at - year.starts_at).num_days(), 365);
    assert_eq!(year.billing_ends_at, None);
    // Access runs to the year's end, the month's grace day inside it.
    assert_eq!(
        subscriptions::ends_at(&mut c, to).await.unwrap(),
        Some(year.ends_at)
    );

    // A gift period has to be a gift: the source check holds.
    let err = sqlx::query("UPDATE account_subscriptions SET source = 'staff' WHERE id = $1")
        .bind(year.id)
        .execute(&mut *c)
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("account_subscriptions_gift_source"),
        "{err}"
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_revoked_gift_takes_back_what_is_left_and_later_time_moves_up() {
    let db = db!();
    let mut c = db.conn().await;
    let buyer = account(&mut c, "9920").await;
    let to = account(&mut c, "9921").await;
    let first = gift(&mut c, buyer, to, Kind::Month, 1).await;
    let second = gift(&mut c, buyer, to, Kind::Month, 2).await;
    let p1 = subscriptions::grant_gift(&mut c, to, first, 30, true)
        .await
        .unwrap()
        .unwrap();
    let p2 = subscriptions::grant_gift(&mut c, to, second, 30, true)
        .await
        .unwrap()
        .unwrap();
    // Two gifted months back to back: 30 x 2 + 1 days.
    assert_eq!(Some(p2.starts_at), p1.billing_ends_at);
    assert_eq!((p2.ends_at - p1.starts_at).num_days(), 61);

    // The queued one goes: nothing after it to move, the running one stays.
    let gone = subscriptions::revoke_period(&mut c, p2.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(gone.id, p2.id);
    assert!(
        subscriptions::revoke_period(&mut c, p2.id)
            .await
            .unwrap()
            .is_none()
    );
    let periods = live(&mut c, to).await;
    assert_eq!(periods.len(), 1);
    assert_eq!(periods[0].1, p1.ends_at);

    // A third queued after the first; revoking the running first moves it up to now (by the
    // first's paid 30 days, its grace was never paid), keeping its 31 days.
    let third = gift(&mut c, buyer, to, Kind::Month, 3).await;
    let p3 = subscriptions::grant_gift(&mut c, to, third, 30, true)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(Some(p3.starts_at), p1.billing_ends_at);
    subscriptions::revoke_period(&mut c, p1.id)
        .await
        .unwrap()
        .unwrap();
    let periods = live(&mut c, to).await;
    assert_eq!(periods.len(), 1);
    assert!(
        (periods[0].0 - Utc::now()).num_seconds().abs() < 5,
        "{periods:?}"
    );
    assert_eq!((periods[0].1 - periods[0].0).num_days(), 31);
    assert!(subscriptions::has_period(&mut c, to).await.unwrap());
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_gift_settles_once_and_only_paid_ones_that_gave_time_are_received() {
    let db = db!();
    let mut c = db.conn().await;
    let buyer = account(&mut c, "9930").await;
    let to = account(&mut c, "9931").await;
    let g = gift(&mut c, buyer, to, Kind::Month, 1).await;
    assert_eq!(gifts::open_count(&mut c, buyer).await.unwrap(), 1);
    assert!(
        gifts::reusable(&mut c, buyer, to, Kind::Month, false, "prod_test_gift")
            .await
            .unwrap()
            .is_some()
    );
    // Another anonymity or kind is another checkout.
    assert!(
        gifts::reusable(&mut c, buyer, to, Kind::Month, true, "prod_test_gift")
            .await
            .unwrap()
            .is_none()
    );
    // Pending: the recipient sees nothing.
    assert!(gifts::received(&mut c, to, 10).await.unwrap().is_empty());

    assert!(
        gifts::settle(&mut c, g, gifts::PAID, paid("order_test_1"))
            .await
            .unwrap()
    );
    // A second order can't settle it again, nor can the first.
    assert!(
        !gifts::settle(&mut c, g, gifts::PAID, paid("order_test_2"))
            .await
            .unwrap()
    );
    assert!(
        !gifts::settle(&mut c, g, gifts::PAID, paid("order_test_1"))
            .await
            .unwrap()
    );
    let row = gifts::lock_by_order(&mut c, "order_test_1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, gifts::PAID);
    assert_eq!(row.checkout_url, None);
    assert_eq!(gifts::open_count(&mut c, buyer).await.unwrap(), 0);
    // Paid but no period yet: still not shown.
    assert!(gifts::received(&mut c, to, 10).await.unwrap().is_empty());
    subscriptions::grant_gift(&mut c, to, g, 30, true)
        .await
        .unwrap();
    assert_eq!(gifts::received(&mut c, to, 10).await.unwrap().len(), 1);
    assert_eq!(gifts::sent(&mut c, buyer, 10).await.unwrap().len(), 1);
    assert!(gifts::sent(&mut c, to, 10).await.unwrap().is_empty());

    // An expired one that was never paid can take a late payment; a mismatch is kept as such.
    let late = gift(&mut c, buyer, to, Kind::Month, 2).await;
    assert!(gifts::expire(&mut c, late).await.unwrap());
    assert!(!gifts::expire(&mut c, late).await.unwrap());
    assert!(
        gifts::settle(&mut c, late, gifts::MISMATCH, paid("order_test_3"))
            .await
            .unwrap()
    );
    assert_eq!(
        gifts::get(&mut c, late).await.unwrap().unwrap().status,
        gifts::MISMATCH
    );
    assert!(gifts::mark_refunded(&mut c, g).await.unwrap());
    assert!(!gifts::mark_refunded(&mut c, g).await.unwrap());
    assert_eq!(gifts::of_account(&mut c, to, 10).await.unwrap().len(), 2);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn one_gift_start_per_buyer_at_a_time() {
    let db = db!();
    let mut a = db.conn().await;
    let mut b = db.conn().await;
    let buyer = account(&mut a, "9940").await;
    let mut ta = sqlx::Connection::begin(&mut *a).await.unwrap();
    let mut tb = sqlx::Connection::begin(&mut *b).await.unwrap();
    assert!(gifts::try_lock_buyer(&mut ta, buyer).await.unwrap());
    assert!(!gifts::try_lock_buyer(&mut tb, buyer).await.unwrap());
    ta.commit().await.unwrap();
    assert!(gifts::try_lock_buyer(&mut tb, buyer).await.unwrap());
    tb.commit().await.unwrap();
    drop(a);
    drop(b);
    db.close().await;
}

#[tokio::test]
async fn a_polar_checkout_keeps_its_plan_and_product() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9950").await;
    let row = polar::insert_pending(
        &mut c,
        a,
        NewCheckout {
            provider: "polar",
            checkout_id: "checkout_test_y",
            currency: Some("USD"),
            url: Some("https://buy.polar.sh/polar_c_test"),
            expires_at: Some(Utc::now() + Duration::hours(1)),
            plan: Plan::Yearly,
            product_id: "prod_test_yearly",
            trial_code_id: None,
            campaign_id: None,
            auto_renew: None,
            trial_head_days: None,
            moves_from: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(row.plan, "yearly");
    assert_eq!(row.product_id.as_deref(), Some("prod_test_yearly"));
    assert!(
        polar::open_checkout_of_plan(&mut c, a, Plan::Yearly, "prod_test_yearly")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        polar::open_checkout_of_plan(&mut c, a, Plan::Monthly, "prod_test_yearly")
            .await
            .unwrap()
            .is_none()
    );
    let err = sqlx::query("UPDATE polar_subscriptions SET plan = 'weekly' WHERE id = $1")
        .bind(row.id)
        .execute(&mut *c)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("check"), "{err}");
    polar::set_plan(&mut c, row.id, Plan::Monthly, "prod_test_monthly")
        .await
        .unwrap();
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn the_gift_checks_end_up_validated() {
    let db = db!();
    let mut c = db.conn().await;
    let open: Vec<String> = sqlx::query_scalar(
        "SELECT conname::text FROM pg_constraint
          WHERE conname IN ('account_subscriptions_gift_fkey', 'account_subscriptions_gift_source',
                            'account_subscriptions_source_check', 'polar_subscriptions_plan_check',
                            'polar_subscriptions_product_check')
            AND NOT convalidated",
    )
    .fetch_all(&mut *c)
    .await
    .unwrap();
    assert!(open.is_empty(), "{open:?}");
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint
          WHERE conname IN ('account_subscriptions_gift_fkey', 'account_subscriptions_gift_source',
                            'account_subscriptions_source_check', 'polar_subscriptions_plan_check',
                            'polar_subscriptions_product_check')",
    )
    .fetch_one(&mut *c)
    .await
    .unwrap();
    assert_eq!(count, 5);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_gifts_status_goes_with_its_order_and_times() {
    let db = db!();
    let mut c = db.conn().await;
    let buyer = account(&mut c, "9960").await;
    let to = account(&mut c, "9961").await;
    let g = gift(&mut c, buyer, to, Kind::Month, 1).await;
    for (sql, constraint) in [
        (
            "UPDATE subscription_gifts SET status = 'paid', paid_at = now() WHERE id = $1",
            "subscription_gifts_order_status",
        ),
        (
            "UPDATE subscription_gifts SET polar_order_id = 'order_test_x' WHERE id = $1",
            "subscription_gifts_unpaid_status",
        ),
        (
            "UPDATE subscription_gifts SET status = 'paid', polar_order_id = 'order_test_x' WHERE id = $1",
            "subscription_gifts_paid_at",
        ),
        (
            "UPDATE subscription_gifts SET status = 'refunded' WHERE id = $1",
            "subscription_gifts_refunded_at",
        ),
    ] {
        let err = sqlx::query(sql).bind(g).execute(&mut *c).await.unwrap_err();
        assert!(err.to_string().contains(constraint), "{sql}: {err}");
    }
    // Every write path keeps them: paid, then refunded.
    assert!(
        gifts::settle(&mut c, g, gifts::PAID, paid("order_test_y"))
            .await
            .unwrap()
    );
    assert!(gifts::mark_refunded(&mut c, g).await.unwrap());
    // Refunded before it was paid.
    let early = gift(&mut c, buyer, to, Kind::Month, 2).await;
    assert!(
        gifts::settle(&mut c, early, gifts::REFUNDED, paid("order_test_z"))
            .await
            .unwrap()
    );
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn time_a_renewal_follows_lasts_until_it_is_paid_and_moves_nothing() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9980").await;
    let trial = given(&mut c, a, 14).await;
    let charged_at = trial.ends_at;
    // Asked twice (two events of one start), it is a day once.
    for _ in 0..2 {
        subscriptions::cover_renewal(&mut c, a, charged_at)
            .await
            .unwrap();
        let periods = live(&mut c, a).await;
        assert_eq!(periods.len(), 1);
        assert_eq!(periods[0].1, charged_at + Duration::days(1));
    }
    // The first payment stacks where the trial ended.
    let next = charged_at + Duration::days(30);
    let paid = subscriptions::grant_polar_order(
        &mut c,
        a,
        "order_test_g1",
        "sub_test_g",
        Some(charged_at),
        Some(next),
        Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(paid.starts_at, charged_at);
    assert_eq!(paid.billing_ends_at, Some(next));

    // Time that lasts well past the renewal is left alone.
    let b = account(&mut c, "9981").await;
    let long = given(&mut c, b, 90).await;
    subscriptions::cover_renewal(&mut c, b, Utc::now() + Duration::days(14))
        .await
        .unwrap();
    assert_eq!(live(&mut c, b).await[0].1, long.ends_at);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_live_subscription_is_never_hidden_by_a_newer_second_one() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9982").await;
    let mut latest = Vec::new();
    // The one that runs, a second one that was ended, and a checkout never paid.
    for (n, (sub, status)) in [
        (Some("sub_test_live"), "active"),
        (Some("sub_test_second"), polar::DUPLICATE),
        (None, "pending"),
    ]
    .into_iter()
    .enumerate()
    {
        let checkout = format!("checkout_test_l{n}");
        polar::insert_pending(
            &mut c,
            a,
            NewCheckout {
                provider: "stripe",
                checkout_id: &checkout,
                currency: Some("USD"),
                url: None,
                expires_at: None,
                plan: Plan::Monthly,
                product_id: "price_test",
                trial_code_id: None,
                campaign_id: None,
                auto_renew: None,
                trial_head_days: None,
                moves_from: None,
            },
        )
        .await
        .unwrap();
        sqlx::query(
            "UPDATE polar_subscriptions
                SET polar_subscription_id = $2, status = $3,
                    created_at = now() + make_interval(secs => $4)
              WHERE checkout_id = $1",
        )
        .bind(&checkout)
        .bind(sub)
        .bind(status)
        .bind(n as f64)
        .execute(&mut *c)
        .await
        .unwrap();
        latest.push(polar::latest_of_account(&mut c, a).await.unwrap().unwrap());
    }
    for row in latest {
        assert_eq!(row.polar_subscription_id.as_deref(), Some("sub_test_live"));
    }
    // Once it is over, an ended one is still shown before a second one.
    sqlx::query("UPDATE polar_subscriptions SET status = 'canceled' WHERE polar_subscription_id = 'sub_test_live'")
        .execute(&mut *c)
        .await
        .unwrap();
    let row = polar::latest_of_account(&mut c, a).await.unwrap().unwrap();
    assert_eq!(row.polar_subscription_id.as_deref(), Some("sub_test_live"));
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_paid_plan_change_runs_to_polars_new_end_once() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9970").await;
    let month_end = Utc::now() + Duration::days(30);
    subscriptions::grant_polar_order(
        &mut c,
        a,
        "order_test_m",
        "sub_test_s",
        None,
        Some(month_end),
        Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    // Gifted days after the paid month.
    let buyer = account(&mut c, "9971").await;
    let g = gift(&mut c, buyer, a, Kind::Month, 3).await;
    let gifted = subscriptions::grant_gift(&mut c, a, g, 30, true)
        .await
        .unwrap()
        .unwrap();
    let year_end = Utc::now() + Duration::days(365);
    let p = subscriptions::extend_polar_order(&mut c, a, "order_test_u", "sub_test_s", year_end)
        .await
        .unwrap()
        .unwrap();
    // After the gift's 30 days (its grace day overlapped), as long as the paid time grew.
    assert_eq!(Some(p.starts_at), gifted.billing_ends_at);
    let billed_until = p.billing_ends_at.unwrap();
    assert_eq!(p.ends_at - billed_until, Duration::days(1));
    assert!(
        ((billed_until - p.starts_at) - (year_end - month_end))
            .num_seconds()
            .abs()
            < 2
    );
    assert!(
        subscriptions::extend_polar_order(&mut c, a, "order_test_u", "sub_test_s", year_end)
            .await
            .unwrap()
            .is_none()
    );
    // An end that isn't later, or too far out, adds nothing.
    assert!(
        subscriptions::extend_polar_order(&mut c, a, "order_test_v", "sub_test_s", month_end)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        subscriptions::extend_polar_order(
            &mut c,
            a,
            "order_test_w",
            "sub_test_s",
            Utc::now() + Duration::days(500)
        )
        .await
        .unwrap()
        .is_none()
    );
    // What the recipient sees comes with its period, in one read.
    gifts::settle(&mut c, g, gifts::PAID, paid("order_test_g"))
        .await
        .unwrap();
    let got = gifts::received_with_periods(&mut c, a, 10).await.unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].gift.id, g);
    assert_eq!((got[0].ends_at - got[0].starts_at).num_days(), 31);
    drop(c);
    db.close().await;
}

#[tokio::test]
async fn a_refunded_payment_moves_later_time_up_like_a_refunded_gift() {
    let db = db!();
    let mut c = db.conn().await;
    let a = account(&mut c, "9980").await;
    let buyer = account(&mut c, "9981").await;
    // A paid month running now, a gifted month queued after it.
    let paid_end = Utc::now() + Duration::days(30);
    let month = subscriptions::grant_polar_order(
        &mut c,
        a,
        "order_test_r1",
        "sub_test_r",
        None,
        Some(paid_end),
        Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    let g = gift(&mut c, buyer, a, Kind::Month, 4).await;
    let gifted = subscriptions::grant_gift(&mut c, a, g, 30, true)
        .await
        .unwrap()
        .unwrap();
    // On the paid month's billing end; the month itself stays active 31 days.
    assert_eq!(Some(gifted.starts_at), month.billing_ends_at);
    assert_eq!((month.ends_at - month.starts_at).num_days(), 31);
    let before = live(&mut c, a).await;
    let left_before: i64 = before
        .iter()
        .map(|(s, e)| (*e - (*s).max(Utc::now())).num_seconds())
        .sum();

    // The paid month is refunded: it ends, the gift moves up to now and keeps its 31 days.
    let (who, sub) = subscriptions::end_polar_order(&mut c, "order_test_r1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(who, a);
    assert_eq!(sub.as_deref(), Some("sub_test_r"));
    let after = live(&mut c, a).await;
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(
        (after[0].0 - Utc::now()).num_seconds().abs() < 5,
        "{after:?}"
    );
    assert_eq!(after[0].1 - after[0].0, gifted.ends_at - gifted.starts_at);
    // Nothing was extended: what is left is what was left, less the refunded month.
    let left_after = (after[0].1 - Utc::now()).num_seconds();
    assert!(
        left_after <= left_before - 29 * 86_400,
        "{left_after} {left_before}"
    );
    assert!(subscriptions::has_period(&mut c, a).await.unwrap());

    // The same refund again (a webhook delivered twice): nothing more moves.
    assert!(
        subscriptions::end_polar_order(&mut c, "order_test_r1")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(live(&mut c, a).await, after);
    assert!(
        subscriptions::end_polar_order(&mut c, "order_test_none")
            .await
            .unwrap()
            .is_none()
    );

    // A refund with nothing after it: the period ends, nothing else changes.
    let b = account(&mut c, "9982").await;
    let only = subscriptions::grant_polar_order(
        &mut c,
        b,
        "order_test_r2",
        "sub_test_r2",
        None,
        None,
        Plan::Monthly,
    )
    .await
    .unwrap()
    .unwrap();
    // An earlier, ended period stays where it was.
    sqlx::query(
        "INSERT INTO account_subscriptions (id, account_id, plan, source, starts_at, ends_at)
         VALUES ($1, $2, 'subscriber', 'staff', now() - interval '90 days', now() - interval '60 days')",
    )
    .bind(new_id())
    .bind(b)
    .execute(&mut *c)
    .await
    .unwrap();
    let earlier = live(&mut c, b).await[0];
    subscriptions::end_polar_order(&mut c, "order_test_r2")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(live(&mut c, b).await, vec![earlier]);
    let ended = subscriptions::of_account(&mut c, b)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == only.id)
        .unwrap();
    assert!(ended.revoked_at.is_some());
    assert_eq!(
        (ended.starts_at, ended.ends_at),
        (only.starts_at, only.ends_at)
    );
    assert!(!subscriptions::has_period(&mut c, b).await.unwrap());
    drop(c);
    db.close().await;
}
