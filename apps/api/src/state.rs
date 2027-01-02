use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use cyex_tv_auth::{Auth, Caller};
use cyex_tv_hub::Hub;

use crate::limits::Limits;
use crate::polar::Polar;
use crate::read_cache::ReadCache;
use crate::stripe::Stripe;
use cyex_tv_shared::config::PaymentProvider;
use cyex_tv_shared::error::ApiError;
use cyex_tv_shared::metrics::Registry;
use cyex_tv_storage::Store;
use sqlx::PgPool;

/// Where emote files are served, unless `CYEX_TV_CDN_URL` says otherwise.
pub const DEFAULT_CDN_URL: &str = "https://cdn.cyex.tv";

/// What every handler can reach.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub auth: Arc<Auth>,
    /// The CDN origin emote `host`s are built on, without a trailing slash.
    pub cdn_url: Arc<str>,
    /// Where uploads' originals go. `None`: uploads answer 503.
    pub store: Option<Store>,
    /// The media bucket of offline screens (ADR 0093). `None`: the feature is off.
    pub media: Option<crate::offline_screens::Media>,
    /// Live updates for GraphQL subscriptions. `main` runs its feeder.
    pub hub: Hub,
    pub limits: Arc<Limits>,
    /// Request counts and durations, served on `CYEX_TV_METRICS_BIND` when set.
    pub metrics: Registry,
    /// cyex.tv's Polar account for the shop (ADR 0049). `None`, or a key
    /// unset: its checkouts and refunds answer that they aren't available.
    pub polar: Option<Arc<Polar>>,
    /// cyex.tv's own Stripe account (ADR 0104).
    pub stripe: Option<Arc<Stripe>>,
    /// Where new checkouts go. Webhooks of both stay live, and refunds go where the order was paid.
    pub payment_provider: PaymentProvider,
    /// The public chat-client reads, shared for a few seconds (`read_cache`). Off unless
    /// `with_read_cache` turns it on; the api binary does, and keeps it current from `hub`.
    pub reads: Arc<ReadCache>,
    /// What chatters show, kept until it changes (`looks`, ADR 0111). Off and on with `reads`.
    pub looks: Arc<crate::looks::Looks>,
    /// The live site announcement, shared for as long as `reads` keeps entries (`site`).
    pub announcement: Arc<crate::site::AnnouncementCache>,
    /// The live upload standing settings (`standing`, ADR 0070), kept for `standing::TTL`.
    pub standing: Arc<crate::standing::RulesCache>,
    /// The scripts switched off for new emote names (`name_settings`, ADR 0071), kept for
    /// `name_settings::TTL`.
    pub names: Arc<crate::name_settings::NamesCache>,
    /// Requests per developer API key not yet written (ADR 0033, `developers::Usage::flush`).
    pub key_usage: Arc<crate::developers::Usage>,
    /// Developer API key lookups, found or not (`developers::KeyCache`).
    pub key_cache: Arc<crate::developers::KeyCache>,
    /// Emote imports from 7TV, BTTV and FFZ (ADR 0043): how the providers are reached. Offline
    /// unless `with_imports` says otherwise (`main` sets the real one).
    pub imports: Arc<crate::import::Imports>,
    /// The Snowflake and row ID pairs this instance has looked up (`public_ids::IdMap`).
    pub ids: Arc<crate::public_ids::IdMap>,
    /// How many emotes match a search, kept briefly (`search::search`). Off unless
    /// `with_search_caches` turns it on; the api binary does.
    pub search_totals: Arc<crate::short_cache::ShortCache<i64>>,
    /// Header searches, kept briefly (`search::quick`). Off like `search_totals`.
    pub quick_searches: Arc<crate::short_cache::ShortCache<cyex_tv_shared::model::QuickSearch>>,
    /// The trending top of each window (`search::trending`): emote IDs in order, with their net
    /// adds. Public data. Off unless `with_hot_caches` turns it on.
    pub trending_tops: Arc<crate::short_cache::ShortCache<Vec<(String, i64)>>>,
    /// Who shows most in a public activity feed (`top_people::activity_top_actors`), kept after
    /// the feed's own visibility checks. Public data. Off like `trending_tops`.
    pub top_actors: Arc<crate::short_cache::ShortCache<Vec<cyex_tv_shared::model::PersonCount>>>,
    /// The server key new generated redeem codes are sealed with, so staff with `codes.reveal`
    /// can see them again (ADR 0059). `None`: codes are made as before and can't be revealed.
    pub codes_key: Option<Arc<crate::codes_key::CodesKey>>,
    /// cyex-api's partner endpoints for cyex deck cosmetics (ADR 0064). `None` without
    /// `CYEX_PARTNER_SECRET`: the feature reports unavailable.
    pub deck: crate::deck::Deck,
    /// cyex deck's public badges, copied from cyex-api (ADR 0101). Empty until
    /// `deck_badges::run` has read them once.
    pub deck_badges: Arc<crate::deck_badges::DeckBadges>,
    /// The statistics page's answers (ADR 0072), off unless `with_stats_cache` turns them on,
    /// and the day's visitor salt.
    pub stats: Arc<crate::stats::Stats>,
    /// Answer times, searches and other counts for the statistics page, written about every
    /// minute (`telemetry`, ADR 0072).
    pub telemetry: Arc<crate::telemetry::Telemetry>,
    /// The accounts and addresses noted lately (`linked_accounts::admit`), so each is written at
    /// most every `linked_accounts::NOTE_EVERY`.
    pub seen: Arc<crate::short_cache::ShortCache<()>>,
    /// What `GET /health/ready` last found.
    pub ready: Arc<crate::routes::system::Ready>,
    /// What developer apps did, not yet written (ADR 0100, `app_usage::AppUsage::flush`).
    pub app_usage: Arc<crate::app_usage::AppUsage>,
}

