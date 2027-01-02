// What /developers shows. The docs are for people who build on cyex.tv: reading emotes, sets,
// channels and cosmetics, and acting as a signed-in user. Staff tools, payments and the calls only
// our own website makes are left out. This is about clear docs, not security: every one of those
// calls checks who asks in the API itself.
//
// It is a list of what is shown, so a new call stays out of the docs until someone adds it here
// (public.test.ts says when one is neither here nor in LEFT_OUT).
import { PERMISSION_GROUPS } from '$lib/admin/permissions';

const words = (s: string) => new Set(s.trim().split(/\s+/));

export const PUBLIC_GQL: Record<'query' | 'mutation' | 'subscription', Set<string>> = {
  query: words(`
    me user userByConnection searchAccounts myConsoleToken mySessions myApiKeys myIssuedTokens myApps
    channel channels channelByLogin channelActivatableSets channelEditableSets channelEditAccess channelSetSchedules
    myChannels myEditableChannels editorOf editorSets editorChannels channelWebhooks webhookDeliveries
    set sets setChanges setEmotes setCapacityRange setNameClashes setHistory setThemes setThemeSlots setEditors
    mySets globalSet personalSet personalSets chatterEmoteSets
    emote emotes searchEmotes quickSearch emoteTrending emoteActivity emoteActivityPage activityTopActors emoteLifecycle
    emoteChannels emoteChannelUses emoteModifiers emoteSeasonal emotesWithSameFile myEmotes hiddenEmotes hiddenCreators
    event seasons seasonalPermit nameRules emoteSlotSettings
    importSources importPreview importJob
    cosmetics cosmeticCounts cosmeticCount userCosmetics deckBadges userDeckBadges myDeckCosmetics mySubscriberProgress
    myKarma myKarmaHistory myNotifications myNotificationPrefs unreadNotificationCount
    myAvatars myOfflineScreens limits uploadQuota meta activeAnnouncement
  `),
  mutation: words(`
    updateChannelSettings setActiveSet addSetSchedule removeSetSchedule
    createSetTheme updateSetTheme deleteSetTheme switchSetTheme pickSetThemeVersion restoreSetSnapshot
    createSet cloneSet updateSet deleteSet addSetEmote updateSetEmote removeSetEmote addSetEditor removeSetEditor
    addAccountEditor updateAccountEditor removeAccountEditor
    selectCosmetics pickDeckBadge setCollectionPublic setDisplayPlatform
    updateEmote requestEmoteListing deleteEmote suggestSeasonalVersion startImport claimEvent
    reportEmote reportPicture reportOfflineScreen reportSeasonalLink reportBug
    hideEmote unhideEmote hideCreator unhideCreator
    setNotificationPrefs markNotificationsRead
    setAvatar setAvatarAnimated deleteAvatar setOfflineScreen setOfflineScreenPlatforms deleteOfflineScreen
    createConsoleToken revokeSession createApiKey revokeApiKey revealIssuedToken revokeIssuedToken
    createApp updateApp deleteApp createWebhook updateWebhook deleteWebhook rotateWebhookSecret testWebhook
  `),
  subscription: words('events'),
};

/** REST operations left out: payment webhooks, staff uploads, and what only our website calls. */
export const PRIVATE_REST = words(`
  polar_webhook stripe_webhook
  upload_cosmetic_image create_upload finalize_upload
  visit ready consent get_client device_approve device_lookup
`);

/**
 * GraphQL calls left out that don't name a staff permission as the one they need: payments, staff
 * calls that say it in other words, and what only our website calls. Kept so a new call is noticed.
 */
export const LEFT_OUT = words(`
  shopItems shopLayout shopItem shopStatus myOrders order cartGiftCheck mySubscription myReceivedGifts mySentGifts
  myCampaignOffers myEventGiftProgress claimCampaignOffer dismissCampaignOffer redeemCode
  startCheckout startCartCheckout startSubscriptionCheckout startGiftCheckout cancelSubscription resumeSubscription
  changeSubscriptionPlan keepSubscriptionPlan moveSubscription subscriptionPortal
  events eventHolders globalSets plannerTasks permissions reviewQueueFacets accountsByLogin standingSettings standingSettingsDefaults
  savePlannerTask deletePlannerTask deleteEmoteNote deleteStaffNote reviewApprovals placeRestriction liftRestriction
  createEvent updateEvent deleteEvent grantEventSet grantEventSetList revokeEventSet revokeEventEverything
  createGlobalSet setActiveGlobalSet scheduleGlobalSet cancelGlobalSetSchedule setRoleLocked
  removeAccountAvatar restrictAvatarUploads liftAvatarRestriction
  removeAccountOfflineScreen restrictOfflineScreenUploads liftOfflineScreenRestriction
  badgeSiteNames activePopups signInPlatforms pendingDeletion dismissImportPrompt
  unlinkIdentity signOutEverywhere revokeOtherSessions exportMyData deleteAccount restoreAccount
  myFavoriteEmotes changeFavoriteEmotes
  publicRestriction myRestrictions myStaffMessages closeStaffMessage
`);

