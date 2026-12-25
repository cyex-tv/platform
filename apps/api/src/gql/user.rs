//! GraphQL: the user graph (ADR 0087). An account is reached one of three ways, `user(id)`,
//! `userByConnection(platform, id)` or `me { user }`, and every field about it is selected on
//! the one `User` object instead of a query per area.
//!
//! Each field calls the function its old query calls, so the data, the limits and who may read
//! it stay the same: a public field is public, a field its old query keeps to the account, its
//! editors or staff answers the same `signed_out` or `forbidden` error (the field is null then,
//! the rest of the user still answers). [`FIELD_QUERIES`] names the query behind each field; app
//! sessions (ADR 0021) are held to it.
//!
//! Batching: the profile every `User` is built from, its connections and the cosmetics it shows
//! load through one [`DataLoader`] per schema, so `user` aliased many times in one request (or
//! requests at the same moment) reads them in one round per kind. The other fields read per
//! account and carry a complexity weight like their old queries, under the same
//! `limit_complexity`.

use std::collections::HashMap;
use std::hash::Hash;

use async_graphql::dataloader::{DataLoader, Loader};
use async_graphql::{ComplexObject, Context, Object, Result, SimpleObject};
use cyex_tv_db::{accounts, ids};
use cyex_tv_shared::events::EarnedEventSet;
use cyex_tv_shared::model::{
    AccountCollection, AccountCosmetics, AccountEditor, AccountProfile, AccountReports,
    AccountSession, AccountStatus, AccountSubscription, AccountSummary, ActiveChannelSet,
    ActivityFilter, ActivityPage, AdminAccount, AdminAvatar, AllCosmetics, Badge, Channel,
    CosmeticCollection, CustomAvatar, EmotePage, EmoteSort, EntitlementGrant, InstantApprovalFlag,
    KarmaHistory, Me, OwnedCosmetics, Paint, PermissionDecision, Platform, PublicIdentity,
    PublicRole, Restriction, Role, SearchResults, SetSummary, StaffGift, StaffNote,
    SubscriptionAge, SubscriptionBilling, SubscriptionPayment, UploadQuota, UploaderKarma,
    UserSets,
};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use uuid::Uuid;

use super::{api_error, caller, caller_opt, heavy_read, internal, state};
use crate::state::AppState;
use crate::{
    abuse, activity, admin, avatars, catalog, cosmetics, editors, event_sets, karma, moderation,
    search, site, staff, subscription, subscription_age,
};

/// The query each `User` field stands for: its data and its rules come from there. App sessions
/// may read a field only when they may run that query (`cyex_tv_auth::app::APP_QUERIES`).
pub(super) const FIELD_QUERIES: &[(&str, &str)] = &[
    ("id", "accountProfile"),
    ("createdAt", "accountProfile"),
    ("displayName", "accountProfile"),
    ("avatar", "accountProfile"),
    ("avatarCustom", "accountProfile"),
    ("avatarPlatform", "accountProfile"),
    ("account", "accountProfile"),
    ("connections", "accountProfile"),
    ("roles", "accountProfile"),
    ("roleColor", "accountProfile"),
    ("activeSets", "accountProfile"),
    ("sets", "accountProfile"),
    ("editors", "accountProfile"),
    ("collectionPublic", "accountProfile"),
    ("badge", "accountCosmetics"),
    ("paint", "accountCosmetics"),
    ("badgeId", "accountCosmetics"),
    ("paintId", "accountCosmetics"),
    ("fontId", "accountCosmetics"),
    ("nameColor", "accountCosmetics"),
    ("subscription", "subscriptionAge"),
    ("activity", "accountActivityPage"),
    ("listedSets", "accountSets"),
    ("eventSets", "accountEventSets"),
    ("emotes", "searchEmotes"),
    ("channels", "channel"),
    ("karma", "accountKarma"),
    ("karmaHistory", "accountKarmaHistory"),
    ("cosmeticCollection", "cosmeticCollection"),
    ("collection", "accountCollection"),
    ("cosmetics", "myCosmetics"),
    ("editorGrants", "accountEditors"),
    ("allRoles", "accountRoles"),
    ("permissions", "accountPermissions"),
    ("allEmotes", "accountEmotes"),
    ("billing", "mySubscription"),
    ("uploadQuota", "uploadQuota"),
    ("admin", "adminAccount"),
    ("status", "accountStatus"),
    ("restrictions", "accountRestrictions"),
    ("staffNotes", "staffNotes"),
    ("sessions", "accountSessions"),
    ("subscriptions", "accountSubscriptions"),
    ("subscriptionBilling", "accountSubscriptionBilling"),
    ("subscriptionPayments", "accountSubscriptionPayments"),
    ("subscriptionGifts", "accountSubscriptionGifts"),
    ("allCosmetics", "accountAllCosmetics"),
    ("entitlements", "entitlementGraph"),
    ("avatarReview", "accountAvatar"),
    ("reports", "accountReports"),
    ("instantApproval", "accountInstantApproval"),
];

