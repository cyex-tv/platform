use serde_json::json;

use super::*;

const NOW: i64 = 1_798_000_000;

/// Built from parts, so no scanner takes it for a real secret.
fn secret() -> String {
    ["whsec", "test", "only"].join("_")
}

fn load(pairs: &[(&str, &str)]) -> Result<StripeConfig, ConfigError> {
    StripeConfig::from_source(|name| {
        pairs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| (*v).to_owned())
    })
}

#[test]
fn settings_are_optional_and_prices_are_checked() {
    let cfg = load(&[]).unwrap();
    assert!(cfg.managed_payments && cfg.secret_key.is_none());
    assert_eq!(cfg.mode(), "live");
    assert!(
        !load(&[("CYEX_TV_STRIPE_MANAGED_PAYMENTS", "false")])
            .unwrap()
            .managed_payments
    );
    assert!(load(&[("CYEX_TV_STRIPE_MANAGED_PAYMENTS", "maybe")]).is_err());
    // A product's ID instead of its price, and one price for two things.
    assert!(load(&[("CYEX_TV_STRIPE_MONTHLY_PRICE_ID", "prod_a")]).is_err());
    assert!(
        load(&[
            ("CYEX_TV_STRIPE_MONTHLY_PRICE_ID", "price_a"),
            ("CYEX_TV_STRIPE_GIFT_MONTH_PRICE_ID", "price_a"),
        ])
        .is_err()
    );
    let key = ["rk", "test", "abc"].join("_");
    let cfg = load(&[("CYEX_TV_STRIPE_SECRET_KEY", &key)]).unwrap();
    assert_eq!(cfg.mode(), "test");
    assert!(!format!("{cfg:?}").contains("abc"));
}

#[test]
fn selling_needs_the_key_and_the_webhook_secret() {
    let key = ["rk", "test", "abc"].join("_");
    let hook = secret();
    let check = |pairs: &[(&str, &str)]| load(pairs).unwrap().check_selling();
    let k = ("CYEX_TV_STRIPE_SECRET_KEY", key.as_str());
    let h = ("CYEX_TV_STRIPE_WEBHOOK_SECRET", hook.as_str());
    assert_eq!(check(&[k, h]), Ok(()));
    for (set, missing) in [(vec![], k.0), (vec![h], k.0), (vec![k], h.0)] {
        let message = check(&set).unwrap_err().to_string();
        assert!(message.contains(missing), "{message}");
        // Names only, never a value.
        assert!(!message.contains(&key) && !message.contains(&hook));
    }
    // Set to nothing is not set.
    assert!(check(&[k, (h.0, "  ")]).is_err());
}

fn params(sale: Sale<'_>, managed: bool) -> HashMap<String, String> {
    checkout_params(
        sale,
        managed,
        "acc",
        &[("cyex_tv_order_id", "o1")],
        "https://cyex.tv/shop?checkout={CHECKOUT_ID}",
        "https://cyex.tv/shop",
    )
    .unwrap()
    .into_iter()
    .collect()
}

#[test]
fn a_one_time_sale_is_priced_inline_with_tax_on_top() {
    let p = params(
        Sale::Inline {
            name: "Winter",
            amount_cents: 399,
            currency: "USD",
        },
        true,
    );
    assert_eq!(p["mode"], "payment");
    assert_eq!(p["managed_payments[enabled]"], "true");
    assert_eq!(p["line_items[0][price_data][unit_amount]"], "399");
    assert_eq!(p["line_items[0][price_data][currency]"], "usd");
    assert_eq!(p["line_items[0][price_data][tax_behavior]"], "exclusive");
    assert_eq!(
        p["success_url"],
        "https://cyex.tv/shop?checkout={CHECKOUT_SESSION_ID}"
    );
    assert_eq!(p["metadata[cyex_tv_order_id]"], "o1");
}

