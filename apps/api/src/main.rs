use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

use cyex_tv_api::state::AppState;
use cyex_tv_api::{check_gate, check_process};
use cyex_tv_auth::{Auth, AuthConfig};
use cyex_tv_shared::config::Config;
use cyex_tv_shared::{logging, shutdown};

/// The fewest threads that answer requests.
const MIN_THREADS: usize = 4;
/// How long in-flight requests get to finish after SIGTERM.
const SHUTDOWN_DEADLINE: std::time::Duration = std::time::Duration::from_secs(20);

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == check_process::COMMAND) {
        // Before any thread or runtime exists: it confines this process.
        return check_process::run(args);
    }
    // The container has one CPU, and tokio would take one thread for it: a request that computes
    // for a while would then hold up every other, the health check too.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let served = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads.max(MIN_THREADS))
        .enable_all()
        .build()
        .map_err(Into::into)
        .and_then(|runtime| runtime.block_on(serve()));
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err:?}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = Config::from_env(SocketAddr::from(([0, 0, 0, 0], 8080)))?;
    logging::init(&cfg.log_filter, cfg.log_format);
    if cfg!(target_os = "linux") {
        // Pictures are checked in processes of their own (ADR 0103).
        let checker = check_process::Checker::new(std::env::current_exe()?);
        check_gate::use_checker(checker.clone());
        cyex_tv_sandbox::protect_this_process();
        tokio::spawn(async move { checker.try_out().await });
    }
    let auth_cfg = AuthConfig::from_source(|name| std::env::var(name).ok())?;
    for (platform, configured) in [
        ("twitch", auth_cfg.twitch.is_some()),
        ("kick", auth_cfg.kick.is_some()),
        ("discord", auth_cfg.discord.is_some()),
    ] {
        if !configured {
            tracing::warn!(
                platform,
                "no OAuth client configured; its sign-in answers 503"
            );
        }
    }
    let public_url = auth_cfg.public_url.to_string();
    let auth = Arc::new(Auth::new(auth_cfg)?);

    let db = cyex_tv_db::connect(&cfg).await?;

    let trust_cloudflare = matches!(
        std::env::var("CYEX_TV_TRUST_CLOUDFLARE").as_deref(),
        Ok("true" | "1")
    );
    // Every limit can be set from the environment (`CYEX_TV_LIMIT_*`, see `.env.example`).
    let rates = cyex_tv_api::limits::Rates::from_env(|name| std::env::var(name).ok())?;
    // The media limits and size ladder too; the worker reads the same variables.
    cyex_tv_media::config::MediaConfig::init_from_env()?;
    let mut state = AppState::new(db.clone(), auth)
        .with_limits(cyex_tv_api::limits::Limits::new(rates, trust_cloudflare));
    // Chat-client reads shared for a few seconds per instance (`read_cache`); 0 turns it off.
    let read_cache_ms = match std::env::var("CYEX_TV_READ_CACHE_MS") {
        Ok(raw) => raw
            .trim()
            .parse::<u64>()
            .map_err(|_| "CYEX_TV_READ_CACHE_MS must be a whole number of milliseconds")?,
        Err(_) => cyex_tv_api::read_cache::DEFAULT_TTL.as_millis() as u64,
    };
    state = state.with_read_cache(std::time::Duration::from_millis(read_cache_ms));
    // A search's total and the header search may be a little old (`short_cache`); 0 turns one off.
    let millis = |name: &str, default: std::time::Duration| match std::env::var(name) {
        Ok(raw) => raw
            .trim()
            .parse::<u64>()
            .map(std::time::Duration::from_millis)
            .map_err(|_| format!("{name} must be a whole number of milliseconds")),
        Err(_) => Ok(default),
    };
    state = state.with_search_caches(
        millis(
            "CYEX_TV_SEARCH_TOTAL_CACHE_MS",
            cyex_tv_api::short_cache::DEFAULT_TOTAL_TTL,
        )?,
        millis(
            "CYEX_TV_QUICK_SEARCH_CACHE_MS",
            cyex_tv_api::short_cache::DEFAULT_QUICK_TTL,
        )?,
    );
    // A changed set's public reads are purged from Cloudflare, out of band (`cdn_purge`).
    match cyex_tv_api::cdn_purge::CdnPurgeConfig::from_env(
        |name| std::env::var(name).ok(),
        &public_url,
    ) {
        Some(purge) => state = state.with_cdn_purge(purge)?,
        None => tracing::debug!(
            "no Cloudflare zone ID and purge token; changed sets are not purged from the CDN"
        ),
    }
    state = state.with_hot_caches(
        millis(
            "CYEX_TV_TRENDING_CACHE_MS",
            cyex_tv_api::short_cache::DEFAULT_TRENDING_TTL,
        )?,
        millis(
            "CYEX_TV_TOP_ACTORS_CACHE_MS",
            cyex_tv_api::short_cache::DEFAULT_TOP_ACTORS_TTL,
        )?,
    );
    // The statistics page (ADR 0072) is read by a few staff; a minute old is fine.
    state = state.with_stats_cache(cyex_tv_api::stats::TTL);
    if let Ok(cdn) = std::env::var("CYEX_TV_CDN_URL") {
        state = state.with_cdn_url(&cdn);
    }
    // Profile picture URLs in account summaries (ADR 0051) point here.
    cyex_tv_shared::avatars::set_cdn_base(&state.cdn_url);
    match cyex_tv_storage::S3Config::from_source(|name| std::env::var(name).ok())? {
        Some(s3) => state = state.with_store(cyex_tv_storage::Store::s3(s3)?),
        None => tracing::warn!("CYEX_TV_S3_ENDPOINT not set; uploads answer 503"),
    }
    // The name fonts (ADR 0094) go to the CDN once; later starts find them there.
    if let Some(store) = state.store.clone() {
        tokio::spawn(async move {
            for wait in [5, 30, 120, 600] {
                match cyex_tv_api::cosmetics::fonts::publish(&store).await {
                    Ok(()) => return,
                    Err(err) => tracing::warn!(%err, "could not store the name fonts yet"),
                }
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
            }
            tracing::error!("the name fonts are not on the CDN; restart the API to try again");
        });
    }
    // Offline screens (ADR 0093) have a bucket of their own. Any setting missing: off.
    match cyex_tv_api::offline_screens::config(|name| std::env::var(name).ok())? {
        Some((s3, url)) => {
            state = state.with_media(cyex_tv_api::offline_screens::Media::new(
                cyex_tv_storage::Store::s3(s3)?,
                &url,
            ));
        }
        None => tracing::info!("CYEX_TV_MEDIA_* not set; offline screens are off"),
    }
    let polar = cyex_tv_api::polar::PolarConfig::from_source(|name| std::env::var(name).ok())?;
    if polar.access_token.is_none() {
        tracing::warn!("CYEX_TV_POLAR_ACCESS_TOKEN not set; Polar checkout is unavailable");
    }
    if polar.webhook_secret.is_none() {
        tracing::warn!("CYEX_TV_POLAR_WEBHOOK_SECRET not set; the Polar webhook answers 503");
    }
    tracing::info!(env = polar.env.as_str(), "polar");
    state = state.with_polar(cyex_tv_api::polar::Polar::new(polar)?);
    let provider =
        cyex_tv_shared::config::PaymentProvider::from_source(|name| std::env::var(name).ok())?;
    tracing::info!(provider = provider.as_str(), "new checkouts go to");
    state = state.with_payment_provider(provider);
    let stripe = cyex_tv_api::stripe::StripeConfig::from_source(|name| std::env::var(name).ok())?;
    if provider == cyex_tv_shared::config::PaymentProvider::Stripe {
        // Selling without them would fail every checkout, or take money and give nothing.
        stripe.check_selling()?;
    }
    if stripe.secret_key.is_none() {
        tracing::info!("CYEX_TV_STRIPE_SECRET_KEY not set; Stripe checkout is unavailable");
    } else {
        tracing::info!(mode = stripe.mode(), "stripe");
        if stripe.webhook_secret.is_none() {
            tracing::warn!("CYEX_TV_STRIPE_WEBHOOK_SECRET not set; the Stripe webhook answers 503");
        }
    }
    state = state.with_stripe(cyex_tv_api::stripe::Stripe::new(stripe)?);
    // Generated redeem codes are sealed with this key so staff with codes.reveal can see them
    // again (ADR 0059). Unset: codes are made as before and can't be revealed.
    match cyex_tv_api::codes_key::CodesKey::from_source(|name| std::env::var(name).ok())? {
        Some(key) => state = state.with_codes_key(key),
        None => tracing::warn!(
            "CYEX_TV_CODES_KEY not set; new redeem codes are stored hash-only and can't be revealed"
        ),
    }
    // cyex deck cosmetics on cyex.tv (ADR 0064). Unset: the feature reports unavailable.
    match cyex_tv_api::deck::DeckConfig::from_source(|name| std::env::var(name).ok())? {
        Some(deck) => state = state.with_deck(cyex_tv_api::deck::DeckPartner::new(deck)?),
        None => tracing::info!("CYEX_PARTNER_SECRET not set; cyex deck cosmetics are unavailable"),
    }
    // cyex deck's public badges (ADR 0101), read again every few minutes.
    match cyex_tv_api::deck_badges::Reader::from_source(|name| std::env::var(name).ok())? {
        Some(reader) => {
            tokio::spawn(cyex_tv_api::deck_badges::run(
                reader,
                state.deck_badges.clone(),
            ));
        }
        None => tracing::info!("CYEX_DECK_BADGES_URL is off; cyex deck badges are unavailable"),
    }
    // Emote imports reach 7TV, BTTV and FFZ (ADR 0043).
    state = state.with_imports(cyex_tv_api::import::Imports::http()?);
    let metrics_bind = cyex_tv_shared::metrics::bind_from(|name| std::env::var(name).ok())?;
    // Every setting was read by now: a wrong one stops the start before the database changes, so
    // the api from before can still take over.
    cyex_tv_db::migrate(&db).await?;
    // Editors can't ask for a transfer any more (ADR 0014, amendment 2026/11/22): requests still
    // open from before are withdrawn and both sides told. Finds nothing once done; a failure is
    // logged and retried at the next start.
    match cyex_tv_api::transfers::withdraw_open(&state).await {
        Ok(0) => {}
        Ok(n) => tracing::info!(withdrawn = n, "open emote transfer requests withdrawn"),
        Err(err) => tracing::warn!(error = ?err, "couldn't withdraw open emote transfer requests"),
    }
    // The GraphQL `events` subscription reads the outbox through its own feeder.
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    let feeder = tokio::spawn(cyex_tv_hub::feeder::run(
        state.db.clone(),
        state.hub.clone(),
        async move {
            let _ = stop_rx.wait_for(|stopping| *stopping).await;
        },
    ));
    if let Some(addr) = metrics_bind {
        let scraped = state.clone();
        let extra: cyex_tv_shared::metrics::Extra = Arc::new(move || {
            let state = scraped.clone();
            Box::pin(async move { cyex_tv_api::scrape_gauges(&state).await })
        });
        tokio::spawn(cyex_tv_shared::metrics::serve(
            addr,
            state.metrics.clone(),
            Some(extra),
            shutdown::signal(),
        ));
    }
    // Developer API key usage (ADR 0033), counted in memory and written every minute.
    let usage = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            if let Err(err) = usage.key_usage.flush(&usage.db).await {
                tracing::warn!(error = %err, "writing api key usage failed");
            }
        }
    });
    // What developer apps did (ADR 0100), counted in memory and written every minute.
    let apps = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            if let Err(err) = apps.app_usage.flush(&apps.db).await {
                tracing::warn!(error = %err, "writing developer app usage failed");
            }
        }
    });
    // Counts for the statistics page (ADR 0072): answers, searches, refusals and open live
    // connections, kept in memory and written every minute.
    let load = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            let open = load.hub.stats().0;
            if let Err(err) = load.telemetry.flush(&load.db, open).await {
                tracing::warn!(error = %err, "writing statistics counts failed");
            }
        }
    });
    // A scheduled switch of the active global set (ADR 0045), written down within a minute.
    let globals = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            if let Err(err) = cyex_tv_api::global_sets::apply_due(&globals).await {
                tracing::warn!(error = %err.message, "applying a global set schedule failed");
            }
        }
    });
    // Channel set schedules (ADR 0065): due switches, applied within a minute.
    let schedules = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            if let Err(err) = cyex_tv_api::set_schedules::apply_due(&schedules).await {
                tracing::warn!(error = %err.message, "applying set schedules failed");
            }
            // Set themes follow their seasons' dates (ADR 0063).
            if let Err(err) = cyex_tv_api::catalog::themes::apply_due(&schedules).await {
                tracing::warn!(error = %err.message, "applying set themes failed");
            }
        }
    });
    // Refunds of sold out items that didn't get through with their payment, a minute late at most.
    let refunds = state.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            every.tick().await;
            if let Err(err) = cyex_tv_api::shop::refund_due(&refunds).await {
                tracing::warn!(error = %err.message, "sending due refunds failed");
            }
        }
    });
    let flush_at_exit = state.clone();
    let app = cyex_tv_api::app(state);
    let listener = tokio::net::TcpListener::bind(cfg.bind).await?;
    tracing::info!(addr = %cfg.bind, "api listening");
    // SIGTERM stops accepting and lets in-flight requests finish, for at most `SHUTDOWN_DEADLINE`.
    let (term_tx, term_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        shutdown::signal().await;
        let _ = term_tx.send(true);
    });
    let stopped = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|stopping| *stopping).await;
    };
    let serve = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(stopped(term_rx.clone()));
    match shutdown::within_deadline(
        std::future::IntoFuture::into_future(serve),
        stopped(term_rx),
        SHUTDOWN_DEADLINE,
    )
    .await
    {
        Some(result) => result?,
        None => tracing::warn!(
            deadline_secs = SHUTDOWN_DEADLINE.as_secs(),
            "requests still running at the shutdown deadline; stopping anyway"
        ),
    }
    let _ = stop_tx.send(true);
    if let Err(err) = flush_at_exit.key_usage.flush(&flush_at_exit.db).await {
        tracing::warn!(error = %err, "writing api key usage failed");
    }
    if let Err(err) = flush_at_exit.app_usage.flush(&flush_at_exit.db).await {
        tracing::warn!(error = %err, "writing developer app usage failed");
    }
    if let Err(err) = flush_at_exit
        .telemetry
        .flush(&flush_at_exit.db, flush_at_exit.hub.stats().0)
        .await
    {
        tracing::warn!(error = %err, "writing statistics counts failed");
    }
    feeder.await??;
    Ok(())
}