/// The query the `User` field `field` stands for; introspection fields stand for themselves.
/// `None` for a field missing from [`FIELD_QUERIES`], which an app session then can't read.
pub(super) fn query_of(field: &str) -> Option<&str> {
    if field.starts_with("__") {
        return Some(field);
    }
    FIELD_QUERIES
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, q)| *q)
}

/// The profile of an account, by row ID (`accountProfile`'s data and rule: none for an unknown,
/// deleted or blocked account).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProfileOf(pub Uuid);

/// The identities of an account, by row ID, in `identities` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IdentitiesOf(pub Uuid);

/// The badge, paint and name colour an account shows (`accountCosmetics`'s data); none when it
/// shows nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CosmeticsOf(pub Uuid);

/// Loads what every `User` is built from, many accounts at a time.
pub struct UserLoader {
    state: AppState,
}

/// Profiles read at the same time, at most: each takes a pooled connection.
const PROFILE_READS: usize = 4;

impl Loader<ProfileOf> for UserLoader {
    type Value = AccountProfile;
    type Error = async_graphql::Error;

    async fn load(
        &self,
        keys: &[ProfileOf],
    ) -> Result<HashMap<ProfileOf, AccountProfile>, async_graphql::Error> {
        // The profile is the one `accountProfile` builds, rules and all; it reads per account.
        stream::iter(keys.iter().copied())
            .map(|key| async move {
                catalog::account_profile(&self.state, &ids::to_text(key.0))
                    .await
                    .map(|profile| profile.map(|p| (key, p)))
            })
            .buffer_unordered(PROFILE_READS)
            .try_filter_map(|found| async move { Ok(found) })
            .try_collect()
            .await
            .map_err(api_error)
    }
}

impl Loader<IdentitiesOf> for UserLoader {
    type Value = Vec<accounts::Identity>;
    type Error = async_graphql::Error;

    async fn load(
        &self,
        keys: &[IdentitiesOf],
    ) -> Result<HashMap<IdentitiesOf, Vec<accounts::Identity>>, async_graphql::Error> {
        let wanted: Vec<Uuid> = keys.iter().map(|k| k.0).collect();
        let mut conn = self.state.db.acquire().await.map_err(internal)?;
        Ok(accounts::identities_many(&mut conn, &wanted)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|(account, found)| (IdentitiesOf(account), found))
            .collect())
    }
}

impl Loader<CosmeticsOf> for UserLoader {
    type Value = AccountCosmetics;
    type Error = async_graphql::Error;

    async fn load(
        &self,
        keys: &[CosmeticsOf],
    ) -> Result<HashMap<CosmeticsOf, AccountCosmetics>, async_graphql::Error> {
        let wanted: Vec<String> = keys.iter().map(|k| ids::to_text(k.0)).collect();
        Ok(cosmetics::account_cosmetics(&self.state, &wanted, true)
            .await
            .map_err(api_error)?
            .into_iter()
            .filter_map(|c| ids::from_text(&c.account_id).map(|id| (CosmeticsOf(id), c)))
            .collect())
    }
}

/// The schema's user loader (ADR 0087). Every value it loads is public and the same for every
/// caller, so one loader serves all requests; it batches the loads that come within a moment of
/// each other and keeps nothing after.
pub struct UserLoaders(DataLoader<UserLoader>);

impl UserLoaders {
    pub fn new(state: AppState) -> Self {
        // 100: the most `accountCosmetics` takes in one call.
        Self(DataLoader::new(UserLoader { state }, tokio::spawn).max_batch_size(100))
    }
}