/** What apps may ask for and what everyone has is documented; every other permission is a staff one. */
const APP_SCOPES = words('emotes.upload sets.emotes channels.active_set editors.read cosmetics.select');
export const STAFF_PERMISSIONS = PERMISSION_GROUPS.flatMap((g) => g.items.map((i) => i.key)).filter((k) => !APP_SCOPES.has(k));
const staffName = new RegExp(`\\b(${STAFF_PERMISSIONS.map((k) => k.replace('.', '\\.')).join('|')})\\b`);

/** Whether a text speaks of a staff permission or something only staff see. */
export const speaksOfStaff = (text: string | null | undefined) => staffName.test(text ?? '') || /^(Staff only|Only for holders of)/.test(text ?? '');

/** Members of public types left out besides the staff ones: billing, and what only staff tools use. */
export const PRIVATE_MEMBERS = words(`
  User.billing EditorPermission.BILLING_PAYMENT EditorPermission.BILLING_SUBSCRIPTION
  Me.importPromptSeen Report.sameFile BugReport.assignee
  Role.locked Role.editable Role.movable Role.lockable Role.assignable
  SeasonalLink.needsSecond SeasonalLink.nearIdentical SeasonalLink.firstReviewer SeasonalLink.firstReviewedAt
  SeasonalLink.secondReviewer SeasonalLink.decidedBy SeasonalLink.openReports
`);

/** The same for the REST schemas. */
export const PRIVATE_PROPERTIES = words('Emote.deleted');

/** Error codes left out of the table: only calls that aren't documented answer them. */
export const PRIVATE_CODES = words(`
  owner_protected owner_only bad_country bad_note bad_address own_address staff_address bad_batch confirm_mismatch
  nothing_to_restore bad_sha256 bad_approvals personal_too_wide already_taken_down not_pending bad_emote too_many_reasons
  bad_logins bad_slug slug_taken bad_role bad_events bad_event_state event_has_holders
  merge_into_self merge_target_unavailable already_merged not_deleted restore_window_passed transfer_staff_only
  transfer_requests_retired same_owner expired recipient_not_found bad_studio_history bad_color bad_angle bad_stops
  bad_shadows bad_tooltip bad_image bad_kind direct_upload_off original_missing bad_badge bad_cosmetics
  checkout_unavailable shop_paused checkout_failed checkout_busy payment_provider_error bad_payload bad_item
  item_unavailable sold_out too_many_unpaid cart_empty cart_too_large cart_duplicate cart_mixed_currency already_owned
  bad_price bad_polar_product_id subscription_unavailable plan_unavailable checkout_open subscription_canceling
  subscription_past_due renews_soon subscription_trial move_unavailable move_too_late gift_unavailable self_gift
  gift_limit_reached too_many_open_gifts no_gift no_subscription bad_currency bad_order bad_layout layout_changed
  bad_stock order_not_ready not_refundable already_refunded refund_in_progress refund_failed refund_unclear
  refund_unavailable bad_code already_redeemed own_code code_disabled code_expired code_used_up code_held bad_count
  bad_prefix bad_uses code_not_started code_limit_reached already_subscribed code_taken bad_custom_code bad_length
  reveal_unavailable bad_max_uses bad_account_limit bad_days bad_skip_checkout trial_unavailable trial_used
  trial_too_long subscription_limit_reached bad_window bad_hash bad_months months_taken cosmetic_in_reward bad_goal
  goal_taken cosmetic_in_goal reward_launched reward_run_busy bad_end_time reward_ended bad_replaces codes_active
  bad_auto_renew campaign_in_use campaign_ended campaign_claimed bad_repeat campaign_not_eligible bad_title bad_body
  bad_rule rule_in_use bad_permissions bad_name_scripts bad_emote_slot_settings bad_standing_settings
  unknown_permission role_name_taken built_in_role role_locked implicit_role role_in_use avif_backfill_running
  bad_position bad_limit unknown_limit bad_label bad_details bad_link ended picture_gone bad_report_action not_open
  invalid_assignee bad_season season_key_taken own_limit own_link second_moderator_needed version_not_listed
  version_file_changed link_not_pending link_not_reported family_conflict family_full too_many_api_tokens own_app
  bad_recipients bad_types bad_favorites favorites_full too_many_keys
`);