#[test]
fn a_trial_takes_a_payment_method_and_is_never_cut_short() {
    let sale = |trial| Sale::Subscription {
        price: "price_m",
        trial,
    };
    let p = params(sale(None), false);
    assert_eq!(p["mode"], "subscription");
    assert_eq!(p["managed_payments[enabled]"], "false");
    assert!(!p.contains_key("subscription_data[trial_period_days]"));
    let p = params(sale(Some(Trial::Days(30))), true);
    assert_eq!(p["subscription_data[trial_period_days]"], "30");
    assert_eq!(p["payment_method_collection"], "always");
    let p = params(sale(Some(Trial::Until(1_800_600_000))), true);
    assert_eq!(p["subscription_data[trial_end]"], "1800600000");
    assert_eq!(p["payment_method_collection"], "always");
    assert!(!p.contains_key("subscription_data[trial_period_days]"));
    assert!(checkout_params(sale(Some(Trial::Days(731))), true, "a", &[], "s", "c").is_err());
}

#[test]
fn a_checkout_runs_out_when_asked_within_stripes_limits() {
    let sent = |until| expires_param(until, NOW).1.parse::<i64>().unwrap() - NOW;
    assert_eq!(expires_param(NOW + 7200, NOW).0, "expires_at");
    assert_eq!(sent(NOW + 7200), 7200);
    for soon in [NOW - 60, NOW, NOW + 60, NOW + 31 * 60] {
        assert_eq!(sent(soon), 31 * 60);
    }
    for late in [NOW + 23 * 3600 + 50 * 60, NOW + 48 * 3600] {
        assert_eq!(sent(late), 23 * 3600 + 50 * 60);
    }
    // Only a checkout given a time says when it runs out.
    let sale = Sale::Subscription {
        price: "price_m",
        trial: Some(Trial::Days(30)),
    };
    assert!(!params(sale, true).contains_key("expires_at"));
}

/// The body sent has `expires_at` when a time is given, and none otherwise.
#[tokio::test]
async fn the_time_a_checkout_runs_out_is_sent_only_when_given() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_url = format!("http://{}", listener.local_addr().unwrap());
    let (bodies, mut seen) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = String::new();
            let mut buffer = [0u8; 4096];
            while !request.contains("\r\n\r\n") || !request.contains("quantity") {
                let read = socket.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break;
                }
                request.push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
            bodies.send(request).unwrap();
            let body = json!({ "id": "cs_1", "url": "https://checkout.stripe.com/c/pay/cs_1" })
                .to_string();
            let answer = format!(
                "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    let mut cfg = StripeConfig::from_source(|_| None).unwrap();
    cfg.secret_key = Some("key".to_owned());
    cfg.api_url = api_url;
    let stripe = Stripe::new(cfg).unwrap();
    let sale = Sale::Inline {
        name: "Gold",
        amount_cents: 499,
        currency: "usd",
    };
    let page = "https://cyex.tv/shop";
    let until = i64::try_from(std::time::UNIX_EPOCH.elapsed().unwrap().as_secs()).unwrap() + 7200;
    stripe
        .create_checkout_until(sale, "acc", &[], page, page, Some(until))
        .await
        .unwrap();
    assert!(
        seen.recv()
            .await
            .unwrap()
            .contains(&format!("expires_at={until}"))
    );
    stripe
        .create_checkout(sale, "acc", &[], page, page)
        .await
        .unwrap();
    assert!(!seen.recv().await.unwrap().contains("expires_at"));
}

#[test]
fn links_are_only_taken_on_stripes_hosts() {
    let good = "https://checkout.stripe.com/c/pay/cs_1#fid";
    assert_eq!(checkout_url(good).as_deref(), Some(good));
    for bad in [
        "http://checkout.stripe.com/c",
        "https://checkout.stripe.com.example.test/c",
        "https://user@checkout.stripe.com/c",
        "https://billing.stripe.com/c",
        "nonsense",
    ] {
        assert_eq!(checkout_url(bad), None, "{bad}");
    }
    assert!(portal_url("https://billing.stripe.com/p/session?secret=x").is_some());
    assert!(portal_url("https://checkout.stripe.com/p").is_none());
}