impl AppState {
    pub fn new(db: PgPool, auth: Arc<Auth>) -> Self {
        Self {
            db,
            auth,
            cdn_url: DEFAULT_CDN_URL.into(),
            store: None,
            media: None,
            hub: Hub::new(),
            limits: Arc::new(Limits::default()),
            metrics: Registry::new(),
            polar: None,
            stripe: None,
            payment_provider: PaymentProvider::default(),
            reads: Arc::new(ReadCache::disabled()),
            looks: Arc::default(),
            announcement: Arc::default(),
            standing: Arc::default(),
            names: Arc::default(),
            key_usage: Arc::default(),
            key_cache: Arc::default(),
            imports: Arc::new(crate::import::Imports::offline()),
            ids: Arc::default(),
            search_totals: Arc::default(),
            quick_searches: Arc::default(),
            trending_tops: Arc::default(),
            top_actors: Arc::default(),
            codes_key: None,
            deck: None,
            deck_badges: Arc::default(),
            stats: Arc::default(),
            telemetry: Arc::default(),
            seen: Arc::new(crate::short_cache::ShortCache::bounded(
                crate::linked_accounts::NOTE_EVERY,
                50_000,
            )),
            ready: Arc::default(),
            app_usage: Arc::default(),
        }
    }

    /// Caches the public chat-client reads for `ttl` (zero: off), dropping entries as `hub`
    /// publishes events about them. `hub` must be fed (`main` runs its feeder).
    pub fn with_read_cache(mut self, ttl: std::time::Duration) -> Self {
        let cache = Arc::new(ReadCache::new(ttl));
        let tapped = cache.clone();
        let looks = Arc::new(crate::looks::Looks::new(if ttl.is_zero() {
            ttl
        } else {
            crate::looks::TTL
        }));
        let tapped_looks = looks.clone();
        let announcement = self.announcement.clone();
        let standing = self.standing.clone();
        let names = self.names.clone();
        self.hub
            .tap(Arc::new(move |event: &cyex_tv_db::outbox::Event| {
                tapped.on_event(event);
                tapped_looks.on_event(event);
                if event.event_type == cyex_tv_db::outbox::CACHE_FORGET {
                    let keys = cyex_tv_db::outbox::forget_keys(event);
                    if keys
                        .iter()
                        .any(|k| k == crate::read_cache::ANNOUNCEMENT_KEY)
                    {
                        announcement.clear();
                    }
                    if keys.iter().any(|k| k == crate::read_cache::STANDING_KEY) {
                        standing.clear();
                    }
                    if keys.iter().any(|k| k == crate::read_cache::NAMES_KEY) {
                        names.clear();
                    }
                }
            }));
        self.reads = cache;
        self.looks = looks;
        self
    }

    /// Purges a changed set's public reads from Cloudflare (`cdn_purge`), out of band. Needs a
    /// Tokio runtime; `hub` must be fed.
    pub fn with_cdn_purge(
        self,
        config: crate::cdn_purge::CdnPurgeConfig,
    ) -> Result<Self, reqwest::Error> {
        let state = self.clone();
        let resolve: crate::cdn_purge::Resolver = Arc::new(move |ids| {
            let state = state.clone();
            Box::pin(async move {
                crate::public_ids::publics(&state, &ids)
                    .await
                    .unwrap_or_default()
            })
        });
        crate::cdn_purge::CdnPurger::start(config, &self.hub, resolve)?;
        Ok(self)
    }

