//! The worker: turns uploads into emote files (`emote.transcode`), deletes taken-down files and
//! purges the CDN (`files.delete`), delivers channel webhooks (`webhook.deliver`), and runs the hourly clean-up.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use cyex_tv_shared::config::Config;
use cyex_tv_shared::{logging, shutdown};
use cyex_tv_storage::{S3Config, Store};
use cyex_tv_worker::{Ctx, Limits, make_process};

/// Which jobs this process runs (`CYEX_TV_WORKER_WEBHOOKS`). Webhook deliveries connect to
/// addresses customers choose, so they can run in a process of their own with its own network rules.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Webhooks {
    /// Everything, deliveries included.
    On,
    /// Everything but deliveries.
    Off,
    /// Deliveries only: needs the database and nothing else.
    Only,
}

fn webhooks_from_env() -> Result<Webhooks, String> {
    match std::env::var("CYEX_TV_WORKER_WEBHOOKS").as_deref() {
        Err(_) | Ok("" | "on") => Ok(Webhooks::On),
        Ok("off") => Ok(Webhooks::Off),
        Ok("only") => Ok(Webhooks::Only),
        Ok(other) => Err(format!(
            "CYEX_TV_WORKER_WEBHOOKS is on, off or only, not {other:?}"
        )),
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == make_process::COMMAND) {
        // Before any thread or runtime exists: it confines this process.
        return make_process::run(args);
    }
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error: {err:?}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    // The worker serves no HTTP; the bind address is unused.
    let mut cfg = Config::from_env(SocketAddr::from(([127, 0, 0, 1], 0)))?;
    // The hourly clean-up outlasts the api's 5 s statement timeout; the worker has its own.
    cfg.db_statement_timeout =
        cyex_tv_worker::worker_statement_timeout(|name| std::env::var(name).ok())?;
    logging::init(&cfg.log_filter, cfg.log_format);
    let webhooks = webhooks_from_env()?;
    if webhooks == Webhooks::Only {
        return deliver_webhooks(cyex_tv_db::connect(&cfg).await?).await;
    }
    // The media limits and size ladder (`CYEX_TV_LIMIT_*`); the api reads the same variables.
    cyex_tv_media::config::MediaConfig::init_from_env()?;
    if cfg!(target_os = "linux") {
        // Pictures are made in processes of their own (ADR 0103).
        let maker = make_process::Maker::new(std::env::current_exe()?);
        make_process::use_maker(maker.clone());
        cyex_tv_sandbox::protect_this_process();
        tokio::spawn(async move { maker.try_out().await });
    }

    let db = cyex_tv_db::connect(&cfg).await?;
    let store = match S3Config::from_source(|name| std::env::var(name).ok())? {
        Some(s3) => Some(Store::s3(s3)?),
        None => {
            tracing::warn!("CYEX_TV_S3_ENDPOINT not set; jobs that need storage will fail");
            None
        }
    };
    let registry = cyex_tv_shared::metrics::Registry::new();
    if let Some(addr) = cyex_tv_shared::metrics::bind_from(|name| std::env::var(name).ok())? {
        let db = db.clone();
        let extra: cyex_tv_shared::metrics::Extra = std::sync::Arc::new(move || {
            let db = db.clone();
            Box::pin(async move { cyex_tv_worker::queue_metrics(&db).await })
        });
        tokio::spawn(cyex_tv_shared::metrics::serve(
            addr,
            registry.clone(),
            Some(extra),
            shutdown::signal(),
        ));
    }
    let handlers = cyex_tv_worker::main_handlers().with_metrics(registry.clone());
    // Webhook deliveries in lanes of their own (ADR 0034).
    let webhook_handlers = cyex_tv_worker::webhook_handlers().with_metrics(registry.clone());
    let paint_handlers = cyex_tv_worker::paint_avif_handlers().with_metrics(registry);
    let purge = cyex_tv_worker::purge::Purge::from_env(|name| std::env::var(name).ok())?;
    if purge.is_none() {
        tracing::warn!("CYEX_TV_CLOUDFLARE_PURGE_TOKEN not set; takedowns won't purge the CDN");
    }
    // The same CYEX_TV_POLAR_* as the api: subscriptions are revoked with the access token
    // (`polar.subscription_revoke`).
    let polar_cfg = cyex_tv_polar::PolarConfig::from_source(|name| std::env::var(name).ok())?;
    let polar = if polar_cfg.access_token.is_some() {
        Some(std::sync::Arc::new(cyex_tv_polar::Polar::new(polar_cfg)?))
    } else {
        tracing::warn!("CYEX_TV_POLAR_ACCESS_TOKEN not set; Polar subscriptions aren't revoked");
        None
    };
    // The same CYEX_TV_STRIPE_* as the api, for the same job.
    let stripe_cfg = cyex_tv_stripe::StripeConfig::from_source(|name| std::env::var(name).ok())?;
    let stripe = if stripe_cfg.secret_key.is_some() {
        Some(std::sync::Arc::new(cyex_tv_stripe::Stripe::new(
            stripe_cfg,
        )?))
    } else {
        tracing::warn!("CYEX_TV_STRIPE_SECRET_KEY not set; Stripe subscriptions aren't ended");
        None
    };
    // The setting is read the same way as the api's and logged.
    let provider =
        cyex_tv_shared::config::PaymentProvider::from_source(|name| std::env::var(name).ok())?;
    tracing::info!(provider = provider.as_str(), "new checkouts go to");
    let discord_role =
        cyex_tv_worker::discord_role::DiscordRole::from_env(|name| std::env::var(name).ok())?;
    tracing::info!(kinds = ?handlers.kinds(), "worker started");
    let ctx = Ctx {
        db,
        store,
        purge,
        polar,
        stripe,
    };
    let (stop_lanes, lanes_stop) = tokio::sync::watch::channel(false);
    let webhook_lanes = match webhooks {
        Webhooks::Off => 0,
        _ => cyex_tv_worker::webhooks::LANES,
    };
    let mut lanes: Vec<_> = (0..webhook_lanes)
        .map(|_| {
            tokio::spawn(cyex_tv_worker::run_lane(
                ctx.clone(),
                webhook_handlers.clone(),
                Limits::default(),
                lanes_stop.clone(),
            ))
        })
        .collect();
    lanes.push(tokio::spawn(cyex_tv_worker::paint_avif::lane(
        ctx.clone(),
        paint_handlers,
        stop_lanes.subscribe(),
    )));
    match discord_role {
        Some(role) => lanes.push(tokio::spawn(cyex_tv_worker::discord_role::run(
            role,
            ctx.db.clone(),
            stop_lanes.subscribe(),
        ))),
        None => tracing::info!("CYEX_TV_DISCORD_BOT_TOKEN not set; no Discord subscriber role"),
    }
    cyex_tv_worker::run(
        ctx,
        handlers,
        Limits::default(),
        Duration::from_secs(3600),
        shutdown::signal(),
    )
    .await?;
    let _ = stop_lanes.send(true);
    for lane in lanes {
        let _ = lane.await;
    }
    Ok(())
}

/// Runs webhook deliveries only, until the process is told to stop.
async fn deliver_webhooks(db: sqlx::PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let registry = cyex_tv_shared::metrics::Registry::new();
    if let Some(addr) = cyex_tv_shared::metrics::bind_from(|name| std::env::var(name).ok())? {
        tokio::spawn(cyex_tv_shared::metrics::serve(
            addr,
            registry.clone(),
            None,
            shutdown::signal(),
        ));
    }
    let handlers = cyex_tv_worker::webhook_handlers().with_metrics(registry);
    tracing::info!(kinds = ?handlers.kinds(), "worker started");
    let ctx = Ctx {
        db,
        store: None,
        purge: None,
        polar: None,
        stripe: None,
    };
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let lanes: Vec<_> = (0..cyex_tv_worker::webhooks::LANES)
        .map(|_| {
            tokio::spawn(cyex_tv_worker::run_lane(
                ctx.clone(),
                handlers.clone(),
                Limits::default(),
                stopping.clone(),
            ))
        })
        .collect();
    shutdown::signal().await;
    let _ = stop.send(true);
    for lane in lanes {
        let _ = lane.await;
    }
    Ok(())
}