#[test]
fn signatures() {
    let body = br#"{"id":"evt_1"}"#;
    let good = sign(&secret(), NOW, body);
    let check =
        |header: Option<&str>, body: &[u8], now| verify_signature(&secret(), header, body, now);
    assert_eq!(check(Some(&good), body, NOW), Ok(()));
    assert_eq!(check(Some(&good), body, NOW + 299), Ok(()));
    assert_eq!(
        check(Some(&good), body, NOW + 301),
        Err(SignatureError::Stale)
    );
    assert_eq!(
        check(Some(&good), b"{}", NOW),
        Err(SignatureError::Mismatch)
    );
    assert_eq!(check(None, body, NOW), Err(SignatureError::Malformed));
    // While a secret is rolled there are two; v0 is never looked at.
    let v1 = good.split_once("v1=").unwrap().1;
    let rolled = format!("t={NOW},v1={},v1={v1}", "0".repeat(64));
    assert_eq!(check(Some(&rolled), body, NOW), Ok(()));
    let v0 = format!("t={NOW},v0={v1}");
    assert_eq!(check(Some(&v0), body, NOW), Err(SignatureError::Malformed));
    let many = format!("t={NOW}{}", format!(",v1={v1}").repeat(6));
    assert_eq!(
        check(Some(&many), body, NOW),
        Err(SignatureError::Malformed)
    );
    let edge = format!("t={},v1={v1}", i64::MIN);
    assert_eq!(check(Some(&edge), body, NOW), Err(SignatureError::Stale));
}

#[test]
fn an_invoice_names_its_payment_price_and_period() {
    let invoice = invoice_of(&json!({
        "id": "in_1", "billing_reason": "subscription_cycle", "amount_paid": 431, "currency": "usd",
        "parent": { "type": "subscription_details", "subscription_details": { "subscription": "sub_1" } },
        "lines": { "data": [
            { "period": { "start": 1, "end": 5 }, "pricing": { "price_details": { "price": "price_old" } } },
            { "period": { "start": 5, "end": 9 }, "pricing": { "price_details": { "price": "price_new" } } },
        ] },
        "payments": { "data": [
            { "status": "canceled", "payment": { "type": "payment_intent", "payment_intent": "pi_0" } },
            { "status": "paid", "payment": { "type": "payment_intent", "payment_intent": "pi_1" } },
        ] },
    }))
    .unwrap();
    assert_eq!(invoice.subscription.as_deref(), Some("sub_1"));
    assert_eq!(invoice.payment_intent.as_deref(), Some("pi_1"));
    assert_eq!(invoice.price.as_deref(), Some("price_new"));
    assert_eq!(
        (invoice.period_start, invoice.period_end),
        (Some(5), Some(9))
    );
}

#[test]
fn an_invoice_paid_from_a_balance_has_its_total() {
    let settled = |status: &str, paid: i64, total: Value| {
        let invoice =
            json!({ "id": "in_1", "status": status, "amount_paid": paid, "total": total });
        invoice_of(&invoice).unwrap().settled
    };
    assert_eq!(settled("paid", 0, json!(431)), 431);
    assert_eq!(settled("paid", 200, json!(431)), 200);
    assert_eq!(settled("open", 0, json!(431)), 0);
    // A free start, or a customer in credit.
    assert_eq!(settled("paid", 0, json!(0)), 0);
    assert_eq!(settled("paid", 0, json!(-50)), 0);
    assert_eq!(settled("paid", 431, Value::Null), 431);
}

#[test]
fn a_price_has_to_renew_as_its_setting_says() {
    let cfg = load(&[
        ("CYEX_TV_STRIPE_MONTHLY_PRICE_ID", "price_m"),
        ("CYEX_TV_STRIPE_YEARLY_PRICE_ID", "price_y"),
        ("CYEX_TV_STRIPE_GIFT_YEAR_PRICE_ID", "price_g"),
    ])
    .unwrap();
    let every = |n: &str, count: i64| json!({ "type": "recurring", "recurring": { "interval": n, "interval_count": count } });
    let once = json!({ "type": "one_time", "recurring": null });
    assert!(renews_as(&every("month", 1), cfg.renews("price_m")));
    assert!(!renews_as(&every("year", 1), cfg.renews("price_m")));
    assert!(!renews_as(&every("month", 3), cfg.renews("price_m")));
    assert!(!renews_as(&once, cfg.renews("price_y")));
    assert!(renews_as(&once, cfg.renews("price_g")));
    assert!(!renews_as(&every("month", 1), cfg.renews("price_g")));
}