    /// Keeps a search's total for `totals` and a header search for `quick` (zero: off, each on
    /// its own). Both may then be that old: the page of a search is always read fresh.
    pub fn with_search_caches(
        mut self,
        totals: std::time::Duration,
        quick: std::time::Duration,
    ) -> Self {
        self.search_totals = Arc::new(crate::short_cache::ShortCache::new(totals));
        self.quick_searches = Arc::new(crate::short_cache::ShortCache::new(quick));
        self
    }

    /// Keeps a trending top for `trending` and a top-actors list for `actors` (zero: off, each
    /// on its own). Only answers that are the same for everyone are kept.
    pub fn with_hot_caches(
        mut self,
        trending: std::time::Duration,
        actors: std::time::Duration,
    ) -> Self {
        self.trending_tops = Arc::new(crate::short_cache::ShortCache::new(trending));
        self.top_actors = Arc::new(crate::short_cache::ShortCache::new(actors));
        self
    }

    /// Keeps the statistics page's answers for `ttl` (zero: off). Only callers whose
    /// permissions were checked read them.
    pub fn with_stats_cache(mut self, ttl: std::time::Duration) -> Self {
        self.stats = Arc::new(crate::stats::Stats::cached(ttl));
        self
    }

    /// Drops `keys` from this instance's caches now. Others drop them when their feeder hands
    /// over the `cache.forget` event the change published (`outbox::publish_cache_forget`).
    pub fn forget_cached(&self, keys: &[String]) {
        for key in keys {
            if key == crate::read_cache::ANNOUNCEMENT_KEY {
                self.announcement.clear();
            } else if key == crate::read_cache::STANDING_KEY {
                self.standing.clear();
            } else if key == crate::read_cache::NAMES_KEY {
                self.names.clear();
            } else {
                self.reads.forget(key);
            }
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = Arc::new(limits);
        self
    }

    pub fn with_store(mut self, store: Store) -> Self {
        self.store = Some(store);
        self
    }

    pub fn with_media(mut self, media: crate::offline_screens::Media) -> Self {
        self.media = Some(media);
        self
    }

    pub fn with_imports(mut self, imports: crate::import::Imports) -> Self {
        self.imports = Arc::new(imports);
        self
    }

    pub fn with_codes_key(mut self, key: crate::codes_key::CodesKey) -> Self {
        self.codes_key = Some(Arc::new(key));
        self
    }

    pub fn with_deck(mut self, deck: crate::deck::DeckPartner) -> Self {
        self.deck = Some(Arc::new(deck));
        self
    }

    pub fn with_polar(mut self, polar: Polar) -> Self {
        self.polar = Some(Arc::new(polar));
        self
    }

    pub fn with_stripe(mut self, stripe: Stripe) -> Self {
        self.stripe = Some(Arc::new(stripe));
        self
    }

    pub fn with_payment_provider(mut self, provider: PaymentProvider) -> Self {
        self.payment_provider = provider;
        self
    }

    pub fn with_cdn_url(mut self, url: &str) -> Self {
        self.cdn_url = url.trim_end_matches('/').into();
        // Profile picture URLs in account summaries (ADR 0051); the first one set stays.
        cyex_tv_shared::avatars::set_cdn_base(&self.cdn_url);
        self
    }
}

/// The signed-in caller, if any. Fails only when a cookie write comes from the wrong `Origin`
/// (`bad_origin`), the database can't be reached, or an app held to its scopes calls a route that
/// isn't for it (`insufficient_scope`, [`open_to_held_apps`]).
pub struct MaybeCaller(pub Option<Caller>);

/// The routes an app held to its scopes (`only_scopes`, ADR 0122) may call signed in: GraphQL,
/// where each field is checked, and signing itself out.
fn open_to_held_apps(path: &str) -> bool {
    matches!(path, "/v1/gql" | "/v1/auth/logout")
}

impl FromRequestParts<AppState> for MaybeCaller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let caller = state
            .auth
            .caller(&state.db, &parts.method, &parts.headers)
            .await
            .map_err(ApiError::from)?;
        if caller.as_ref().is_some_and(|c| c.only_scopes) && !open_to_held_apps(parts.uri.path()) {
            return Err(crate::errors::insufficient_scope());
        }
        let ip = parts.extensions.get::<crate::limits::ClientIp>();
        let caller = crate::linked_accounts::admit(state, caller, ip, &parts.headers).await?;
        state.app_usage.request(caller.as_ref());
        // What the account's roles allow, read at most every `limits::ACCOUNT_TTL`, so the
        // limits checked while the request runs never wait on the database.
        if let Some(c) = &caller {
            state.limits.load(&state.db, c.account_id).await;
        }
        Ok(MaybeCaller(caller))
    }
}