/**
 * Staff asides inside texts that are public: [what it says, what the docs say]. Any white space
 * matches any other. public.test.ts fails when one no longer matches anything.
 */
export const CUTS: [string, string][] = [
  [" Staff with channels.manage_any get the channel owner's only.", ''],
  [' (ADR 0103), or 1.000.000 with `sets.edit_any`. Null', ' (ADR 0103). Null'],
  [' `includeDeleted: true` lets deleted emotes in too (by the same filters, each with `deleted` set), for staff with `emotes.view_deleted` only (`forbidden` for anyone else); default false.', ''],
  [' `includeDeleted: true` lets deleted emotes in too (each with `deleted` set), for staff with `emotes.view_deleted` only (`forbidden` for anyone else); default false.', ''],
  ["it is the emote's owner, or to readers with `audit.view` or `emotes.review`. Page", "it is the emote's owner. Page"],
  ['live and ended ones for everyone, drafts for staff with `events.manage` or `events.grant`.', 'live and ended ones.'],
  ['For its owner, its editors and `sets.edit_any`.', 'For its owner and its editors.'],
  ['covering the set, set editors, `sets.edit_any`)', 'covering the set, set editors)'],
  [' Public; `updatedBy` only for callers with `slots.view` or `slots.manage`.', ' Public.'],
  [' Public; `updatedBy` only for callers with `names.settings`.', ' Public.'],
  [' `includeRetired: true` adds retired ones, for staff with `seasons.manage` or `seasonal.review` (`forbidden` for anyone else).', ''],
  ["`addSetSchedule`); staff with `channels.manage_any` may pick the active set among the owner's channel sets only, and the owner is told. For the others the active set", '`addSetSchedule`). The active set'],
  [' Staff with `sets.personal` make further ones with it (`isExtra`), for themselves or with `ownerId` for an account below their role: at most 10 per account (`limit_reached`).', ''],
  ['the copy is public (`UNLISTED` and `PRIVATE` need `sets.edit_any`).', 'the copy is public.'],
  [' (`capacity_over_limit` above it), up to 1.000.000 with `sets.edit_any` or `sets.capacity` (on other people\'s sets, unless you are the owner), and never', ' (`capacity_over_limit` above it), and never'],
  [' Every set is public: `visibility` other than what it is needs `sets.edit_any` (`bad_visibility`), and a set staff hide leaves the channels that show it. Staff change the sets of accounts below their highest role only (`not_below_you`).', ' Every set is public: `visibility` can\'t be changed (`bad_visibility`).'],
  [' (`forbidden`): staff with `sets.edit_any` set an override, or `resetCapacity` it away; both are audited as `set.capacity_changed`.', ' (`forbidden`).'],
  ["Make someone an editor of your account, of an account you edit with `EDITORS` (ADR 0014), or of anyone's with `editors.manage_any` (audited with `via`; every permission but the billing ones).", 'Make someone an editor of your account, or of an account you edit with `EDITORS` (ADR 0014).'],
  ['The owner, an editor with `EDITORS`, or `editors.manage_any`.', 'The owner, or an editor with `EDITORS`.'],
  ['an editor with `EDITORS`, `editors.manage_any`, or the editor themselves', 'an editor with `EDITORS`, or the editor themselves'],
  ['for an account you edit with `PROFILE`, or any account for staff with `cosmetics.grant`.', 'for an account you edit with `PROFILE`.'],
  ['on every set (audited), or `emotes.edit_any` for emotes of accounts below your highest role.', 'on every set (audited).'],
  ["Delete your emote, an emote of an account you edit with `EMOTE_MANAGE`, or anyone's with `emotes.delete_any`, if its owner is below your highest role (audited; the owner is told).", 'Delete your emote, or an emote of an account you edit with `EMOTE_MANAGE`.'],
  ['and (for the account itself and staff with `users.view`) time.', 'and (for the account itself) time.'],
  ['Names of private emotes only for the account itself and staff with `users.karma`.', 'Names of private emotes only for the account itself.'],
  ['the account itself, an account editor with `PROFILE`, or staff with `cosmetics.grant`.', 'the account itself, or an account editor with `PROFILE`.'],
  ['the account itself, an editor with `EDITORS`, or staff with `editors.manage_any` or `accounts.view_private`.', 'the account itself, or an editor with `EDITORS`.'],
  ['Every role it holds, public or not: the account itself, or staff with `roles.manage` or `users.view`.', 'Every role it holds, public or not: the account itself.'],
  ['the role that decided it: the account itself, or staff with `roles.manage`, `roles.assign` or `users.view`.', 'the role that decided it: the account itself.'],
  ['the account itself, its editor with `EMOTE_MANAGE` on every set, or staff with `users.view` or an emote moderation permission.', 'the account itself, or its editor with `EMOTE_MANAGE` on every set.'],
  ["shown when it was the emote's owner, or to readers with `audit.view` or `emotes.review`. Null otherwise (staff stay unnamed to the public).", "shown when it was the emote's owner. Null otherwise."],
  ["The most without a staff permission: the owner's", "The most: the owner's"],
  [' there `setCapacityRange` is null without `sets.edit_any`.', ' there `setCapacityRange` is null.'],
  [' `UNLISTED` (and changing an unlisted emote) is for staff with `emotes.flags` or `emotes.edit_any`: a moderator takes an emote off the listings, not its owner.', ' Only a moderator takes an emote off the listings (`UNLISTED`).'],
  ['; up to 1.000.000 with `sets.edit_any`. On a personal set this is the staff override and needs `sets.edit_any` (`forbidden` otherwise); audited. `setCapacityRange`', '. Not for a personal set (`forbidden`). `setCapacityRange`'],
  ['A bug report, as staff with `bugs.view` or `bugs.manage` see it.', 'A bug report.'],
  [' Staff with `slots.manage` change them.', ''],
  ['A link, as moderators with `seasonal.review` see it.', 'A link.'],
  [', except to itself and to staff with `billing.view`, `subscriptions.manage` or `shop.orders`.', ', except to itself.'],
  ['Staff gave it to the account (`grantEventSet`).', 'Staff gave it to the account.'],
  ['Staff gave it with a list of logins or IDs (`grantEventSetList`).', 'Staff gave it with a list of logins or IDs.'],
  [' (`activityTopActors`, `auditTopPeople`, `orderTopBuyers`, `reviewTopUploaders`, `entitlementTopHolders`)', ' (`activityTopActors`)'],
  ['(by default 100; `standingSettings`)', '(by default 100)'],
  ['(by default -50; `standingSettings`)', '(by default -50)'],
  ['(`cosmetics`, `allRoles`, `billing`, …)', '(`cosmetics`, `allRoles`, …)'],
  ['(each `true` or `false`, default `false`), and `visibility` (`public` or `private`; with `private` too, they must agree; `unlisted` is for staff with `emotes.flags`, `bad_visibility` for anyone else);', '(each `true` or `false`, default `false`), and `visibility` (`public` or `private`; with `private` too, they must agree);'],
  ['`bad_visibility` (`unlisted` without `emotes.flags`)', '`bad_visibility`'],
  ['; for pictures `bad_kind` (kind is badge or paint).', '.'],
  ['`forbidden` (no `EMOTE_UPLOAD` there, or no `cosmetics.manage` for a picture)', '`forbidden` (no `EMOTE_UPLOAD` there)'],
  [' answers `not_found`, except to itself and to staff who see billing.', ' answers `not_found`, except to itself.'],
  [' `unlisted` is for staff with `emotes.flags` (`bad_visibility` for anyone else).', ''],
  ['Making a set private, or unlisting an emote without the emotes.flags permission.', 'Making a set private, or an emote unlisted.'],
  [' A moderator with `avatars.remove` can lift the block (`liftPictureBlock`).', ''],
  [' (`standingSettings`, ADR 0070).', '.'],
  [' match the `POST /v1/cosmetics/images` response (`UploadResult`).', ' are in the answer.'],
  [' while a stop placed with `restrictAvatarUploads` runs (403).', ' while that stop runs (403).'],
  [' while a stop placed with `restrictOfflineScreenUploads` runs (403).', ' while that stop runs (403).'],
  ['(`suggestSeasonalVersion`, `updateSeasonalLink`, the', '(`suggestSeasonalVersion`, the'],
  [', or `updateBugReport` and `bugReports` with values that contradict each other or name nothing (400).', ' (400).'],
  ['Attempting to change restrictions on your own account or perform a self-targeted action', 'Trying a self-targeted action'],
];

const cuts = CUTS.map(
  ([from, to]) => [new RegExp(from.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/\s+/g, '\\s+'), 'g'), to] as const,
);
/** A text as the docs say it: without the staff asides in it. */
export const publicText = (text: string) => cuts.reduce((t, [from, to]) => t.replace(from, () => to), text);
