# 0087. The user graph: user, userByConnection and me { user }

A client that wanted to show one account sent a query per area: `accountProfile`, `accountCosmetics`, `subscriptionAge`, `accountActivityPage`, `accountRoles`, `myCosmetics(accountId)`, `accountByConnection` and more, each taking the account ID again. The owner asked for the 7TV shape (owner, 2026/12/22): get the user one of three ways, then select any field about it.

## Decision

- Root queries `user(id: String!): User` (Snowflake or ULID, like every account input, ADR 0027) and `userByConnection(platform: Platform!, id: String!): User` (the lookup of ADR 0084, `catalog::account_by_connection`). Both are null when `accountProfile` would be: unknown, deleted, or blocked now.
- `me: Me` is unchanged and gains `Me.user: User!`. `Me` is the API's wrapper (`gql::user::MeView`) over the shared `Me` (whose GraphQL name `MeFields` never reaches the schema), so every `Me` field stays as it was. `me`, `unlinkIdentity` and `setDisplayPlatform` return it.
- One `User` object (`apps/api/src/gql/user.rs`). Every field calls the function the old query calls, with the account's ID; nothing re-implements SQL or a permission check. `FIELD_QUERIES` names the query behind each field; a unit test keeps it equal to the schema's `User` fields.
- IDs: `id` and every `…Id` field go through the GraphQL Snowflake translation (`is_id_key`), and nested objects keep their own ID names, so answers carry Snowflakes.

## Fields and who may read them

Each field's rule is its old query's. A refused field is null with that query's error (`signed_out`, `forbidden`) at its path; the rest of the user answers, so private fields are nullable.

| Field | Rule | Old query |
|---|---|---|
| `id`, `createdAt`, `displayName`, `avatar`, `avatarCustom`, `avatarPlatform`, `account`, `roles` (public only), `roleColor`, `activeSets`, `editors` (who only), `collectionPublic` | public | `accountProfile` |
| `connections` | public; Discord's ID, and the one asked by `userByConnection` (ADR 0084) | `accountByConnection`, `GET /v1/users/{platform}/{id}` |
| `sets` (`twitchSetId`, `kickSetId`, `personalSetId`) | public; the personal set only when anyone may open it | `GET /v1/users/{platform}/{id}` |
| `badge`, `paint`, `badgeId`, `paintId`, `nameColor` | public | `accountCosmetics` |
| `subscription` | public (hidden accounts never reach `User`) | `subscriptionAge` |
| `activity(before, limit, filter)` | public, the newest 100 lines; the whole feed and time filters for the account and `users.view` | `accountActivity`, `accountActivityPage` |
| `listedSets(preview)`, `eventSets` | public | `accountSets`, `accountEventSets` |
| `emotes(query, sort, page, perPage, after)` | public: approved, listed | `searchEmotes(owner:)` |
| `channels` | public | `channel` per channel (`myChannels` for one's own) |
| `karma`, `karmaHistory(first)`, `cosmeticCollection` | public | `accountKarma`, `accountKarmaHistory`, `cosmeticCollection` |
| `collection` | public when shown; always to the account | `accountCollection` |
| `cosmetics` | the account, an editor with `PROFILE`, `cosmetics.grant` | `myCosmetics(accountId)` |
| `editorGrants` | the account, an editor with `EDITORS`, `editors.manage_any`, `accounts.view_private` | `accountEditors(accountId)` |
| `allRoles` | the account, `roles.manage`, `users.view` | `accountRoles` |
| `permissions` | the account, `roles.manage`, `roles.assign`, `users.view` | `accountPermissions` |
| `allEmotes(page, perPage, after)` | the account, an editor with `EMOTE_MANAGE` on every set, staff | `accountEmotes` |
| `billing` | the account, an editor with `BILLING_SUBSCRIPTION` or `BILLING_PAYMENT` | `mySubscription(accountId)` |
| `uploadQuota` | the account, or an account one may upload for | `uploadQuota(ownerId)` |
| `admin`, `status`, `restrictions`, `staffNotes`, `sessions`, `subscriptions`, `subscriptionBilling`, `subscriptionPayments`, `subscriptionGifts`, `allCosmetics`, `entitlements`, `avatarReview`, `reports`, `instantApproval` | staff, each with its query's permission | `adminAccount`, `accountStatus`, `accountRestrictions`, `staffNotes`, `accountSessions`, `accountSubscriptions`, `accountSubscriptionBilling`, `accountSubscriptionPayments`, `accountSubscriptionGifts`, `accountAllCosmetics`, `entitlementGraph`, `accountAvatar`, `accountReports`, `accountInstantApproval` |

App sessions (ADR 0021, 0083) run only the queries in `APP_QUERIES`. `user` and `userByConnection` are added there, and the `AppScopes` extension checks each `User` field against the query in `FIELD_QUERIES`, so an app reaches nothing through the graph that its root queries keep closed (no staff reads, no `subscriptionAge`). A developer API key reads signed out, so private fields answer `signed_out`.

## Cost and batching

- One `DataLoader` per schema (`UserLoaders`, async-graphql's `dataloader` feature, which brings the `lru` crate) loads what every `User` is built from: the profile (`catalog::account_profile`, 4 at a time), the identities (`accounts::identities_many`, one query per batch) and the shown cosmetics (`cosmetics::account_cosmetics`, one call per batch of up to 100). It holds no cache: the values are public and the same for every caller, so batching loads from the same moment, also across requests, is safe, and nothing outlives the batch. `user` aliased many times, `userByConnection` and `me { user }` in one request share these reads.
- Fields read per account carry weights like their old queries: `activity` and `listedSets` 100, `emotes` and `allEmotes` 50, `eventSets`, `channels` and `karmaHistory` 10, the rest 1 to 5; `user`, `userByConnection` and `Me.user` 10 each. The schema's limits are unchanged (`limit_complexity(1_000)`, `limit_depth(12)`, 50 root fields). `sec_gql_cost` checks that one user with every field (and every field of what those return, two levels down) costs 885 and passes, and that six aliased users with the heavy fields are refused.
- The heavy reads keep their rate limit (`heavy_read`: `activity`, `listedSets`, `eventSets`).

## Deprecations

Deprecated where a `User` field fully replaces the query, for every caller (the replaced queries also answer nothing for hidden accounts, so the graph's null loses nothing):

`accountProfile`, `accountByConnection`, `account`, `accountActivity`, `accountActivityPage`, `accountSets`, `accountEventSets`.

They carry `@deprecated(reason: "Use user / userByConnection / me { user }")`, keep working, and are listed in `/v1/meta` as `per_account_queries` (since 2026-12-22, sunset 2027-12-22). A request that uses one gets the `Deprecation`, `Sunset` and `Link` headers, and GraphQL answers now list every deprecation the request noted in `extensions.deprecations` (before, only `ulid_id_input`).

Not deprecated, because the graph doesn't fully replace them: `subscriptionAge`, `accountKarma`, `cosmeticCollection` and `accountCollection` (they answer the account itself or staff, or everyone, for blocked or deleted accounts, which `user` never returns); `accountRoles`, `accountEditors`, `myCosmetics`, `accountEmotes` and the staff queries (staff read hidden accounts with them); `accountCosmetics` (a batch of 100 IDs in one call); `myCosmetics` and the other `my…` queries without an ID.

## Consequences

- A client gets a whole profile page in one request, and new per-account data lands as a `User` field instead of a root query.
- The site keeps its queries for now; moving its profile page to `user` is a later change.
- A deleted or blocked account signed in (which normally can't be) gets `not_found` on `me { user }`.