/// One value through the schema's loader, or straight from [`UserLoader`] when the schema has
/// none (a test schema).
async fn load<K>(ctx: &Context<'_>, key: K) -> Result<Option<<UserLoader as Loader<K>>::Value>>
where
    K: Send + Sync + Hash + Eq + Clone + 'static,
    UserLoader: Loader<K, Error = async_graphql::Error>,
{
    match ctx.data_opt::<UserLoaders>() {
        Some(loaders) => loaders.0.load_one(key).await,
        None => {
            let loader = UserLoader {
                state: state(ctx).clone(),
            };
            Ok(loader.load(std::slice::from_ref(&key)).await?.remove(&key))
        }
    }
}

/// A cyex.tv account and everything about it, like 7TV's `User`. Reached by `user`,
/// `userByConnection` or `me { user }`; never a deleted or blocked account. Each field says who
/// may read it; one the caller may not read is null with its error, and the rest still answers.
pub struct User {
    id: Uuid,
    /// The connection it was found by (`userByConnection`), whose platform ID then shows.
    asked: Option<(Platform, String)>,
    profile: AccountProfile,
}

impl User {
    /// The account `id` as a `User`, or `None` when `accountProfile` would show none (unknown,
    /// deleted or blocked).
    pub(super) async fn load(
        ctx: &Context<'_>,
        id: Uuid,
        asked: Option<(Platform, String)>,
    ) -> Result<Option<User>> {
        Ok(load(ctx, ProfileOf(id))
            .await?
            .map(|profile| User { id, asked, profile }))
    }

    fn text_id(&self) -> String {
        ids::to_text(self.id)
    }

    async fn shown(&self, ctx: &Context<'_>) -> Result<Option<AccountCosmetics>> {
        load(ctx, CosmeticsOf(self.id)).await
    }
}

#[Object]
impl User {
    // Public, from the profile (`accountProfile`).

    /// The account's Snowflake ID (ADR 0027).
    async fn id(&self) -> String {
        self.text_id()
    }

    /// When the account was made (RFC 3339).
    async fn created_at(&self) -> &str {
        &self.profile.created_at
    }

    /// The name it goes by: that of the connection it shows (`setDisplayPlatform`).
    async fn display_name(&self) -> &str {
        &self.profile.account.display_name
    }

    /// The picture it shows (ADR 0051): its cyex.tv picture while it subscribes, else its
    /// connection's. As `AccountSummary.avatar`.
    async fn avatar(&self) -> Option<&str> {
        self.profile.account.avatar.as_deref()
    }

    /// Its cyex.tv picture's files, while it shows.
    async fn avatar_custom(&self) -> Option<&CustomAvatar> {
        self.profile.account.avatar_custom.as_ref()
    }

    /// The picture of the Twitch or Kick account it goes by, whatever `avatar` shows.
    async fn avatar_platform(&self) -> Option<&str> {
        self.profile.account.avatar_platform.as_deref()
    }

    /// The account as lists show it (`id`, `displayName`, pictures).
    async fn account(&self) -> &AccountSummary {
        &self.profile.account
    }

    /// Every linked platform: login and name. The platform user ID shows for Discord, and with
    /// `userByConnection` for the connection asked (listed first); a Twitch or Kick ID nobody
    /// asked for stays private (ADR 0084).
    #[graphql(complexity = 2)]
    async fn connections(&self, ctx: &Context<'_>) -> Result<Vec<PublicIdentity>> {
        let identities = load(ctx, IdentitiesOf(self.id)).await?.unwrap_or_default();
        Ok(catalog::public_connections(
            identities,
            self.asked.as_ref().map(|(p, id)| (*p, id.as_str())),
        ))
    }

    /// Roles marked public, most senior first. Every role, for the account itself and staff:
    /// `allRoles`.
    async fn roles(&self) -> &[PublicRole] {
        &self.profile.roles
    }

    /// The `#rrggbb` of the most senior public role that has a colour; null for none.
    async fn role_color(&self) -> Option<&str> {
        self.profile.role_color.as_deref()
    }

    /// Each channel's active set, for channels showing one ("Active emotes").
    async fn active_sets(&self) -> &[ActiveChannelSet] {
        &self.profile.active_sets
    }

    /// The set IDs a chat client needs: each channel's active set and the personal set, when
    /// anyone may open it (as `GET /v1/users/{platform}/{id}`).
    #[graphql(complexity = 2)]
    async fn sets(&self, ctx: &Context<'_>) -> Result<UserSets> {
        let mut conn = state(ctx).db.acquire().await.map_err(internal)?;
        let personal = catalog::personal_set_id(&mut conn, self.id)
            .await
            .map_err(api_error)?;
        Ok(catalog::user_sets(&self.profile, personal))
    }

    /// The account's editors, oldest first: who they are only. What each may do:
    /// `editorGrants`.
    async fn editors(&self) -> &[AccountSummary] {
        &self.profile.editors
    }

    /// The account shows the badges and paints it owns (`collection`).
    async fn collection_public(&self) -> bool {
        self.profile.collection_public
    }

    // Public, what it shows (`accountCosmetics`), batched.

    /// The badge it shows now; null for none.
    #[graphql(complexity = 2)]
    async fn badge(&self, ctx: &Context<'_>) -> Result<Option<Badge>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.badge))
    }

    /// The paint it shows now; null for none.
    #[graphql(complexity = 2)]
    async fn paint(&self, ctx: &Context<'_>) -> Result<Option<Paint>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.paint))
    }

    /// The ID of the badge it shows; null for none.
    #[graphql(complexity = 2)]
    async fn badge_id(&self, ctx: &Context<'_>) -> Result<Option<String>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.badge).map(|b| b.id))
    }

    /// The ID of the paint it shows; null for none.
    #[graphql(complexity = 2)]
    async fn paint_id(&self, ctx: &Context<'_>) -> Result<Option<String>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.paint).map(|p| p.id))
    }

    /// The font its name shows in, one of the catalog's `fonts` (ADR 0094); null for none.
    #[graphql(complexity = 2)]
    async fn font_id(&self, ctx: &Context<'_>) -> Result<Option<String>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.font_id))
    }

    /// The colour its name takes where no paint shows (as `accountCosmetics.nameColor`).
    #[graphql(complexity = 2)]
    async fn name_color(&self, ctx: &Context<'_>) -> Result<Option<String>> {
        Ok(self.shown(ctx).await?.and_then(|c| c.name_color))
    }

    // Public reads per account.

    /// Its sub age (`subscriptionAge`): subscribed now, since when, days in total, and who
    /// gifted the time running now.
    #[graphql(complexity = 5)]
    async fn subscription(&self, ctx: &Context<'_>) -> Result<Option<SubscriptionAge>> {
        subscription_age::subscription_age(state(ctx), caller_opt(ctx), &self.text_id())
            .await
            .map_err(api_error)
    }

    /// Its public activity, newest first, as `accountActivityPage`: `before` an entry ID,
    /// `limit` 1 to 100 (default 30), `filter` by groups, actor and (for the account itself and
    /// staff with `users.view`) time. Everyone else pages through the newest 100 lines. A heavy
    /// read (120 a minute, `rate_limited`).
    #[graphql(complexity = "100 + child_complexity")]
    async fn activity(
        &self,
        ctx: &Context<'_>,
        before: Option<String>,
        limit: Option<u32>,
        filter: Option<ActivityFilter>,
    ) -> Result<ActivityPage> {
        heavy_read(ctx)?;
        activity::account_activity_where(
            state(ctx),
            caller_opt(ctx),
            &self.text_id(),
            before.as_deref(),
            limit,
            filter.as_ref(),
        )
        .await
        .map_err(api_error)
    }

    /// Its `LISTED` sets as profile cards, oldest first, at most 50, as `accountSets`: `preview`
    /// newest emotes of each, 0 to 50 (default 12). A heavy read.
    #[graphql(complexity = "100 + child_complexity")]
    async fn listed_sets(
        &self,
        ctx: &Context<'_>,
        preview: Option<u32>,
    ) -> Result<Vec<SetSummary>> {
        heavy_read(ctx)?;
        catalog::account_sets(state(ctx), caller_opt(ctx), &self.text_id(), preview)
            .await
            .map_err(api_error)
    }

    /// The event sets it earned, newest first (`accountEventSets`). A heavy read.
    #[graphql(complexity = "10 + child_complexity")]
    async fn event_sets(&self, ctx: &Context<'_>) -> Result<Vec<EarnedEventSet>> {
        heavy_read(ctx)?;
        event_sets::account_event_sets(state(ctx), caller_opt(ctx), &self.text_id())
            .await
            .map_err(api_error)
    }

    /// Its approved, listed emotes, as `searchEmotes` with `owner` set to this account: `query`
    /// (empty for all), `sort`, `page` / `perPage` (1 to 100) or the cursor `after`.
    #[graphql(complexity = "50 + child_complexity")]
    async fn emotes(
        &self,
        ctx: &Context<'_>,
        #[graphql(default)] query: String,
        sort: Option<EmoteSort>,
        page: Option<u32>,
        per_page: Option<u32>,
        after: Option<String>,
    ) -> Result<SearchResults> {
        let owner = self.text_id();
        search::search(
            state(ctx),
            &search::Params {
                text: &query,
                animated: None,
                owner: Some(&owner),
                nsfw: false,
                flags: &[],
                tags: &[],
                exact: false,
                window: Default::default(),
                sort: sort.unwrap_or_default(),
                page,
                per_page,
                after: after.as_deref(),
                include_deleted: false,
            },
        )
        .await
        .map_err(api_error)
    }

    /// Its Twitch and Kick channels, as `channel` shows each.
    #[graphql(complexity = "10 + child_complexity")]
    async fn channels(&self, ctx: &Context<'_>) -> Result<Vec<Channel>> {
        catalog::account_channels(state(ctx), self.id)
            .await
            .map_err(api_error)
    }

    /// Its standing as an uploader (`accountKarma`, ADR 0041).
    #[graphql(complexity = 5)]
    async fn karma(&self, ctx: &Context<'_>) -> Result<UploaderKarma> {
        karma::of_account(state(ctx), &self.text_id())
            .await
            .map_err(api_error)
    }

    /// Its recent karma changes (`accountKarmaHistory`): `first` 1 to 200, default 50. Names of
    /// private emotes only for the account itself and staff with `users.karma`.
    #[graphql(complexity = "10 + child_complexity")]
    async fn karma_history(&self, ctx: &Context<'_>, first: Option<i32>) -> Result<KarmaHistory> {
        karma::account_history(state(ctx), caller_opt(ctx), &self.text_id(), first)
            .await
            .map_err(api_error)
    }

    /// Every badge and paint it owns, for its profile (`cosmeticCollection`).
    #[graphql(complexity = "5 + child_complexity")]
    async fn cosmetic_collection(&self, ctx: &Context<'_>) -> Result<CosmeticCollection> {
        cosmetics::collection(state(ctx), &self.text_id())
            .await
            .map_err(api_error)
    }

    /// The badges and paints it owns with since when and how (`accountCollection`). Null unless
    /// it shows its collection (`collectionPublic`); the account itself always sees its own.
    #[graphql(complexity = "5 + child_complexity")]
    async fn collection(&self, ctx: &Context<'_>) -> Result<Option<AccountCollection>> {
        site::collection(state(ctx), caller_opt(ctx), &self.text_id())
            .await
            .map_err(api_error)
    }

    // The account's own, its editors' and staff's (each its old query's rule).

    /// The cosmetics it owns and shows, with what is locked (`myCosmetics(accountId)`): the
    /// account itself, an account editor with `PROFILE`, or staff with `cosmetics.grant`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn cosmetics(&self, ctx: &Context<'_>) -> Result<Option<OwnedCosmetics>> {
        let caller = caller(ctx)?;
        cosmetics::my_cosmetics(state(ctx), caller, Some(&self.text_id()))
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its editors with what each may do (`accountEditors(accountId)`): the account itself, an
    /// editor with `EDITORS`, or staff with `editors.manage_any` or `accounts.view_private`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn editor_grants(&self, ctx: &Context<'_>) -> Result<Option<Vec<AccountEditor>>> {
        let caller = caller(ctx)?;
        editors::account_editors(state(ctx), caller, Some(&self.text_id()))
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Every role it holds, public or not (`accountRoles`): the account itself, or staff with
    /// `roles.manage` or `users.view`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn all_roles(&self, ctx: &Context<'_>) -> Result<Option<Vec<Role>>> {
        let caller = caller(ctx)?;
        admin::account_roles(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Every permission and the role that decided it (`accountPermissions`): the account
    /// itself, or staff with `roles.manage`, `roles.assign` or `users.view`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn permissions(&self, ctx: &Context<'_>) -> Result<Option<Vec<PermissionDecision>>> {
        let caller = caller(ctx)?;
        admin::account_permissions(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its emotes in every state, newest first (`accountEmotes`): the account itself, its editor
    /// with `EMOTE_MANAGE` on every set, or staff with `users.view` or an emote moderation
    /// permission. `perPage` 1 to 100 (default 50), cursor `after`.
    #[graphql(complexity = "50 + child_complexity")]
    async fn all_emotes(
        &self,
        ctx: &Context<'_>,
        page: Option<u32>,
        per_page: Option<u32>,
        after: Option<String>,
    ) -> Result<Option<EmotePage>> {
        let caller = caller(ctx)?;
        moderation::account_emotes(
            state(ctx),
            caller,
            &self.text_id(),
            page,
            per_page,
            after.as_deref(),
        )
        .await
        .map(Some)
        .map_err(api_error)
    }

    /// Its renewing subscription (`mySubscription(accountId)`): the account itself, or an
    /// account editor with `BILLING_SUBSCRIPTION` or `BILLING_PAYMENT`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn billing(&self, ctx: &Context<'_>) -> Result<Option<SubscriptionBilling>> {
        let caller = caller(ctx)?;
        subscription::billing(state(ctx), caller, Some(&self.text_id()))
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Where its uploads stand (`uploadQuota(ownerId)`): the account itself, or an account you
    /// may upload for.
    #[graphql(complexity = "5 + child_complexity")]
    async fn upload_quota(&self, ctx: &Context<'_>) -> Result<Option<UploadQuota>> {
        let caller = caller(ctx)?;
        crate::upload::quota(state(ctx), caller, Some(&self.text_id()))
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// The account as staff see it (`adminAccount`): `users.view` or `users.restrict`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn admin(&self, ctx: &Context<'_>) -> Result<Option<AdminAccount>> {
        let caller = caller(ctx)?;
        abuse::admin_account(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its restrictions and blocks now (`accountStatus`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn status(&self, ctx: &Context<'_>) -> Result<Option<AccountStatus>> {
        let caller = caller(ctx)?;
        abuse::status(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its restrictions, past ones too (`accountRestrictions`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn restrictions(&self, ctx: &Context<'_>) -> Result<Option<Vec<Restriction>>> {
        let caller = caller(ctx)?;
        abuse::restrictions(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Staff notes on it, newest first (`staffNotes`): `users.notes`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn staff_notes(&self, ctx: &Context<'_>) -> Result<Option<Vec<StaffNote>>> {
        let caller = caller(ctx)?;
        staff::notes(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Where it is signed in (`accountSessions`), by that query's rule. Never tokens.
    #[graphql(complexity = "5 + child_complexity")]
    async fn sessions(&self, ctx: &Context<'_>) -> Result<Option<Vec<AccountSession>>> {
        let caller = caller(ctx)?;
        staff::account_sessions(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its subscription periods (`accountSubscriptions`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn subscriptions(&self, ctx: &Context<'_>) -> Result<Option<Vec<AccountSubscription>>> {
        let caller = caller(ctx)?;
        staff::account_subscriptions(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its renewing subscription, read-only for staff (`accountSubscriptionBilling`):
    /// `billing.view`, `subscriptions.manage` or `shop.orders`.
    #[graphql(complexity = "5 + child_complexity")]
    async fn subscription_billing(&self, ctx: &Context<'_>) -> Result<Option<SubscriptionBilling>> {
        let caller = caller(ctx)?;
        staff::account_billing(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its subscription payments (`accountSubscriptionPayments`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn subscription_payments(
        &self,
        ctx: &Context<'_>,
    ) -> Result<Option<Vec<SubscriptionPayment>>> {
        let caller = caller(ctx)?;
        staff::account_subscription_payments(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Gifted subscriptions it got or gave (`accountSubscriptionGifts`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn subscription_gifts(&self, ctx: &Context<'_>) -> Result<Option<Vec<StaffGift>>> {
        let caller = caller(ctx)?;
        crate::subscription_gifts::account_gifts(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Every cosmetic and whether it holds each (`accountAllCosmetics`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn all_cosmetics(&self, ctx: &Context<'_>) -> Result<Option<AllCosmetics>> {
        let caller = caller(ctx)?;
        cosmetics::all_cosmetics(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Everything it was granted, by whom and when (`entitlementGraph`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn entitlements(&self, ctx: &Context<'_>) -> Result<Option<Vec<EntitlementGrant>>> {
        let caller = caller(ctx)?;
        staff::graph(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Its profile picture as staff review it (`accountAvatar`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn avatar_review(&self, ctx: &Context<'_>) -> Result<Option<AdminAvatar>> {
        let caller = caller(ctx)?;
        avatars::admin(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Reports by and about it (`accountReports`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn reports(&self, ctx: &Context<'_>) -> Result<Option<AccountReports>> {
        let caller = caller(ctx)?;
        abuse::account_reports(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }

    /// Whether its uploads skip review (`accountInstantApproval`), by that query's rule.
    #[graphql(complexity = "5 + child_complexity")]
    async fn instant_approval(&self, ctx: &Context<'_>) -> Result<Option<InstantApprovalFlag>> {
        let caller = caller(ctx)?;
        karma::instant_flag(state(ctx), caller, &self.text_id())
            .await
            .map(Some)
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct UserQuery;

#[Object]
impl UserQuery {
    /// An account by its Snowflake ID (or old ULID), with any of its fields, like 7TV's `user`:
    /// `{ user(id: "…") { displayName subscription { totalDays } } }`. Null when the account is
    /// unknown, deleted or blocked (the rules of `accountProfile`).
    #[graphql(complexity = "10 + child_complexity")]
    async fn user(&self, ctx: &Context<'_>, id: String) -> Result<Option<User>> {
        let Some(id) = ids::from_text(id.trim()) else {
            return Ok(None);
        };
        User::load(ctx, id, None).await
    }

    /// The account behind a Twitch, Kick or Discord user ID, as `user` (ADR 0084): null when no
    /// account has this connection, or it is deleted or blocked. `connections` shows the ID asked
    /// (first) and Discord's; other Twitch and Kick IDs stay private.
    #[graphql(complexity = "10 + child_complexity")]
    async fn user_by_connection(
        &self,
        ctx: &Context<'_>,
        platform: Platform,
        id: String,
    ) -> Result<Option<User>> {
        let Some(account) = catalog::account_by_connection(state(ctx), platform, &id)
            .await
            .map_err(api_error)?
        else {
            return Ok(None);
        };
        User::load(ctx, account, Some((platform, id.trim().to_owned()))).await
    }
}

/// The signed-in account.
#[derive(SimpleObject)]
#[graphql(name = "Me", complex)]
pub struct MeView {
    #[graphql(flatten)]
    pub me: Me,
    #[graphql(skip)]
    pub account: Uuid,
}

#[ComplexObject]
impl MeView {
    /// You, as `user` shows any account, with every field it has: `{ me { user { … } } }`.
    /// Fields kept to the account itself (`cosmetics`, `allRoles`, `billing`, …) answer for you.
    /// Null while the account can't be shown publicly (blocked or being deleted), so the rest of
    /// `me` still answers.
    #[graphql(complexity = "10 + child_complexity")]
    async fn user(&self, ctx: &Context<'_>) -> Result<Option<User>> {
        User::load(ctx, self.account, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fields of `type User` in the schema.
    fn user_fields() -> Vec<String> {
        let sdl = super::super::sdl();
        let start = sdl.find("\ntype User {").expect("type User") + 1;
        let body = &sdl[start..start + sdl[start..].find("\n}").expect("its end")];
        let mut in_doc = false;
        let mut fields = Vec::new();
        for line in body.lines().skip(1).map(str::trim) {
            if line.matches("\"\"\"").count() % 2 == 1 {
                in_doc = !in_doc;
                continue;
            }
            if in_doc || line.is_empty() || line.starts_with('"') {
                continue;
            }
            if let Some(name) = line.split(['(', ':']).next() {
                fields.push(name.to_owned());
            }
        }
        fields
    }

    #[test]
    fn every_user_field_names_the_query_it_stands_for() {
        let fields = user_fields();
        assert!(fields.len() >= 40, "{fields:?}");
        for field in &fields {
            assert!(
                query_of(field).is_some(),
                "{field} has no query in FIELD_QUERIES"
            );
        }
        for (field, _) in FIELD_QUERIES {
            assert!(
                fields.contains(&(*field).to_owned()),
                "{field} isn't a User field"
            );
        }
    }

    #[test]
    fn app_sessions_read_only_the_public_user_fields() {
        let open = |f: &str| query_of(f).is_some_and(|q| cyex_tv_auth::app::allows_query(&[], q));
        for public in [
            "displayName",
            "connections",
            "badge",
            "listedSets",
            "eventSets",
        ] {
            assert!(open(public), "{public}");
        }
        for closed in [
            "allRoles",
            "admin",
            "staffNotes",
            "sessions",
            "subscription",
        ] {
            assert!(!open(closed), "{closed}");
        }
        assert!(open("cosmetics"), "myCosmetics is open to apps");
        assert!(!open("noSuchField"));
    }
}