#[test]
fn a_subscription_that_ends_at_a_date_counts_as_canceling() {
    let sub = |at_end: bool, at: Option<i64>| {
        subscription_of(&json!({
            "id": "sub_1", "customer": { "id": "cus_1" }, "status": "active",
            "cancel_at_period_end": at_end, "cancel_at": at, "schedule": null,
            "items": { "data": [{ "price": { "id": "price_m" }, "current_period_end": 9 }] },
        }))
        .unwrap()
    };
    let plain = sub(false, None);
    assert_eq!(plain.customer.as_deref(), Some("cus_1"));
    assert_eq!(plain.price.as_deref(), Some("price_m"));
    assert!(!plain.canceling);
    // What a schedule switches it to next.
    let schedule = json!({ "phases": [
        { "start_date": 1, "end_date": 9, "items": [{ "price": "price_m" }] },
        { "start_date": 9, "items": [{ "price": "price_y" }] },
    ] });
    assert_eq!(
        next_price(&schedule, &plain),
        Some(("price_y".to_owned(), 9))
    );
    let mut switched = plain.clone();
    switched.period_end = Some(99);
    assert_eq!(next_price(&schedule, &switched), None);
    assert!(sub(true, Some(9)).canceling && !sub(true, Some(9)).cancel_at_only);
    assert!(sub(false, Some(9)).canceling && sub(false, Some(9)).cancel_at_only);
}

#[test]
fn the_page_wears_the_sites_colours() {
    let look: HashMap<_, _> = branding("https://cyex.tv/shop?checkout={CHECKOUT_ID}")
        .into_iter()
        .collect();
    assert_eq!(look["branding_settings[background_color]"], "#08090c");
    assert_eq!(look["branding_settings[button_color]"], "#145aff");
    assert_eq!(
        look["branding_settings[icon][url]"],
        "https://cyex.tv/apple-touch-icon.png"
    );
    let local = branding("http://localhost:5173/shop");
    assert!(local.iter().all(|(key, _)| !key.contains("[icon]")));
}

/// Stripe refusing the look still sells, without it; any other refusal isn't tried twice.
#[tokio::test]
async fn a_refused_look_never_stops_a_sale() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    for (refused, tries, sold) in [
        ("branding_settings[icon][url]", 2, true),
        ("mode", 1, false),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api_url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = asked.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut request = String::new();
                let mut buffer = [0u8; 4096];
                while !request.contains("quantity") || !request.contains("mode") {
                    let read = socket.read(&mut buffer).await.unwrap();
                    if read == 0 {
                        break;
                    }
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
                let (status, body) = if request.contains("branding_settings") || !sold {
                    let error =
                        json!({ "error": { "type": "invalid_request_error", "param": refused } });
                    ("400 Bad Request", error)
                } else {
                    let url = "https://checkout.stripe.com/c/pay/cs_1";
                    ("200 OK", json!({ "id": "cs_1", "url": url }))
                };
                let body = body.to_string();
                let answer = format!(
                    "HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let mut cfg = StripeConfig::from_source(|_| None).unwrap();
        cfg.secret_key = Some("key".to_owned());
        cfg.api_url = api_url;
        let made = Stripe::new(cfg)
            .unwrap()
            .create_checkout(
                Sale::Inline {
                    name: "Gold",
                    amount_cents: 499,
                    currency: "usd",
                },
                "acc",
                &[],
                "https://cyex.tv/shop",
                "https://cyex.tv/shop",
            )
            .await;
        assert_eq!(made.is_ok(), sold, "{refused}");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), tries);
    }
}

/// A yearly price set as the monthly plan: no checkout is made with it. The right one sells.
#[tokio::test]
async fn a_price_that_renews_otherwise_is_not_sold() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    for (interval, sold) in [("year", false), ("month", true)] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api_url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = String::new();
                let mut buffer = [0u8; 4096];
                while !request.contains("\r\n\r\n")
                    || (request.starts_with("POST") && !request.contains("quantity"))
                {
                    let read = socket.read(&mut buffer).await.unwrap();
                    if read == 0 {
                        break;
                    }
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
                let body = if request.starts_with("GET /v1/prices/price_m") {
                    json!({ "type": "recurring", "active": true, "currency": "usd",
                        "unit_amount": 399, "recurring": { "interval": interval } })
                } else {
                    json!({ "id": "cs_1", "url": "https://checkout.stripe.com/c/pay/cs_1" })
                };
                let body = body.to_string();
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let mut cfg = load(&[("CYEX_TV_STRIPE_MONTHLY_PRICE_ID", "price_m")]).unwrap();
        cfg.secret_key = Some("key".to_owned());
        cfg.api_url = api_url;
        let stripe = Stripe::new(cfg).unwrap();
        let page = "https://cyex.tv/me/subscription";
        let sale = Sale::Subscription {
            price: "price_m",
            trial: None,
        };
        let made = stripe.create_checkout(sale, "acc", &[], page, page).await;
        assert_eq!(made.is_ok(), sold, "{interval}");
        assert_eq!(stripe.price("price_m").await.is_some(), sold);
    }
}

/// A local server that keeps the requests it got (first line and body) and answers each with what
/// `answer` says for its first line.
async fn server(
    answer: fn(&str) -> serde_json::Value,
) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = String::new();
            let mut buffer = [0u8; 4096];
            let body = loop {
                let read = socket.read(&mut buffer).await.unwrap();
                request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                let Some((head, body)) = request.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse()
                            .ok()
                    })
                    .unwrap_or(0);
                if read == 0 || body.len() >= length {
                    break body.to_owned();
                }
            };
            let first = request.lines().next().unwrap().replace(" HTTP/1.1", "");
            let text = answer(&first).to_string();
            seen.lock()
                .unwrap()
                .push(format!("{first} {body}").trim().to_owned());
            let answer = format!(
                "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{text}",
                text.len()
            );
            socket.write_all(answer.as_bytes()).await.unwrap();
        }
    });
    (url, asked)
}

/// A charge that is put off or comes back (ADR 0117): the free time's end, and nothing prorated. A
/// plan switch that waits is let go of first, and planned again with the free time in its first
/// phase: without it Stripe would end the free time and charge at once.
#[tokio::test]
async fn a_charge_moves_without_a_payment_now() {
    let (api_url, asked) = server(|line| match line {
        "POST /v1/subscription_schedules" => json!({
            "id": "sched_2", "phases": [{ "start_date": 5, "end_date": 2000 }],
        }),
        _ => json!({
            "id": "sub_1", "status": "trialing", "schedule": null,
            "items": { "data": [{ "price": { "id": "price_m" }, "current_period_end": 2000 }] },
        }),
    })
    .await;
    let mut cfg = StripeConfig::from_source(|_| None).unwrap();
    cfg.secret_key = Some("key".to_owned());
    cfg.api_url = api_url;
    let stripe = Stripe::new(cfg).unwrap();
    let mut now = stripe.subscription("sub_1").await.unwrap();
    stripe.charge_next_at(&now, 2000).await.unwrap();
    now.schedule = Some("sched_1".to_owned());
    stripe.charge_next_at(&now, 3000).await.unwrap();
    now.id = "../x".to_owned();
    now.schedule = None;
    assert!(stripe.charge_next_at(&now, 3000).await.is_err());
    stripe
        .schedule_price_change("sub_1", "price_y", true)
        .await
        .unwrap();
    let asked = asked.lock().unwrap().clone();
    assert_eq!(
        asked[..5],
        [
            "GET /v1/subscriptions/sub_1",
            "POST /v1/subscriptions/sub_1 trial_end=2000&proration_behavior=none",
            "POST /v1/subscription_schedules/sched_1/release",
            "POST /v1/subscriptions/sub_1 trial_end=3000&proration_behavior=none",
            "GET /v1/subscriptions/sub_1",
        ]
    );
    let switch = asked.last().unwrap();
    assert!(switch.starts_with("POST /v1/subscription_schedules/sched_2 "));
    for part in ["trial_end%5D=2000", "end_date%5D=2000", "=price_y"] {
        assert!(switch.contains(part), "{part}: {switch}");
    }
}
