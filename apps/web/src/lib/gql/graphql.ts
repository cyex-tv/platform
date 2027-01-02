/* eslint-disable */
import type { DocumentTypeDecoration } from '@graphql-typed-document-node/core';
/** Internal type. DO NOT USE DIRECTLY. */
type Exact<T extends { [key: string]: unknown }> = { [K in keyof T]: T[K] };
/** Internal type. DO NOT USE DIRECTLY. */
export type Incremental<T> = T | { [P in keyof T]?: P extends ' $fragmentName' | '__typename' ? T[P] : never };
/**
 * Narrows `activity` on `user`. Every field is optional; an empty filter is the whole feed
 * (without editor lines, as before filters existed).
 */
export type ActivityFilter = {
  /** Only lines by this account (the owner or one of its editors). */
  actorId?: string | null | undefined;
  /**
   * Only these groups. Editor lines (`EDITOR_ADDED`, `EDITOR_REMOVED`) show only when this
   * lists `EDITORS`.
   */
  groups?: Array<ActivityGroup> | null | undefined;
  /** Only lines at or after this time (RFC 3339). */
  since?: string | null | undefined;
  /** Only lines before this time (RFC 3339). */
  until?: string | null | undefined;
};

/** A group of activity lines, for filtering a feed. */
export type ActivityGroup =
  /** Badge and paint changes. */
  | 'COSMETICS'
  /** Account editors added and removed. */
  | 'EDITORS'
  /** Emotes added to, removed from or renamed in sets, and uploads that went public. */
  | 'EMOTES'
  /** Sets made or renamed, and active set changes. */
  | 'SETS';

/** What one line of an account's public activity feed says happened. */
export type ActivityKind =
  /** A channel's active set changed (`set` is the new one; `from_name`, `to_name`). */
  | 'ACTIVE_SET_CHANGED'
  /** The badge and/or paint shown changed (`badge`, `paint`). */
  | 'COSMETICS_SELECTED'
  /**
   * Someone became an account editor (`editor`). Never their permissions. Only listed when
   * the filter asks for `EDITORS`.
   */
  | 'EDITOR_ADDED'
  /**
   * An account editor was removed or left (`editor`). Only listed when the filter asks for
   * `EDITORS`.
   */
  | 'EDITOR_REMOVED'
  /** The emote was approved and listed. Only in an emote's own activity, not the account feed. */
  | 'EMOTE_UPLOADED'
  | 'SET_CREATED'
  | 'SET_EMOTE_ADDED'
  | 'SET_EMOTE_REMOVED'
  /** The emote's name in the set changed (`from_name`, `to_name`). */
  | 'SET_EMOTE_RENAMED'
  /** A set was renamed (`from_name`, `to_name`). */
  | 'SET_RENAMED';

/** Who to add as an editor: an account ID, or a Twitch or Kick login. */
export type AddAccountEditorInput = {
  /**
   * The editor's cyex.tv account ID. Or give `platform` and `login`. With all three they are only
   * added while that login is still theirs, else `not_found`.
   */
  accountId?: string | null | undefined;
  login?: string | null | undefined;
  /** The account to add editors to. Empty: your own. */
  ownerId?: string | null | undefined;
  /** At least one. */
  permissions: Array<EditorPermission>;
  platform?: Platform | null | undefined;
  /** Limit them to these sets of the account. Empty or missing: every set, new ones included. */
  setIds?: Array<string> | null | undefined;
};

export type AddSetEmoteInput = {
  /** With replaceEmoteId, keep the previous emote under this unused name instead. */
  keepAs?: string | null | undefined;
  /** Rename it in this set. Defaults to the emote's own name. */
  name?: string | null | undefined;
  /** Replace only this emote at the specified name, leaving its other names alone. */
  replaceEmoteId?: string | null | undefined;
  /** Ignored: zero-width is the emote's own flag. */
  zeroWidth?: boolean | null | undefined;
};

/** What `createAnnouncement` makes and `updateAnnouncement` replaces it with. */
export type AnnouncementInput = {
  /** A badge's ID. */
  badgeId?: string | null | undefined;
  /**
   * Up to 1000 characters, line breaks allowed; the pop-up's and inbox item's text (`text`
   * when empty).
   */
  details?: string | null | undefined;
  /** An approved emote's ID. */
  emoteId?: string | null | undefined;
  /** RFC 3339, in the future and after `startsAt`. */
  endsAt?: string | null | undefined;
  kind: AnnouncementKind;
  /** Up to 40 characters; only with `linkUrl`. */
  linkLabel?: string | null | undefined;
  /** `https://…` or a path on cyex.tv starting with `/`, up to 500 characters. */
  linkUrl?: string | null | undefined;
  /** RFC 3339. */
  startsAt?: string | null | undefined;
  /** 1 to 200 characters, one line. */
  text: string;
  /** 1 to 80 characters; required with `POPUP` or `INBOX`. */
  title?: string | null | undefined;
  /** Where it shows; empty or left out: `BANNER` only. `POPUP` and `INBOX` need a `title`. */
  types?: Array<AnnouncementType> | null | undefined;
};

/** What an announcement is about: its icon and tone under the header. */
export type AnnouncementKind =
  /** An event or a sale, often with an emote or a badge. */
  | 'CAMPAIGN'
  /** News, a tip. */
  | 'INFO'
  /** Downtime or something not working. */
  | 'MAINTENANCE';

/** Where an announcement shows (it may have more than one). */
export type AnnouncementType =
  /** The line under the header (what every announcement was before types). */
  | 'BANNER'
  /** An item in every signed-in account's notification list. */
  | 'INBOX'
  /** A window shown when the site is opened, once per visitor and text. */
  | 'POPUP';

/** A reviewer's answer to one of the two approvals. */
export type ApprovalDecision =
  | 'APPROVE'
  | 'DENY';

/** Where one of an emote's two approvals stands (ADR 0039): its public listing or its personal use. */
export type ApprovalState =
  | 'APPROVED'
  | 'DENIED'
  /** Waiting for a reviewer. Every upload starts here. */
  | 'PENDING';

/** What `reviewApprovals` decides (ADR 0039). Leave a part out to keep it as it is. */
export type ApprovalsInput = {
  /**
   * Default `true` (what the queues send): a part that is no longer pending is skipped, and an
   * emote with nothing pending left is listed in `failed` as `not_pending`. `false` changes a
   * decision already made (the edit dialog).
   */
  onlyPending?: boolean | null | undefined;
  /** Approve or deny personal use. Needs `emotes.review_personal`. */
  personalUse?: ApprovalDecision | null | undefined;
  /** Approve or deny the public listing. Needs `emotes.review`. */
  publicListing?: ApprovalDecision | null | undefined;
  /** Why, 1 to 500 characters; the owner sees it. Optional, also with a `DENY`. */
  reason?: string | null | undefined;
};

/** Which side of the audit log `auditTopPeople` counts. */
export type AuditPersonRole =
  /** Who made the changes. */
  | 'ACTOR'
  /** The accounts the changes were about (target kind `account`). */
  | 'TARGET';

/** Where a profile picture's files are. */
export type AvatarState =
  /** Its files couldn't be made (`error` says why). The picture shown before stays. */
  | 'FAILED'
  /** Uploaded; its files are being made (seconds). */
  | 'PROCESSING'
  | 'READY';

/** Where the renewing subscription stands. */
export type BillingState =
  /** Renews at the end of the paid time. */
  | 'ACTIVE'
  /** Cancelled: the paid time runs out and it doesn't renew. May be resumed until then. */
  | 'CANCELING'
  /** Over, or refunded. */
  | 'ENDED'
  /** Never subscribed through the shop. */
  | 'NONE'
  /** The last renewal failed; the payment provider is retrying. */
  | 'PAST_DUE';

/** Which bug reports to list. */
export type BugReportFilter = {
  /** "me" or an account ID; "none" for unassigned. */
  assignee?: string | null | undefined;
  priority?: BugReportPriority | null | undefined;
  /** Empty: OPEN and IN_PROGRESS. */
  statuses?: Array<BugReportStatus> | null | undefined;
};

/** A bug report to file. */
export type BugReportInput = {
  /** One line the site builds (browser, window size, theme, input), up to 300 characters. */
  client: string;
  /** What happened: up to 4.000 characters after trimming; may be empty. */
  details: string;
  /**
   * The site-relative path and query you were on, starting with `/` (else `/` is kept), up to
   * 500 characters.
   */
  page: string;
  /** One line: 3 to 120 characters after trimming. */
  summary: string;
};

/** How urgent a bug report is. Empty until someone sets it. */
export type BugReportPriority =
  | 'CRITICAL'
  | 'HIGH'
  | 'LOW'
  | 'MEDIUM';

/** Where a bug report stands. */
export type BugReportStatus =
  /** Not a bug, won't fix, or a duplicate. */
  | 'CLOSED'
  | 'DONE'
  | 'IN_PROGRESS'
  | 'OPEN';

/** A change to a bug report. Fields left out stay as they are. */
export type BugReportUpdate = {
  /**
   * The account to assign: one holding `bugs.view` or `bugs.manage` (`invalid_assignee`
   * otherwise). `null` unassigns, as `unassign` does.
   */
  assigneeId?: string | null | undefined;
  /** True: the priority goes back to empty. Not with `priority`. */
  clearPriority?: boolean | null | undefined;
  priority?: BugReportPriority | null | undefined;
  status?: BugReportStatus | null | undefined;
  /** True: nobody is assigned. Not with `assigneeId`. */
  unassign?: boolean | null | undefined;
};

/** The roles cyex.tv comes with (ADR 0010). */
export type BuiltInRole =
  /** "Admin": can't be deleted. */
  | 'ADMIN'
  /** The top role: every permission, held by the owners only, never granted or edited. */
  | 'ROOT'
  /** "User": every account holds it without an assignment. Starts with no permissions. */
  | 'USER';

/** A campaign to create or change. */
export type CampaignInput = {
  /**
   * A trial with a card only; default false: the trial ends without renewing unless the person turns
   * renewal on.
   */
  autoRenew?: boolean | null | undefined;
  /** Up to 300 characters; blank: the site's own line. */
  body?: string | null | undefined;
  /** Default false. */
  enabled?: boolean | null | undefined;
  /** RFC 3339, after the start; left out: no end. */
  endsAt?: string | null | undefined;
  /** 1 to 80 characters. */
  name: string;
  /** Up to 200 characters. */
  note?: string | null | undefined;
  /** Default `ONCE`. `PER_TRIGGER` takes a `RULES` campaign only (ADR 0086). */
  repeat?: CampaignRepeat | null | undefined;
  /** Default `SUBSCRIPTION_DAYS`: the days are given at once, with no card. */
  reward?: CampaignReward | null | undefined;
  /** RFC 3339; left out: now. */
  startsAt?: string | null | undefined;
  /** 1 to 80 characters. */
  title: string;
  /** 1 to 1000 days; a trial with a card (`SUBSCRIPTION_TRIAL`) takes at most 730. */
  trialDays: number;
  trigger: CampaignTrigger;
};

/** Where the signed-in account stands with a campaign. */
export type CampaignOfferState =
  /** The days were given, or the trial started. */
  | 'CLAIMED'
  /** May claim it. */
  | 'ELIGIBLE'
  /** Did the trigger but can't claim it (`reason` says why). */
  | 'NOT_ELIGIBLE'
  /**
   * Started a trial's checkout and hasn't finished it: `claimCampaignOffer` resumes or
   * restarts it.
   */
  | 'PENDING';

/** How often an account can claim a campaign (ADR 0086). */
export type CampaignRepeat =
  /** Once per account. */
  | 'ONCE'
  /**
   * Once per trigger occurrence a rule fired with: for `account.linked`, once per platform
   * linked. A rule campaign (`RULES`) only; other triggers claim once.
   */
  | 'PER_TRIGGER';

/** What a campaign gives, and how. */
export type CampaignReward =
  /**
   * Free subscription days, given at once with no checkout and no card (ADR 0081): as soon as
   * the campaign opens for the account, or when it claims an offer an earlier import opened.
   * The days run out; nothing renews.
   */
  | 'SUBSCRIPTION_DAYS'
  /**
   * A free trial of the monthly subscription, through the payment provider's checkout (a
   * card on file, nothing charged during the trial). Renews after it when `auto_renew` is on.
   * The provider's own trial rules apply.
   */
  | 'SUBSCRIPTION_TRIAL';

/** What an account has to have done. */
export type CampaignTrigger =
  /**
   * Imported at least one of its own emotes from 7TV, BTTV or FFZ (the seeded rule
   * `emote-import`, and any rule giving `campaigns_with_trigger: "emote_import"`; ADR 0060).
   */
  | 'EMOTE_IMPORT'
  /**
   * Has subscription time running, has paid or added a card at Polar, and doesn't renew at
   * Stripe yet (ADR 0106). Always a trial that renews: its days come on top of the time the
   * account has, and a subscription at Polar moves with it.
   */
  | 'PROVIDER_MOVE'
  /** Only the trigger rules that name this campaign by id (ADR 0060). */
  | 'RULES';

/** One line of a cart to pay for (ADR 0074): an item, for yourself or as a gift. */
export type CartLineInput = {
  itemId: string;
  /** The account it is a gift for (its ID, as the people search gives it); none: for yourself. */
  recipientId?: string | null | undefined;
  /**
   * The login you showed for the recipient. With it and `recipientPlatform` the gift is only sold
   * while that login is still theirs, else `recipient_not_found`. Not read by `cartGiftCheck`.
   */
  recipientLogin?: string | null | undefined;
  /** The platform of `recipientLogin`. */
  recipientPlatform?: Platform | null | undefined;
};

/** Who you are on a channel you can manage, highest first. */
export type ChannelRole =
  /** You are an editor of the channel's account. */
  | 'ACCOUNT_EDITOR'
  /** The channel is yours. */
  | 'OWNER'
  /** You edit at least one set of the channel's account. */
  | 'SET_EDITOR';

export type CodeBatchInput = {
  /**
   * For codes that start a free trial: whether the subscription renews after it (ADR 0056).
   * Default true. False needs `subscriptionDays` and no `skipCheckout` (`bad_auto_renew`).
   */
  autoRenew?: boolean | null | undefined;
  badgeIds?: Array<string>;
  /**
   * One code of your own instead of generated ones (ADR 0047, ADR 0059): 6 to 12 letters and
   * digits, one string. Case, spaces and dashes don't matter when it is redeemed, and O reads as
   * 0, I and L as 1. `code_taken` when it exists.
   */
  code?: string | null | undefined;
  /** 1 to 1000 codes; 1 with `code`. */
  count: number;
  /** Events whose event set a code gives as well (ADR 0044), with the event's badges and paints. */
  eventIds?: Array<string>;
  /** RFC 3339, in the future and after `startsAt`. */
  expiresAt?: string | null | undefined;
  /**
   * A shop item whose cosmetics a code gives. The subscription days the item has now come with
   * them, at once and without a checkout; making such a batch needs `subscriptions.grant` too.
   */
  itemId?: string | null | undefined;
  /**
   * Characters in each generated code, prefix included: 6 to 12, default 10 (ADR 0059). One
   * string without dashes, random characters from `ABCDEFGHJKMNPQRSTUVWXYZ23456789` (no 0, 1,
   * I, L or O).
   */
  length?: number | null | undefined;
  /** Most uses over every code of the batch, 1 to 1000000; none: no such limit. */
  maxUses?: number | null | undefined;
  /** For staff, 1 to 64 characters. */
  name: string;
  /** Up to 500 characters, for staff. */
  note?: string | null | undefined;
  paintIds?: Array<string>;
  /** Most codes of this batch one account may redeem, 1 to 1000; none: any number. */
  perAccountLimit?: number | null | undefined;
  /**
   * Letters or digits (upper-cased) a generated code starts with, counted in its `length` and
   * leaving at least 6 random characters (ADR 0059): up to 6. Empty: none. Ignored with `code`.
   */
  prefix: string;
  /**
   * The codes give their subscription days at once, without the payment provider's
   * free-trial checkout (ADR 0055). Needs `subscriptions.grant` as well, and `subscriptionDays`. Default false.
   */
  skipCheckout?: boolean | null | undefined;
  /** RFC 3339: codes work from then. None: now. */
  startsAt?: string | null | undefined;
  /** Days of subscription a code gives, 1 to 3650 (added after a running subscription). */
  subscriptionDays?: number | null | undefined;
  /** 1 to 1000000, default 1. Each account can use a code once. */
  usesPerCode?: number | null | undefined;
};

/** Where a batch stands. */
export type CodeBatchStatus =
  | 'ACTIVE'
  | 'DISABLED'
  | 'EXPIRED'
  /** Its start is still to come. */
  | 'SCHEDULED'
  /** Every use is taken. */
  | 'USED_UP';

export type CodeRedemptionStatus =
  /** Redeemed; the rewards were given. */
  | 'DONE'
  /** In a checkout that is open now; the rewards come when the provider confirms it. */
  | 'PENDING';

/** A badge or a paint. */
export type CosmeticKind =
  | 'BADGE'
  | 'PAINT';

export type CreateBadgeInput = {
  /** A ready badge image from `POST /v1/cosmetics/images`. */
  imageId: string;
  /** 1 to 32 characters, unique. */
  name: string;
  /** Only a subscriber can show it (ADR 0047). Default false. */
  requiresSubscription?: boolean | null | undefined;
  /** Up to 64 characters. Left out or empty: the badge's name. */
  tooltip?: string | null | undefined;
};

/** `createEvent`. The event starts as a draft with an empty event set. */
export type CreateEvent = {
  badgeIds?: Array<string>;
  bannerImageId?: string | null | undefined;
  /** The event set's slots, 1 to 100 (default 20). */
  capacity?: number | null | undefined;
  /** RFC 3339. */
  claimFrom?: string | null | undefined;
  claimRoleId?: string | null | undefined;
  /** RFC 3339, after `claimFrom`. */
  claimUntil?: string | null | undefined;
  /** Up to 1.000 characters. */
  description?: string | null | undefined;
  paintIds?: Array<string>;
  /** 1 to 48 lowercase letters, digits and dashes, not starting or ending with a dash. */
  slug: string;
  /** 1 to 64 characters. */
  title: string;
};

export type CreateRoleInput = {
  /** Its colour, `#rrggbb` (any case, stored lower case). Default none. */
  color?: string | null | undefined;
  /** What it denies. Never also in `permissions` (`bad_permissions`). */
  denies?: Array<string> | null | undefined;
  description?: string | null | undefined;
  /** Never show it publicly, and leave it out wherever roles rank people. Default false. */
  invisible?: boolean | null | undefined;
  name: string;
  permissions: Array<string>;
  position: number;
  /** Show it on its holders' public profiles. Default false. */
  public?: boolean | null | undefined;
};

export type CreateSetInput = {
  /** `CHANNEL` or `PERSONAL`. The global set exists already. */
  kind: SetKind;
  name: string;
  /** Make the set for an account you edit with `sets` (ADR 0014). Empty: for yourself. */
  ownerId?: string | null | undefined;
  /**
   * Empty or `LISTED`: every set is public. `UNLISTED` and `PRIVATE` need `sets.edit_any`
   * (staff); personal sets can't be `PRIVATE`.
   */
  visibility?: SetVisibility | null | undefined;
};

/** A new webhook. */
export type CreateWebhookInput = {
  /**
   * At least one of: `SET_EMOTE_ADDED`, `SET_EMOTE_REMOVED`, `SET_EMOTE_RENAMED`,
   * `CHANNEL_ACTIVE_SET_CHANGED`, `EMOTE_UPDATED`, `COSMETIC_CREATED`, `COSMETIC_UPDATED`,
   * `COSMETIC_DELETED`.
   */
  events: Array<EventType>;
  /** An `https://` URL on a public address. */
  url: string;
};

/** Which developer apps to list; what is left out doesn't narrow. */
export type DeveloperAppFilter = {
  /** True: only apps staff took scopes off. */
  limited?: boolean | null | undefined;
  /** Apps that have this scope. */
  scope?: string | null | undefined;
  /** Part of the app's name, its client ID, or its owner's name or login. */
  search?: string | null | undefined;
  status?: DeveloperAppStatus | null | undefined;
};

/** A developer app's settings, for `createApp` and `updateApp` (all of them each time). */
export type DeveloperAppInput = {
  /** Up to 200 characters. */
  description?: string | null | undefined;
  /**
   * Whether people can sign in with a device code. Left out: off for a new app, as it is for
   * one you have.
   */
  deviceSignIn?: boolean | null | undefined;
  /** An `https://` URL. */
  homepage?: string | null | undefined;
  /** 2 to 40 characters. */
  name: string;
  /** Turns on the browser flow with a loopback redirect to this path, such as `/callback`. */
  redirectPath?: string | null | undefined;
  /**
   * Up to 5 `https://` redirects for sign-in from a website (no IP addresses or `localhost`,
   * no fragment). Each must later be sent exactly as registered. Left out: none.
   */
  redirectUris?: Array<string> | null | undefined;
  /** Some of `sets.emotes`, `channels.active_set`, `editors.read` and `cosmetics.select`. */
  scopes: Array<string>;
};

export type DeveloperAppSort =
  | 'LAST_USED'
  | 'NAME'
  | 'NEWEST'
  /** Most signed-in people first. */
  | 'USERS';

/** Whether a developer app signs people in. */
export type DeveloperAppStatus =
  | 'ACTIVE'
  /** Its owner is blocked or deleted their account, so it signs nobody in. */
  | 'PAUSED'
  /** Staff revoked it. */
  | 'REVOKED';

/** What an account editor may do on the account they edit. The account's owner has all of them. */
export type EditorPermission =
  /** Manage the owner's payment methods. Stored; grants nothing yet. */
  | 'BILLING_PAYMENT'
  /** Manage the owner's subscription. Stored; grants nothing yet. */
  | 'BILLING_SUBSCRIPTION'
  /**
   * Change the owner's channels' settings. Still picks a channel's active set by hand, as it
   * always could (ADR 0014, amendment 2026/12/22); set schedules are `Schedules`.
   */
  | 'CHANNELS'
  /** Add, change and remove editors, never granting more than you hold. */
  | 'EDITORS'
  /** Add, remove, rename and alias emotes in the owner's sets, the active channel sets too. */
  | 'EMOTES'
  /** See, rename, retag and delete the owner's emotes. */
  | 'EMOTE_MANAGE'
  /**
   * Retired (ADR 0014, amendment 2026/11/22; ADR 0039): only cyex.tv staff transfer emote
   * ownership, and nobody can ask for someone else's emote to be transferred. Kept so clients that send it still
   * parse; it is never granted, never listed and grants nothing (stored grants ignore it).
   */
  | 'EMOTE_TRANSFER'
  /** Upload emotes for the owner (`POST /v1/emotes` with `owner_id`). */
  | 'EMOTE_UPLOAD'
  /** Pick the badge and paint the owner shows (ADR 0015). Never grants. */
  | 'PROFILE'
  /**
   * Create, change and remove the owner's channels' set schedules (ADR 0065). Split from
   * `Channels` (owner, 2026/12/22); every stored `channels` or `sets` grant got it too.
   */
  | 'SCHEDULES'
  /**
   * Create, rename and delete sets, change their capacity, and pick a channel's active set by
   * hand, a scheduled or seasonal set too (owner, 2026/12/22).
   */
  | 'SETS';

/** A flag `searchEmotes` can require. */
export type EmoteFlag =
  /** Retired: NSFW emotes aren't allowed, so this finds nothing. */
  | 'NSFW'
  /** Approved for personal use (ADR 0039): it can go in a personal set. */
  | 'PERSONAL_USE'
  /** About twice as wide as tall or more. */
  | 'WIDE'
  /** Overlays the emote before it. */
  | 'ZERO_WIDTH';

/** What `setEmoteFlags` changes (ADR 0024). Every field is optional: what is left out stays. */
export type EmoteFlagsInput = {
  /**
   * Retired: NSFW emotes aren't allowed. `false` clears an old flag (any change here clears
   * it too); `true` is `nsfw_not_allowed`.
   * @deprecated NSFW emotes aren't allowed on cyex.tv. true is refused (nsfw_not_allowed); saving flags clears an old NSFW flag.
   */
  nsfw?: boolean | null | undefined;
  /** `UNLISTED` takes a public emote off search, browse and its creator's page. */
  visibility?: EmoteVisibility | null | undefined;
  zeroWidth?: boolean | null | undefined;
};

/** What an [`EmoteLifecycleEntry`] says happened. */
export type EmoteLifecycleKind =
  /** Its public listing was approved. */
  | 'APPROVED'
  | 'DELETED'
  /** Its public listing was denied (or the upload rejected). */
  | 'DENIED'
  | 'PERSONAL_APPROVED'
  | 'PERSONAL_DENIED'
  | 'RENAMED'
  /** Staff restored it after a deletion. */
  | 'RESTORED'
  | 'RETAGGED'
  | 'TAKEN_DOWN'
  | 'TRANSFERRED'
  | 'UPLOADED'
  /** Made public, unlisted or private (`detail`). */
  | 'VISIBILITY_CHANGED';

/** A channel's choice of which modifiers its chat shows. */
export type EmoteModifierMode =
  /** Every modifier. */
  | 'ALL'
  /** None: `KEKW+w` stays plain text. */
  | 'OFF'
  /** Only the ones that don't move. */
  | 'STILL';

/**
 * Whether an emote's image is made. Separate from [`EmoteState`] (review), so adding it
 * breaks nobody: a client that doesn't know it keeps showing `Processing` as before.
 */
export type EmoteProcessing =
  /** The transcode ran out of attempts: the emote never gets files. Delete it or upload again. */
  | 'FAILED'
  /** The transcode job is queued or running. */
  | 'PROCESSING'
  /** The files are made. */
  | 'READY';

/** What `setEmoteSlotSettings` saves and `emoteSlotPreview` counts: every number at once. */
export type EmoteSlotSettingsInput = {
  /** 100 to 10000. */
  base: number;
  /** `base` to 10000. */
  max: number;
  /** 1 to 1000. */
  step: number;
};

/** How `searchEmotes` orders its results. */
export type EmoteSort =
  /** The newest first. */
  | 'NEW'
  /** Best match first, then the most used. The default. */
  | 'RELEVANCE'
  /** The most used first (channels showing the emote), then by name. */
  | 'TOP'
  /** Most channels added it in the `window` (net of removals), then the most used. */
  | 'TRENDING';

export type EmoteState =
  | 'APPROVED'
  | 'PENDING'
  | 'REJECTED'
  | 'TAKEN_DOWN';

/** Who can find an emote and add it to sets (ADR 0020). */
export type EmoteVisibility =
  /** Only its owner can add it to sets, and it is left out of listings (`flags.private`). */
  | 'PRIVATE'
  /** Found by search and browse, listed on its creator's page. New emotes start here. */
  | 'PUBLIC'
  /**
   * Anyone with its link can open it and add it to sets; search, browse, activity feeds and
   * its creator's page leave it out for everyone but its owner. Set by staff only (a
   * moderator taking an emote off the listings); creators choose public or private.
   */
  | 'UNLISTED';

/**
 * How an account came to own a cosmetic: given by staff, bought in the shop (ADR 0016), from an
 * event, or from a redeem code.
 */
export type EntitlementSource =
  | 'CODE'
  | 'EVENT'
  | 'GRANT'
  | 'PURCHASE'
  /**
   * A subscriber reward (ADR 0050): kept forever, locked while the account has no running
   * subscription.
   */
  | 'SUBSCRIBER';

/** What a gift goal is to be. */
export type EventGiftGoalInput = {
  /** Gifts paid from this time (RFC 3339) count. */
  countsFrom: string;
  /** Gifts paid before this time count; after `countsFrom`. */
  countsUntil: string;
  /** Months of gifts to reach it, 1 to 1000 (a year counts 12). */
  giftsNeeded: number;
  /** Up to 20 badges and paints. Each is in one goal only. */
  items: Array<EventGiftGoalItemInput>;
  /** Staff's own note, up to 200 characters. */
  note?: string | null | undefined;
};

/** A badge or paint to put in a gift goal. */
export type EventGiftGoalItemInput = {
  id: string;
  kind: CosmeticKind;
};

/** `grantEventSetList`: the platform the logins or IDs are on. */
export type EventListGrant = {
  platform: Platform;
  reason?: string | null | undefined;
  /** Up to 1.000 logins or numeric platform user IDs. */
  users: Array<string>;
};

/** How an account came to hold an event set. */
export type EventSetSource =
  /** The account claimed it during the event's claim window. */
  | 'CLAIM'
  /** A redeemed code. */
  | 'CODE'
  /** Staff gave it to the account (`grantEventSet`). */
  | 'GRANT'
  /** Staff gave it with a list of logins or IDs (`grantEventSetList`). */
  | 'LIST';

/**
 * Where an event is in its life. Drafts are for staff only; live and ended events have a
 * public page. Holders keep their event set whatever the state.
 */
export type EventState =
  | 'DRAFT'
  | 'ENDED'
  | 'LIVE';

/** What changed. On the event WebSocket these are written `set.emote_added` and so on. */
export type EventType =
  | 'CHANNEL_ACTIVE_SET_CHANGED'
  /** A badge or paint was made (topic `cosmetics`, ADR 0015). */
  | 'COSMETIC_CREATED'
  /** Gone: stop showing it on anyone. */
  | 'COSMETIC_DELETED'
  /**
   * A badge or paint is out for the first time (its first owner, or on sale in the shop), with
   * the whole `cosmetic`: sent once ever per cosmetic, for announcing new ones. It comes right
   * after the `cosmetic.updated` that adds it to the catalog.
   */
  | 'COSMETIC_RELEASED'
  | 'COSMETIC_UPDATED'
  | 'EMOTE_UPDATED'
  /**
   * Another global set is active now (ADR 0045), on the `global` topic and the topic of the
   * set that was active: refetch `GET /v1/sets/global`. `set_id` is the new one.
   */
  | 'GLOBAL_SET_CHANGED'
  | 'PERSONAL_UPDATED'
  /** Too much was missed: refetch what you show. */
  | 'RESYNC'
  /**
   * A listed set was made (`createSet`, `cloneSet`), on its owner's `user:` topics. Unlisted
   * and private sets make no event, so their IDs stay unknown.
   */
  | 'SET_CREATED'
  | 'SET_EMOTE_ADDED'
  | 'SET_EMOTE_REMOVED'
  | 'SET_EMOTE_RENAMED'
  /** The badge, paint or name font a user shows changed (their `user:` topics). */
  | 'USER_COSMETICS_UPDATED';

/** A payload field's type. */
export type FieldKind =
  /** True or false. */
  | 'BOOLEAN'
  /** A whole number. */
  | 'INTEGER'
  /** Text; some fields take only a fixed set of values. */
  | 'TEXT';

/**
 * A gifted subscription: one month (active 31 days) or one year (365 days, counted as 12 for
 * event gift goals). One-time payments; they never renew.
 */
export type GiftKind =
  | 'MONTH'
  | 'YEAR';

/** Where a gift you bought stands. */
export type GiftStatus =
  /** The checkout ran out unpaid. */
  | 'EXPIRED'
  /** Paid, but not what the checkout was for: nothing given; staff refund it. */
  | 'MISMATCH'
  /** Paid: the recipient has the days. */
  | 'PAID'
  /** Waiting for the payment. */
  | 'PENDING'
  | 'REFUNDED'
  /** Paid, but the recipient's account is gone: nothing given; staff refund it. */
  | 'UNDELIVERABLE';

export type GrantCosmeticInput = {
  accountId: string;
  cosmeticId: string;
  kind: CosmeticKind;
  /** Why, for the audit log. Optional; up to 500 characters. Blank counts as none. */
  reason?: string | null | undefined;
};

/** What an entitlement is of. */
export type GrantKind =
  | 'BADGE'
  /** An event set (ADR 0044): `itemId` is the set, `itemName` its event's title. */
  | 'EVENT_SET'
  | 'PAINT'
  | 'ROLE';

/** How an account came to hold something. */
export type GrantSource =
  /** The account's "all cosmetics" flag: every badge and paint, computed, not stored per item. */
  | 'ALL_COSMETICS'
  /** A redeemed code (`codeBatchId`). */
  | 'CODE'
  /** The User role every account holds. */
  | 'DEFAULT'
  /** An event. */
  | 'EVENT'
  /** The owners' top role, from the owner list. */
  | 'OWNER'
  /** Bought in the shop (`orderId`). */
  | 'PURCHASE'
  /** Given by staff (a cosmetic grant or a role assignment). */
  | 'STAFF'
  /** A subscriber reward (ADR 0050, `rewardId`): given for subscribed months, kept forever. */
  | 'SUBSCRIBER';

export type ImageFormat =
  | 'AVIF'
  | 'WEBP';

/** Where an import job stands. */
export type ImportJobState =
  | 'DONE'
  /** It stopped: `error` says why. What was imported stays. */
  | 'FAILED'
  | 'RUNNING';

/** What happened to one emote of an import. */
export type ImportOutcome =
  /** It couldn't be brought in: `reason` says why (the picture, the name, ...). */
  | 'FAILED'
  | 'IMPORTED'
  /** Left out on purpose: `reason` says why (already imported, not yours any more, ...). */
  | 'SKIPPED';

/** A provider emotes can be imported from. */
export type ImportProvider =
  /** BetterTTV, for Twitch accounts. */
  | 'BTTV'
  /** FrankerFaceZ, for Twitch accounts. */
  | 'FFZ'
  /** 7TV, for Twitch and Kick accounts. */
  | 'SEVEN_TV';

/** Why a provider can't be used right now. */
export type ImportUnavailableReason =
  /** The provider needs a platform you haven't linked (BTTV and FFZ: Twitch). */
  | 'NOT_LINKED'
  /** None of your linked accounts has an account there. */
  | 'NO_ACCOUNT'
  /** The provider couldn't be reached. Try again later. */
  | 'PROVIDER_UNAVAILABLE';

/** A restriction to place on an IP address. */
export type IpRestrictionInput = {
  /** One public IPv4 or IPv6 address. An IPv6 one counts as its /64. */
  address: string;
  kind: IpRestrictionKind;
  /** Why: 1 to 500 characters. Only staff see it. */
  reason: string;
  /** When it ends (RFC 3339, in the future, at most ten years out); empty for good. */
  until?: string | null | undefined;
};

/** What a restriction on an address stops. An owner is never stopped. */
export type IpRestrictionKind =
  /** Making an account. Accounts there are already can sign in. */
  | 'NEW_ACCOUNTS'
  /**
   * Everything with an account: making one, signing in, and using one that is signed in.
   * Public pages still work.
   */
  | 'SIGN_IN'
  /** Uploading and importing emotes, profile pictures and offline screens. */
  | 'UPLOADS';

/** What staff choose for a new token (`createIssuedToken`). */
export type IssuedTokenInput = {
  /** When it ends, such as `2027-01-31T00:00:00Z`. Left out or null: never. */
  expiresAt?: string | null | undefined;
  /** 1 to 64 characters, so its owner knows what it is for. */
  name: string;
};

/** What changed an account's uploader karma (ADR 0041, amendment 1). */
export type KarmaEventKind =
  /** A reviewer approved one of its uploads for public listing. */
  | 'APPROVED'
  /** 30 days passed without an upload (before amendment 2: without a reviewer-approved one). */
  | 'DECAY'
  /** Staff denied an upload's public listing, rejected it, or unlisted it. */
  | 'DENIED'
  /** No longer sent: an import adds no points (ADR 0041, amendment 5). */
  | 'IMPORTED'
  /** Staff deleted or took down an upload. */
  | 'REMOVED'
  /** Staff reset the standing. */
  | 'RESET';

/** Which part of the site a limit covers, for grouping them on the role page. */
export type LimitGroup =
  /** Writes to your account: editors, cosmetics, sets, lists, settings, the shop, your data. */
  | 'ACCOUNT'
  /**
   * How big the files an account uploads may be: bytes, side and frames of emotes, badges
   * and paints.
   */
  | 'MEDIA'
  /** How often an account may call the API and search. */
  | 'REQUESTS'
  /** Uploads an hour, and how many may wait for review. */
  | 'UPLOADS';

/** How sure a link between two accounts is. */
export type LinkConfidence =
  /** The same address and browser version, with few accounts on that address. */
  | 'LIKELY'
  /** Only the same address: a family, a school or a mobile network shares one too. */
  | 'POSSIBLE'
  /** The same browser, or a login that was on the other account first. */
  | 'STRONG';

/** What two accounts share. */
export type LinkReasonKind =
  | 'ADDRESS'
  | 'BROWSER'
  /** A Twitch, Kick or Discord login moved from one to the other. */
  | 'LOGIN';

/** Which set of a provider a name is on. */
export type NameClashScope =
  /** The channel's own set there. */
  | 'CHANNEL'
  /** The provider's global set, shown in every channel. */
  | 'GLOBAL';

/**
 * The main writing system of an emote's name and tags. `Latin` also stands for "no letters at
 * all" (digits and symbols only).
 */
export type NameScript =
  | 'ARABIC'
  /** Han characters with no kana or hangul next to them. */
  | 'CHINESE'
  | 'CYRILLIC'
  | 'DEVANAGARI'
  | 'GREEK'
  | 'HEBREW'
  /** Any kana (with or without Han characters). */
  | 'JAPANESE'
  /** Any hangul (with or without Han characters). */
  | 'KOREAN'
  | 'LATIN'
  /** Letters of any other script. */
  | 'OTHER'
  | 'THAI';

export type NotificationPrefInput = {
  kind: string;
  notify: boolean;
  toast: boolean;
};

/** Where an upload is. */
export type OfflineScreenState =
  /** Being read and checked. */
  | 'CHECKING'
  /** Its files are being made (`progress`). */
  | 'CONVERTING'
  /** It can't be used (`errorCode`, `error`). */
  | 'FAILED'
  | 'READY'
  /** Waiting for its bytes, or for `finalize`. */
  | 'UPLOADING';

/** The tabs of the staff queue (`offlineScreenQueue`). */
export type OfflineScreenTab =
  /** Finished screens, newest first. */
  | 'RECENT'
  /** Staff removals, newest first. */
  | 'REMOVED'
  /** Screens with open reports, the longest waiting first. */
  | 'REPORTED';

/** Where one item of a cart order stands. */
export type OrderLineStatus =
  /** Paid; its cosmetics were given. Also while a staff refund of it is being sent. */
  | 'GRANTED'
  /** The order isn't paid yet (or failed). */
  | 'PENDING'
  /** Refunded; its cosmetics were taken back. */
  | 'REFUNDED'
  /**
   * Paid, but nothing could be given (its cosmetics are gone, or were owned by then): staff
   * refund it. An item that had sold out by then is refunded by itself.
   */
  | 'UNFULFILLED';

export type OrderStatus =
  /**
   * Cancelled by the provider, not started there, or not paid within a day (a late payment is still
   * taken).
   */
  | 'FAILED'
  /** Paid; the recipient owns the cosmetics. Also while a staff refund is being sent to the provider. */
  | 'PAID'
  /** Checkout started, not paid yet. */
  | 'PENDING'
  /** Refunded or charged back; the cosmetics were taken back. */
  | 'REFUNDED';

/** What a restriction on your own account stops. */
export type OwnRestrictionKind =
  | 'AVATARS'
  | 'BUG_REPORTS'
  | 'OFFLINE_SCREENS'
  | 'TICKETS'
  | 'UPLOADS';

/** A whole paint: `createPaint` makes one, `updatePaint` replaces every field. */
export type PaintInput = {
  /** 0 to 360, default 90. */
  angle?: number | null | undefined;
  /** `#RRGGBB` or `#RRGGBBAA`. */
  color?: string | null | undefined;
  /** A ready paint image; `IMAGE` paints only. */
  imageId?: string | null | undefined;
  kind: PaintKind;
  /** 1 to 32 characters, unique. */
  name: string;
  /** Default false. */
  repeat?: boolean | null | undefined;
  /** Only a subscriber can show it (ADR 0047). Default false when made; left out on `updatePaint`: unchanged. */
  requiresSubscription?: boolean | null | undefined;
  /** At most 4. */
  shadows?: Array<PaintShadowInput>;
  /** Default `CIRCLE`. */
  shape?: PaintShape | null | undefined;
  /** 2 to 10 for gradients, none for `IMAGE`. */
  stops?: Array<PaintStopInput>;
};

/** How a paint is drawn. */
export type PaintKind =
  /** The paint's image, drawn into the name's text. */
  | 'IMAGE'
  /** `linear-gradient(<angle>deg, <stops>)`. */
  | 'LINEAR_GRADIENT'
  /** `radial-gradient(<shape>, <stops>)`. */
  | 'RADIAL_GRADIENT';

/** A drop shadow under a painted name (CSS `drop-shadow(x y radius color)`, in px). */
export type PaintShadowInput = {
  /** `#RRGGBB` or `#RRGGBBAA`. */
  color: string;
  /** Blur radius, 0 to 16. */
  radius: number;
  /** −16 to 16. */
  x: number;
  /** −16 to 16. */
  y: number;
};

/** The shape of a radial paint. */
export type PaintShape =
  | 'CIRCLE'
  | 'ELLIPSE';

/** One colour stop of a gradient paint. */
export type PaintStopInput = {
  /** Where along the gradient, 0 to 1. Each stop is at or after the one before. */
  at: number;
  /** `#RRGGBB` or `#RRGGBBAA`. */
  color: string;
};

/** What a role says about a permission (`PermissionDecision.effect`). */
export type PermissionEffect =
  | 'ALLOW'
  | 'DENY';

export type PlannerTaskInput = {
  assigneeId?: string | null | undefined;
  assigneeName: string;
  deadline?: string | null | undefined;
  milestone: string;
  notes: string;
  status: string;
  title: string;
};

/**
 * A platform an account can sign in with. Twitch and Kick have a channel each; Discord is
 * sign-in only and never has one.
 */
export type Platform =
  | 'DISCORD'
  | 'KICK'
  | 'TWITCH';

/** Where a gift's time stands, for its recipient. */
export type ReceivedGiftState =
  | 'ENDED'
  /** Its days start when the time before it ends. */
  | 'QUEUED'
  /** Refunded: its days were taken back. */
  | 'REFUNDED'
  /** Its days are running now. */
  | 'RUNNING';

/** Who gets a gift: their Twitch or Kick login. */
export type RecipientInput = {
  login: string;
  platform: Platform;
};

/** What a moderator does with a report. */
export type ReportAction =
  /**
   * Delete the reported emote alone (needs `emotes.delete_any`). Emotes made from the same
   * file stay.
   */
  | 'DELETE_EMOTE'
  | 'DISMISS'
  /**
   * Deny the reported emote's public listing while it waits for review (needs `emotes.review`):
   * it stays usable as an unlisted emote. Emotes made from the same file stay as they are.
   */
  | 'REJECT_EMOTE'
  /**
   * Remove the reported profile picture and block its file from being uploaded again (needs
   * `avatars.remove`), or the reported offline screen the same way (needs
   * `offline_screens.remove`). Not for emote reports.
   */
  | 'REMOVE_PICTURE'
  /**
   * Take the emote's picture down, and with it every emote made from it (needs
   * `emotes.takedown`).
   */
  | 'TAKE_DOWN';

/** What a report is about. */
export type ReportKind =
  | 'EMOTE'
  /** An animated offline screen (ADR 0093). */
  | 'OFFLINE_SCREEN'
  /** A custom profile picture (ADR 0054). */
  | 'PICTURE';

export type ReportState =
  /** The emote was taken down, or the profile picture or offline screen removed. */
  | 'ACTIONED'
  | 'DISMISSED'
  | 'OPEN';

/** A restriction to place. */
export type RestrictionInput = {
  kind: RestrictionKind;
  /** Why: 1 to 500 characters. Staff see it; the account doesn't. */
  reason: string;
  /** When it ends (RFC 3339, in the future, at most ten years out); empty for good. */
  until?: string | null | undefined;
};

/** What a restriction stops. */
export type RestrictionKind =
  /** The whole account: no sign-in, sessions ended (`users.block`). */
  | 'ACCOUNT'
  /** Filing bug reports (`users.restrict_bug_reports`, ADR 0062). */
  | 'BUG_REPORTS'
  /** Filing reports and tickets (`users.restrict_tickets`). */
  | 'TICKETS'
  /** Uploading emotes (`users.restrict_uploads`). */
  | 'UPLOADS';

/**
 * What `reviewQueue` lists. Every field is optional: none is every pending emote, subscribers'
 * uploads first, newest first (ADR 0042).
 */
export type ReviewQueueFilter = {
  /** Only emotes uploaded from this country (two letters, any case; ADR 0046). */
  country?: string | null | undefined;
  /**
   * Newest (or Z) first. Default: for upload and review time, what `reviewQueue(order:)`
   * says (newest first unless `OLDEST`, ADR 0042); for names, A first.
   */
  descending?: boolean | null | undefined;
  /** Only emotes whose personal use is in this state (ADR 0039), for example `APPROVED`. */
  personalUse?: ApprovalState | null | undefined;
  /** Only emotes uploaded from this region (`UNKNOWN`: no country recorded; ADR 0046). */
  region?: UploadRegion | null | undefined;
  /** Only emotes whose name and tags are mainly in this script (ADR 0046). */
  script?: NameScript | null | undefined;
  /** Part of the emote's name or of its uploader's login or display name, any case. */
  search?: string | null | undefined;
  sort?: ReviewSort | null | undefined;
  tab?: ReviewTab | null | undefined;
  /** Only this uploader's emotes (an account ID). */
  uploaderId?: string | null | undefined;
};

/**
 * Which uploads of the review queue come first within the subscriber and the other group
 * (ADR 0042).
 */
export type ReviewQueueOrder =
  /** The latest upload first. The default. */
  | 'NEWEST'
  /** The earliest upload first. */
  | 'OLDEST';

/** How the review queue is ordered. Ties go by upload time. */
export type ReviewSort =
  /** The emote's name. */
  | 'NAME'
  /** Review time. The default for `RESOLVED`. */
  | 'REVIEWED'
  /** Upload time. The default for the pending tabs. */
  | 'UPLOADED'
  /** The uploader's display name. */
  | 'UPLOADER';

/** A part of the review queue. */
export type ReviewTab =
  /** Pending and private. */
  | 'LIMITED'
  /** Every pending emote. The default. */
  | 'PENDING'
  /**
   * The personal queue (ADR 0039): personal use pending, and the emote may be used (pending
   * or approved). Needs `emotes.review_personal` (or `emotes.review`).
   */
  | 'PERSONAL'
  /** Pending and not private: search shows it once its listing is approved. */
  | 'PUBLIC'
  /** Approved or rejected by a reviewer. */
  | 'RESOLVED';

/** What a batch review does to every emote in it. */
export type ReviewVerdict =
  /** Lists it publicly. */
  | 'APPROVE'
  /**
   * Deletes it, for an emote that breaks the rules (needs `emotes.delete_any` too). Its owner is
   * told, with the reason, and loses upload standing.
   */
  | 'DELETE'
  /** Denies its public listing: it stays usable as an unlisted emote (ADR 0113). */
  | 'REJECT';

/** One override for `setRoleLimits`. */
export type RoleLimitInput = {
  key: string;
  /** 1 up to the limit's `max` (1,000,000 for a count); null keeps the default. */
  value?: number | null | undefined;
};

/** A season to add. Needs `seasons.manage`. */
export type SeasonInput = {
  defaultEnd?: string | null | undefined;
  /** `MM-DD`; with `defaultEnd`, or neither for a moving season. */
  defaultStart?: string | null | undefined;
  /** 2 to 32 of `a-z`, `0-9` and `_`, starting with a letter. Can't change later. */
  key: string;
  /** 1 to 50 characters. */
  name: string;
};

/** A change to a season. Fields left out stay as they are. */
export type SeasonUpdate = {
  defaultEnd?: string | null | undefined;
  /** `MM-DD`; with `defaultEnd`. */
  defaultStart?: string | null | undefined;
  /** True: it becomes a moving season (no default window). Not with the dates. */
  moving?: boolean | null | undefined;
  name?: string | null | undefined;
  /** True retires it (no new links), false brings it back. */
  retired?: boolean | null | undefined;
};

/**
 * A change to a link's season or original. Fields left out stay as they are; a change sends the
 * link back to review.
 */
export type SeasonalLinkChange = {
  originalId?: string | null | undefined;
  /** The season's key. */
  season?: string | null | undefined;
};

/** How a link was made. */
export type SeasonalLinkSource =
  /** Later, from an emote page. */
  | 'SUGGESTION'
  /** With the version's upload. */
  | 'UPLOAD';

/** Where a link stands. */
export type SeasonalLinkState =
  | 'APPROVED'
  /** Waiting for a moderator (or for the second one). */
  | 'PENDING'
  | 'REJECTED';

/** A part of the Seasonal review tab. */
export type SeasonalQueueSection =
  /** Approved and rejected links, newest decision first. */
  | 'DECIDED'
  /** Pending links, oldest first. */
  | 'PENDING'
  /** Reported links not rejected yet: pulled until a moderator keeps or rejects them. */
  | 'REPORTED'
  /** Pending links with one approval, waiting for a second moderator. */
  | 'SECOND_APPROVAL';

/**
 * An emote as a reviewer saw it when they decided (`seen`): the verdict is refused
 * (`not_pending`) when its name or its tags changed since.
 */
export type SeenEmote = {
  /** The emote, by the ID the verdict names it with. */
  id: string;
  name: string;
  /** All its tags, in any order. Left out, only the name counts. */
  tags?: Array<string> | null | undefined;
};

/** How a session signed in. */
export type SessionKind =
  /** A Bearer token for an app (cyex deck, the extension). */
  | 'APP'
  /** A personal API token you made on cyex.tv (`createConsoleToken`, ADR 0028). */
  | 'CONSOLE'
  /** The cyex.tv website's cookie. */
  | 'SITE';

export type SetKind =
  | 'CHANNEL'
  /**
   * An event set (ADR 0044): staff-made, no owner, shown in chat for every account that earned
   * it.
   */
  | 'EVENT'
  /**
   * A global set (D12). Staff may keep several (seasonal versions, ADR 0045); exactly one is
   * active, and that one is what `globalSet` and `GET /v1/sets/global` answer.
   */
  | 'GLOBAL'
  | 'PERSONAL';

/**
 * A new schedule. `ONCE` takes `startsAt` and `endsAt`; `WEEKLY` takes `days`, `startTime` and
 * `endTime`. Times are local to `timeZone`: "2026-12-18T18:00" and "23:00".
 */
export type SetScheduleInput = {
  days?: Array<number> | null | undefined;
  endTime?: string | null | undefined;
  endsAt?: string | null | undefined;
  kind: SetScheduleKind;
  setId: string;
  startTime?: string | null | undefined;
  startsAt?: string | null | undefined;
  timeZone: string;
};

export type SetScheduleKind =
  /** From one time until another, once. */
  | 'ONCE'
  /** On some days of each week, between two local times. */
  | 'WEEKLY';

/** Who can find and open a set. */
export type SetVisibility =
  /** Anyone can open it, and it is listed on its owner's profile. New channel sets start here. */
  | 'LISTED'
  /**
   * Only its owner, its editors and staff can open it, except while a channel shows it:
   * a channel's active set is public. Channel sets only.
   */
  | 'PRIVATE'
  /** Anyone with its link (its ID) can open it; it isn't listed. Personal sets start here. */
  | 'UNLISTED';

/** The shop banner, as staff write it (`setShopBanner`). */
export type ShopBannerInput = {
  /** Default true. */
  enabled?: boolean | null | undefined;
  /** RFC 3339, in the future and after `startsAt`. */
  endsAt?: string | null | undefined;
  /** An `https://` address or a path on cyex.tv; empty for none. */
  linkUrl?: string | null | undefined;
  /** RFC 3339. */
  startsAt?: string | null | undefined;
  /** One line, 1 to 200 characters. */
  text: string;
  /** Default `INFO`. */
  tone?: ShopBannerTone | null | undefined;
};

/** How the shop banner looks (ADR 0076). */
export type ShopBannerTone =
  | 'INFO'
  | 'NEUTRAL'
  | 'WARNING';

/** A whole item: `createShopItem` makes one, `updateShopItem` replaces every field. */
export type ShopItemInput = {
  /** RFC 3339. */
  activeFrom?: string | null | undefined;
  /** RFC 3339, after `activeFrom`. */
  activeTo?: string | null | undefined;
  /** 1 to 10 cosmetics in all. */
  badgeIds?: Array<string>;
  /** ISO 4217, default `EUR`. */
  currency?: string | null | undefined;
  /** Up to 500 characters; new lines allowed. */
  description?: string | null | undefined;
  /** 1 to 64 characters. */
  name: string;
  paintIds?: Array<string>;
  /**
   * Optional, for items from before ADR 0076: the Polar product (a UUID) to sell it as.
   * Without one (the normal case), each Polar checkout makes a one-off product of its own.
   */
  polarProductId?: string | null | undefined;
  /** 0 to 100000 (1000.00). */
  priceCents: number;
  /**
   * Lower first. Left out, a new item goes last and a changed one stays where it is
   * (`arrangeShopItems` moves them).
   */
  sortOrder?: number | null | undefined;
  /** 1 or more; none: no limit. */
  stockLimit?: number | null | undefined;
  /**
   * Days of the subscriber plan it gives with its cosmetics, 1 to 3650; none: no days. Setting
   * them, or the price of an item that has them, also needs `subscriptions.grant`.
   */
  subscriptionDays?: number | null | undefined;
  /** Default false. */
  visible?: boolean | null | undefined;
};

/** One block of a row to save. */
export type ShopLayoutBlockInput = {
  /** How many items stand side by side, 1 to 4. */
  columns: number;
  /** 1 to 12 item IDs. */
  itemIds: Array<string>;
  /** In percent of the row, a whole number from 20 to 100. */
  width: number;
};

/** The whole layout of the shop page and the order of its items (`saveShopLayout`). */
export type ShopLayoutInput = {
  /** The items in the shop's order, as `arrangeShopItems` takes them: 1 to 1,000 IDs, each once. */
  order: Array<string>;
  /** How the items in no row are shown. */
  rest: ShopRest;
  /** Up to 50, from top to bottom. An item can be in one block only. */
  rows: Array<ShopLayoutRowInput>;
  /** The version this started from; 0 when none was saved yet. */
  version: number;
};

/** One row of the layout to save. */
export type ShopLayoutRowInput = {
  /** 1 to 4, from left to right. Their widths add up to 100. */
  blocks: Array<ShopLayoutBlockInput>;
  height: ShopRowHeight;
};

/** How the items in no row of the shop page stand under the rows (ADR 0119). */
export type ShopRest =
  /** Together in one grid. */
  | 'GRID'
  /** On a shelf for each kind: bundles, paints, badges. */
  | 'SHELVES';

/** How tall a row of the shop page is (ADR 0119). */
export type ShopRowHeight =
  | 'LARGE'
  | 'MEDIUM'
  | 'SMALL';

/** What `sendStaffMessage` sends. */
export type StaffMessageInput = {
  /** Whom it goes to: 1 to 100 accounts. */
  accountIds: Array<string>;
  /** Say who wrote it. Off: it comes from cyex.tv. */
  showSender: boolean;
  /** 1 to 1000 characters, line breaks allowed. */
  text: string;
  /** 1 to 80 characters, one line. */
  title: string;
  tone: StaffMessageTone;
  /** Where it shows: one or more. */
  types: Array<AnnouncementType>;
};

/** How a message from staff looks. */
export type StaffMessageTone =
  | 'INFO'
  | 'WARNING';

/** What `setStandingSettings` saves: every number at once. */
export type StandingSettingsInput = {
  /** 1 to 365. */
  decayDays: number;
  /** From `floor` to below `threshold`. */
  decayFloor: number;
  /** 0 to 1000. */
  decayPoints: number;
  /** 0 to 1000. */
  deniedPenalty: number;
  /** -1000 to 0. */
  floor: number;
  /**
   * Ignored: imports earn nothing (ADR 0041, amendment 5).
   * @deprecated Imported emotes don't add points. Leave it out; it is ignored.
   */
  importedPoints?: number;
  /** `deniedPenalty` to 1000. */
  removedPenalty: number;
  /** From `floor` to `threshold`. */
  seasonalMinPoints: number;
  /** 0 to 100. */
  step1Points: number;
  /** 1 to 9999. */
  step1UpTo: number;
  /** 0 to 100. */
  step2Points: number;
  /** Above `step1UpTo`, up to 10000. */
  step2UpTo: number;
  /** 0 to 100. */
  step3Points: number;
  /** 1 to 10000. */
  threshold: number;
};

export type StartImportInput = {
  /**
   * The emotes to bring in, by `externalId` (at most 1000). Left out: every emote the preview
   * ticks by default.
   */
  externalIds?: Array<string> | null | undefined;
  provider: ImportProvider;
};

/** When a reward stops giving (ADR 0056). */
export type SubscriberRewardEnd =
  /** At `endsAt`. */
  | 'AT'
  /** No end. */
  | 'NONE'
  /** Now. */
  | 'NOW';

/** A reward to create or change. */
export type SubscriberRewardInput = {
  /** When it stops giving (ADR 0056). Left out on a change: unchanged. On create: no end. */
  end?: SubscriberRewardEnd | null | undefined;
  /** With `end: AT`: when (RFC 3339, in the future and after the start). */
  endsAt?: string | null | undefined;
  /** Up to 20 badges and paints, each in no other reward (`cosmetic_in_reward`). */
  items: Array<SubscriberRewardItemInput>;
  /** Left out on a change: unchanged. On create: draft. */
  launch?: SubscriberRewardLaunch | null | undefined;
  /** With `launch: AT`: when (RFC 3339, in the future). */
  launchAt?: string | null | undefined;
  /** 0 to 1200; 0 is every subscriber. One reward per step (`months_taken`). */
  minMonths: number;
  /** Up to 200 characters; blank is none. */
  note?: string | null | undefined;
  /**
   * On create: a running step this one replaces. Its end is set to this step's start, so
   * one set follows the other without a gap or an overlap.
   */
  replacesId?: string | null | undefined;
};

/** A badge or paint to put in a reward. */
export type SubscriberRewardItemInput = {
  id: string;
  kind: CosmeticKind;
};

/** When a reward launches. */
export type SubscriberRewardLaunch =
  /** Launch at `launchAt`. */
  | 'AT'
  /** Keep as draft (a launched reward can't go back: `reward_launched`). */
  | 'DRAFT'
  /** Launch now: given within seconds. */
  | 'NOW';

/** Where a subscriber reward stands. */
export type SubscriberRewardState =
  /** Not launched and no launch time: gives nothing. */
  | 'DRAFT'
  /** Its end (`endsAt`) has passed: it gives nothing more; what it gave is kept (ADR 0056). */
  | 'ENDED'
  /** Launched: every run gives it to whoever qualifies. */
  | 'LIVE'
  /** Launches by itself at the first run after `launchAt`. */
  | 'SCHEDULED';

/** Where a run stands. */
export type SubscriberRunState =
  | 'DONE'
  | 'FAILED'
  | 'QUEUED'
  | 'RUNNING';

/** What started a run. */
export type SubscriberRunTrigger =
  /** One reward, the moment it launched (ADR 0114). */
  | 'LAUNCH'
  /** Staff's "Run now". */
  | 'MANUAL'
  /** Staff's "Push now" of one reward. */
  | 'PUSH'
  /** The 01:00 or 13:00 Europe/Berlin run. */
  | 'SCHEDULE';

/** Where a payment of the renewing subscription stands, for staff. */
export type SubscriptionPaymentStatus =
  | 'PAID'
  | 'REFUNDED'
  /** A staff refund was asked of the provider; it reads refunded once its webhook says so. */
  | 'REFUND_REQUESTED';

/** The renewing plans (ADR 0053). */
export type SubscriptionPlan =
  | 'MONTHLY'
  /** Renews every year; priced at ten months. */
  | 'YEARLY';

/** Where a subscription is in time. */
export type SubscriptionState =
  | 'CURRENT'
  | 'FUTURE'
  | 'PAST';

/** A seasonal version to suggest: `versionId` is the `season` version of `originalId`. */
export type SuggestSeasonalInput = {
  originalId: string;
  /** The season's key. */
  season: string;
  versionId: string;
};

/** How far back `TRENDING` counts channel adds. */
export type TrendingWindow =
  /** The last day. */
  | 'DAY'
  /** The last 30 days. */
  | 'MONTH'
  /** The last 7 days. The default. */
  | 'WEEK';

export type UpdateBadgeInput = {
  /** Another ready badge image. */
  imageId?: string | null | undefined;
  name?: string | null | undefined;
  /** Only a subscriber can show it (ADR 0047). Default false; left out: unchanged. */
  requiresSubscription?: boolean | null | undefined;
  tooltip?: string | null | undefined;
};

export type UpdateChannelSettingsInput = {
  /**
   * A channel set of the channel's owner, or of an account whose sets you manage (yours, or
   * one you edit with `SETS` covering it; ADR 0048): see `channelActivatableSets`. An empty
   * string clears it.
   */
  activeSetId?: string | null | undefined;
  allowPersonalEmotes?: boolean | null | undefined;
  /** Which emote modifiers the chat shows. Needs the same permission as `allowPersonalEmotes`. */
  modifiers?: EmoteModifierMode | null | undefined;
  /** Owner only. To share sets again, include the active set to use everywhere. */
  separateSets?: boolean | null | undefined;
};

export type UpdateEmoteInput = {
  name?: string | null | undefined;
  /**
   * Retired: NSFW emotes aren't allowed. `false` is ignored; `true` is `nsfw_not_allowed`.
   * @deprecated NSFW emotes aren't allowed on cyex.tv. false is ignored; true is refused (nsfw_not_allowed).
   */
  nsfw?: boolean | null | undefined;
  /**
   * `true` makes it private; `false` makes a private emote public (an unlisted one stays
   * unlisted). Prefer `visibility`.
   */
  private?: boolean | null | undefined;
  tags?: Array<string> | null | undefined;
  /**
   * `PUBLIC` or `PRIVATE`. With `private` too, the two must agree (`bad_visibility`).
   * `UNLISTED` (and changing an unlisted emote) is for staff with `emotes.flags` or
   * `emotes.edit_any`: a moderator takes an emote off the listings, not its owner.
   */
  visibility?: EmoteVisibility | null | undefined;
  zeroWidth?: boolean | null | undefined;
};

/** `updateEvent`. What is left out stays; an empty string clears an optional field. */
export type UpdateEvent = {
  /** The whole new list, when given. */
  badgeIds?: Array<string> | null | undefined;
  bannerImageId?: string | null | undefined;
  claimFrom?: string | null | undefined;
  claimRoleId?: string | null | undefined;
  claimUntil?: string | null | undefined;
  description?: string | null | undefined;
  paintIds?: Array<string> | null | undefined;
  slug?: string | null | undefined;
  /** `LIVE` publishes a draft; `ENDED` ends it (holders keep their set). Never back to draft. */
  state?: EventState | null | undefined;
  title?: string | null | undefined;
};

export type UpdateRoleInput = {
  /** Its colour, `#rrggbb`. An empty string clears it. */
  color?: string | null | undefined;
  /**
   * Replaces what it denies. A name in both lists is `bad_permissions`; one given in only one
   * of them leaves the other list (moving a name there from the other is fine).
   */
  denies?: Array<string> | null | undefined;
  /** An empty string clears it. */
  description?: string | null | undefined;
  /** Never show it publicly, and leave it out wherever roles rank people. */
  invisible?: boolean | null | undefined;
  name?: string | null | undefined;
  /** Replaces what it allows. */
  permissions?: Array<string> | null | undefined;
  position?: number | null | undefined;
  /** Show it on its holders' public profiles. */
  public?: boolean | null | undefined;
};

export type UpdateSetEmoteInput = {
  name?: string | null | undefined;
  /** Ignored: zero-width is the emote's own flag. */
  zeroWidth?: boolean | null | undefined;
};

export type UpdateSetInput = {
  /**
   * 1 to the owner's `set_capacity_max` role limit (1.000 by default), never below the emotes
   * the set holds; up to 1.000.000 with `sets.edit_any`. On a personal set this is the staff
   * override and needs `sets.edit_any` (`forbidden` otherwise); audited. `setCapacityRange` says
   * what you may pick.
   */
  capacity?: number | null | undefined;
  name?: string | null | undefined;
  /**
   * Personal sets, `sets.edit_any`: drop the override, so the owner's roles decide the slots
   * again.
   */
  resetCapacity?: boolean | null | undefined;
  /**
   * Replaces its tags: up to 10, each 1 to 32 letters, digits, `-` or `_` (`bad_tag`,
   * `too_many_tags`). Whoever may rename the set may change them, on a personal set too.
   */
  tags?: Array<string> | null | undefined;
  /**
   * Every set is public: changing it needs `sets.edit_any` (staff hiding a set). Personal sets
   * can't be `PRIVATE`; the global set is always listed.
   */
  visibility?: SetVisibility | null | undefined;
};

/** What to change on a webhook; what is left out stays. */
export type UpdateWebhookInput = {
  /** Turning it on again starts its failure count over. */
  enabled?: boolean | null | undefined;
  events?: Array<EventType> | null | undefined;
  url?: string | null | undefined;
};

/**
 * Where in the world an upload came from, by its country. `Unknown` when no country was
 * recorded (uploads from before this was stored, imports, or Cloudflare didn't say).
 */
export type UploadRegion =
  /** Russia, Belarus, Ukraine, Kazakhstan and the other former Soviet states outside the EU. */
  | 'CIS'
  | 'EAST_ASIA'
  | 'EUROPE'
  /** Mexico, Central and South America and the Caribbean. */
  | 'LATIN_AMERICA'
  | 'MIDDLE_EAST_NORTH_AFRICA'
  | 'NORTH_AMERICA'
  | 'OCEANIA'
  /** A country in none of the others (Antarctica and the like). */
  | 'OTHER'
  | 'SOUTHEAST_ASIA'
  | 'SOUTH_ASIA'
  | 'SUB_SAHARAN_AFRICA'
  | 'UNKNOWN';

export type StudioPaintFieldsFragment = { id: string, name: string, kind: PaintKind, angle: number, repeat: boolean, shape: PaintShape, color: string | null, updatedAt: string, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, host: string, ready: boolean, width: number, height: number, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, isStatic: boolean }> } | null };

export type StudioPaintsQueryVariables = Exact<{ [key: string]: never; }>;


export type StudioPaintsQuery = { cosmetics: { paints: Array<{ id: string, name: string, kind: PaintKind, angle: number, repeat: boolean, shape: PaintShape, color: string | null, updatedAt: string, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, host: string, ready: boolean, width: number, height: number, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, isStatic: boolean }> } | null }> } };

export type StudioCreatePaintMutationVariables = Exact<{
  input: PaintInput;
}>;


export type StudioCreatePaintMutation = { createPaint: { id: string, name: string, kind: PaintKind, angle: number, repeat: boolean, shape: PaintShape, color: string | null, updatedAt: string, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, host: string, ready: boolean, width: number, height: number, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, isStatic: boolean }> } | null } };

export type StudioUpdatePaintMutationVariables = Exact<{
  id: string;
  input: PaintInput;
}>;


export type StudioUpdatePaintMutation = { updatePaint: { id: string, name: string, kind: PaintKind, angle: number, repeat: boolean, shape: PaintShape, color: string | null, updatedAt: string, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, host: string, ready: boolean, width: number, height: number, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, isStatic: boolean }> } | null } };

export type StudioCosmeticImageQueryVariables = Exact<{
  id: string;
}>;


export type StudioCosmeticImageQuery = { cosmeticImage: { id: string, host: string, ready: boolean, width: number, height: number, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, isStatic: boolean }> } | null };

export type StudioHistoryQueryVariables = Exact<{ [key: string]: never; }>;


export type StudioHistoryQuery = { paintStudioHistory: string };

export type StudioSaveHistoryMutationVariables = Exact<{
  history: string;
}>;


export type StudioSaveHistoryMutation = { savePaintStudioHistory: boolean };

export type SetDisplayPlatformMutationVariables = Exact<{
  platform: Platform;
}>;


export type SetDisplayPlatformMutation = { setDisplayPlatform: { id: string, displayPlatform: Platform | null } };

export type SignOutEverywhereMutationVariables = Exact<{ [key: string]: never; }>;


export type SignOutEverywhereMutation = { signOutEverywhere: number };

export type UnlinkMutationVariables = Exact<{
  platform: Platform;
}>;


export type UnlinkMutation = { unlinkIdentity: { id: string } };

export type MyNotificationsQueryVariables = Exact<{ [key: string]: never; }>;


export type MyNotificationsQuery = { myNotifications: Array<{ id: string, kind: string, payload: string, createdAt: string, read: boolean }> };

export type NoteEmotesQueryVariables = Exact<{
  ids: Array<string | number> | string | number;
}>;


export type NoteEmotesQuery = { emotes: Array<{ id: string, host: string, animated: boolean, processing: EmoteProcessing, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> }> };

export type MarkReadMutationVariables = Exact<{
  ids?: Array<string> | string | null | undefined;
}>;


export type MarkReadMutation = { markNotificationsRead: number };

export type UnreadCountQueryVariables = Exact<{ [key: string]: never; }>;


export type UnreadCountQuery = { unreadNotificationCount: number };

export type MySessionsQueryVariables = Exact<{ [key: string]: never; }>;


export type MySessionsQuery = { mySessions: Array<{ id: string, kind: SessionKind, device: string, createdAt: string, lastSeenAt: string, expiresAt: string, current: boolean }> };

export type MyConsoleTokenQueryVariables = Exact<{ [key: string]: never; }>;


export type MyConsoleTokenQuery = { myConsoleToken: { id: string, createdAt: string, expiresAt: string } | null };

export type RevokeSessionMutationVariables = Exact<{
  id: string;
}>;


export type RevokeSessionMutation = { revokeSession: boolean };

export type RevokeOtherSessionsMutationVariables = Exact<{ [key: string]: never; }>;


export type RevokeOtherSessionsMutation = { revokeOtherSessions: number };

export type ExportMyDataMutationVariables = Exact<{ [key: string]: never; }>;


export type ExportMyDataMutation = { exportMyData: string };

export type DeleteAccountMutationVariables = Exact<{
  confirm: string;
}>;


export type DeleteAccountMutation = { deleteAccount: boolean };

export type PendingDeletionQueryVariables = Exact<{ [key: string]: never; }>;


export type PendingDeletionQuery = { pendingDeletion: { requestedAt: string, eraseAfter: string, displayName: string | null, avatar: string | null } | null };

export type RestoreAccountMutationVariables = Exact<{ [key: string]: never; }>;


export type RestoreAccountMutation = { restoreAccount: boolean };

export type MyRolesQueryVariables = Exact<{ [key: string]: never; }>;


export type MyRolesQuery = { me: { id: string, roles: Array<{ id: string, name: string, public: boolean, invisible: boolean, color: string | null }> } };

export type MeQueryVariables = Exact<{ [key: string]: never; }>;


export type MeQuery = { me: { id: string, createdAt: string, permissions: Array<string>, displayPlatform: Platform | null, importPromptSeen: boolean, subscribed: boolean, bugReportsBlocked: boolean, avatar: string | null, setSlots: { unlocked: number, max: number, step: number, next: number | null, nextAt: string | null }, identities: Array<{ platform: Platform, platformUserId: string, login: string, displayName: string, avatar: string | null }> } };

export type AccountActivityQueryVariables = Exact<{
  accountId: string;
  before?: string | null | undefined;
  limit?: number | null | undefined;
  filter?: ActivityFilter | null | undefined;
}>;


export type AccountActivityQuery = { accountActivityPage: { next: string | null, entries: Array<{ id: string, kind: ActivityKind, fromName: string | null, toName: string | null, createdAt: string, actor: { id: string, displayName: string, avatar: string | null }, editor: { id: string, displayName: string, avatar: string | null } | null, set: { id: string, name: string } | null, emote: { id: string, name: string, host: string, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badge: { fromId: string | null, fromName: string | null, toId: string | null, toName: string | null } | null, paint: { fromId: string | null, fromName: string | null, toId: string | null, toName: string | null } | null, font: { fromId: string | null, fromName: string | null, toId: string | null, toName: string | null } | null }> } };

export type EmoteActivityQueryVariables = Exact<{
  emoteId: string;
  before?: string | null | undefined;
  limit?: number | null | undefined;
  actorId?: string | null | undefined;
}>;


export type EmoteActivityQuery = { emoteActivityPage: { next: string | null, entries: Array<{ id: string, kind: ActivityKind, fromName: string | null, toName: string | null, createdAt: string, actor: { id: string, displayName: string, avatar: string | null }, set: { id: string, name: string } | null, emote: { id: string, name: string, host: string, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badge: { fromId: string | null, fromName: string | null, toId: string | null, toName: string | null } | null, paint: { fromId: string | null, fromName: string | null, toId: string | null, toName: string | null } | null }> } };

export type AdminEventRowFragment = { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> };

export type AdminEventFieldsFragment = { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number, emotes: Array<{ name: string, emote: { id: string, name: string } }> }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> };

export type AdminEventsQueryVariables = Exact<{
  state?: EventState | null | undefined;
}>;


export type AdminEventsQuery = { events: Array<{ id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> }> };

export type AdminEventQueryVariables = Exact<{
  slug: string;
}>;


export type AdminEventQuery = { event: { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number, emotes: Array<{ name: string, emote: { id: string, name: string } }> }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> } | null };

export type CreateEventMutationVariables = Exact<{
  input: CreateEvent;
}>;


export type CreateEventMutation = { createEvent: { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number, emotes: Array<{ name: string, emote: { id: string, name: string } }> }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> } };

export type UpdateEventMutationVariables = Exact<{
  id: string;
  input: UpdateEvent;
}>;


export type UpdateEventMutation = { updateEvent: { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleId: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, createdAt: string, updatedAt: string, set: { id: string, name: string, capacity: number, slotsUsed: number, emotes: Array<{ name: string, emote: { id: string, name: string } }> }, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, badges: Array<{ id: string, name: string }>, paints: Array<{ id: string, name: string }> } };

export type DeleteEventMutationVariables = Exact<{
  id: string;
}>;


export type DeleteEventMutation = { deleteEvent: boolean };

export type GrantEventSetMutationVariables = Exact<{
  eventId: string;
  accountId: string;
  reason?: string | null | undefined;
}>;


export type GrantEventSetMutation = { grantEventSet: boolean };

export type GrantEventSetListMutationVariables = Exact<{
  eventId: string;
  input: EventListGrant;
}>;


export type GrantEventSetListMutation = { grantEventSetList: { granted: Array<string>, already: Array<string>, notFound: Array<string>, refused: Array<string> } };

export type RevokeEventSetMutationVariables = Exact<{
  eventId: string;
  accountId: string;
  reason?: string | null | undefined;
}>;


export type RevokeEventSetMutation = { revokeEventSet: boolean };

export type RevokeEventEverythingMutationVariables = Exact<{
  eventId: string;
  accountId: string;
  reason?: string | null | undefined;
}>;


export type RevokeEventEverythingMutation = { revokeEventEverything: { set: boolean, badgeIds: Array<string>, paintIds: Array<string> } };

export type EventHoldersQueryVariables = Exact<{
  eventId: string;
  search?: string | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type EventHoldersQuery = { eventHolders: { total: number, items: Array<{ source: EventSetSource, reason: string | null, grantedAt: string, badgeIds: Array<string>, paintIds: Array<string>, account: { id: string, displayName: string }, grantedBy: { id: string, displayName: string } | null }> } };

export type EventGiftGoalFieldsFragment = { id: string, eventId: string, giftsNeeded: number, countsFrom: string, countsUntil: string, note: string | null, reached: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> };

export type EventGiftGoalsQueryVariables = Exact<{
  eventId: string;
}>;


export type EventGiftGoalsQuery = { eventGiftGoals: Array<{ id: string, eventId: string, giftsNeeded: number, countsFrom: string, countsUntil: string, note: string | null, reached: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> }> };

export type CreateEventGiftGoalMutationVariables = Exact<{
  eventId: string;
  input: EventGiftGoalInput;
}>;


export type CreateEventGiftGoalMutation = { createEventGiftGoal: { id: string, eventId: string, giftsNeeded: number, countsFrom: string, countsUntil: string, note: string | null, reached: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type UpdateEventGiftGoalMutationVariables = Exact<{
  id: string;
  input: EventGiftGoalInput;
}>;


export type UpdateEventGiftGoalMutation = { updateEventGiftGoal: { id: string, eventId: string, giftsNeeded: number, countsFrom: string, countsUntil: string, note: string | null, reached: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type DeleteEventGiftGoalMutationVariables = Exact<{
  id: string;
}>;


export type DeleteEventGiftGoalMutation = { deleteEventGiftGoal: boolean };

export type UserQueryVariables = Exact<{
  platform: Platform;
  login: string;
}>;


export type UserQuery = { channelByLogin: { platform: Platform, platformChannelId: string, login: string, account: { id: string, displayName: string, avatar: string | null } } | null };

export type UserDetailsQueryVariables = Exact<{
  accountId: string;
  status: boolean;
  roles: boolean;
}>;


export type UserDetailsQuery = { accountStatus?: { uploadsBlocked: boolean, ticketsBlocked: boolean, bugReportsBlocked: boolean, blocked: boolean, uploadsBlockedUntil: string | null, ticketsBlockedUntil: string | null, bugReportsBlockedUntil: string | null, blockedUntil: string | null }, accountRoles?: Array<{ id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean }> };

export type AccountPermissionsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountPermissionsQuery = { accountPermissions: Array<{ permission: string, granted: boolean, effect: PermissionEffect | null, roleId: string | null, roleName: string | null, owner: boolean }> };

export type AllRolesQueryVariables = Exact<{ [key: string]: never; }>;


export type AllRolesQuery = { roles: Array<{ id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean }> };

export type PlaceRestrictionMutationVariables = Exact<{
  accountId: string;
  input: RestrictionInput;
}>;


export type PlaceRestrictionMutation = { placeRestriction: { uploadsBlocked: boolean, ticketsBlocked: boolean, bugReportsBlocked: boolean, blocked: boolean, uploadsBlockedUntil: string | null, ticketsBlockedUntil: string | null, bugReportsBlockedUntil: string | null, blockedUntil: string | null } };

export type LiftRestrictionMutationVariables = Exact<{
  accountId: string;
  kind: RestrictionKind;
  reason?: string | null | undefined;
}>;


export type LiftRestrictionMutation = { liftRestriction: { uploadsBlocked: boolean, ticketsBlocked: boolean, bugReportsBlocked: boolean, blocked: boolean, uploadsBlockedUntil: string | null, ticketsBlockedUntil: string | null, bugReportsBlockedUntil: string | null, blockedUntil: string | null } };

export type AccountRestrictionsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountRestrictionsQuery = { accountRestrictions: Array<{ id: string, kind: RestrictionKind, reason: string | null, endsAt: string | null, createdBy: string | null, createdAt: string, liftedAt: string | null, liftedBy: string | null, active: boolean }> };

export type AssignRoleMutationVariables = Exact<{
  accountId: string;
  roleId: string;
}>;


export type AssignRoleMutation = { assignRole: boolean };

export type UnassignRoleMutationVariables = Exact<{
  accountId: string;
  roleId: string;
}>;


export type UnassignRoleMutation = { unassignRole: boolean };

export type StartAvifBackfillMutationVariables = Exact<{ [key: string]: never; }>;


export type StartAvifBackfillMutation = { startAvifBackfill: string };

export type AuditQueryVariables = Exact<{
  targetKind?: string | null | undefined;
  targetId?: string | null | undefined;
  actorId?: string | null | undefined;
  action?: string | null | undefined;
  actions?: Array<string> | string | null | undefined;
  since?: string | null | undefined;
  until?: string | null | undefined;
  before?: string | null | undefined;
  limit?: number | null | undefined;
}>;


export type AuditQuery = { auditLog: Array<{ id: string, actorId: string | null, action: string, targetKind: string, targetId: string, before: string | null, after: string | null, createdAt: string }> };

export type AvatarFilesFragment = { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> };

export type AvatarPictureFieldsFragment = { id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } };

export type MyAvatarsFieldsFragment = { subscribed: boolean, currentId: string | null, animated: boolean, fallbackPlatform: Platform | null, fallbackAvatar: string | null, blocked: { until: string | null } | null, limits: { maxBytes: number, maxSide: number, maxFrames: number, maxDurationMs: number, history: number, uploadsPerHour: number }, pictures: Array<{ id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } }> };

export type MyAvatarsQueryVariables = Exact<{ [key: string]: never; }>;


export type MyAvatarsQuery = { myAvatars: { subscribed: boolean, currentId: string | null, animated: boolean, fallbackPlatform: Platform | null, fallbackAvatar: string | null, blocked: { until: string | null } | null, limits: { maxBytes: number, maxSide: number, maxFrames: number, maxDurationMs: number, history: number, uploadsPerHour: number }, pictures: Array<{ id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } }> } };

export type SetAvatarMutationVariables = Exact<{
  id?: string | null | undefined;
}>;


export type SetAvatarMutation = { setAvatar: { subscribed: boolean, currentId: string | null, animated: boolean, fallbackPlatform: Platform | null, fallbackAvatar: string | null, blocked: { until: string | null } | null, limits: { maxBytes: number, maxSide: number, maxFrames: number, maxDurationMs: number, history: number, uploadsPerHour: number }, pictures: Array<{ id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } }> } };

export type SetAvatarAnimatedMutationVariables = Exact<{
  animated: boolean;
}>;


export type SetAvatarAnimatedMutation = { setAvatarAnimated: { subscribed: boolean, currentId: string | null, animated: boolean, fallbackPlatform: Platform | null, fallbackAvatar: string | null, blocked: { until: string | null } | null, limits: { maxBytes: number, maxSide: number, maxFrames: number, maxDurationMs: number, history: number, uploadsPerHour: number }, pictures: Array<{ id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } }> } };

export type DeleteAvatarMutationVariables = Exact<{
  id: string;
}>;


export type DeleteAvatarMutation = { deleteAvatar: { subscribed: boolean, currentId: string | null, animated: boolean, fallbackPlatform: Platform | null, fallbackAvatar: string | null, blocked: { until: string | null } | null, limits: { maxBytes: number, maxSide: number, maxFrames: number, maxDurationMs: number, history: number, uploadsPerHour: number }, pictures: Array<{ id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } }> } };

export type AdminAvatarFieldsFragment = { shown: boolean, pictures: number, current: { id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null };

export type AccountAvatarQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountAvatarQuery = { accountAvatar: { shown: boolean, pictures: number, current: { id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type RemoveAccountAvatarMutationVariables = Exact<{
  accountId: string;
  reason: string;
}>;


export type RemoveAccountAvatarMutation = { removeAccountAvatar: boolean };

export type RestrictAvatarUploadsMutationVariables = Exact<{
  accountId: string;
  reason: string;
  until?: string | null | undefined;
  removeCurrent?: boolean | null | undefined;
}>;


export type RestrictAvatarUploadsMutation = { restrictAvatarUploads: { shown: boolean, pictures: number, current: { id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type LiftAvatarRestrictionMutationVariables = Exact<{
  accountId: string;
}>;


export type LiftAvatarRestrictionMutation = { liftAvatarRestriction: { shown: boolean, pictures: number, current: { id: string, state: AvatarState, error: string | null, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type BlockedPicturesQueryVariables = Exact<{ [key: string]: never; }>;


export type BlockedPicturesQuery = { blockedPictures: { total: number, items: Array<{ sha256: string, createdAt: string, createdBy: { id: string, displayName: string } | null }> } };

export type LiftPictureBlockMutationVariables = Exact<{
  sha256: string;
}>;


export type LiftPictureBlockMutation = { liftPictureBlock: boolean };

export type BugReportFieldsFragment = { id: string, summary: string, details: string, page: string, client: string, status: BugReportStatus, priority: BugReportPriority | null, createdAt: string, updatedAt: string, doneAt: string | null, reporter: { id: string, displayName: string, avatar: string | null } | null, assignee: { id: string, displayName: string, avatar: string | null } | null };

export type ReportBugMutationVariables = Exact<{
  input: BugReportInput;
}>;


export type ReportBugMutation = { reportBug: { id: string } };

export type BugReportsQueryVariables = Exact<{
  page: number;
  perPage: number;
  filter?: BugReportFilter | null | undefined;
}>;


export type BugReportsQuery = { bugReports: { total: number, page: number, perPage: number, items: Array<{ id: string, summary: string, details: string, page: string, client: string, status: BugReportStatus, priority: BugReportPriority | null, createdAt: string, updatedAt: string, doneAt: string | null, reporter: { id: string, displayName: string, avatar: string | null } | null, assignee: { id: string, displayName: string, avatar: string | null } | null }> } };

export type BugReportQueryVariables = Exact<{
  id: string;
}>;


export type BugReportQuery = { bugReport: { id: string, summary: string, details: string, page: string, client: string, status: BugReportStatus, priority: BugReportPriority | null, createdAt: string, updatedAt: string, doneAt: string | null, reporter: { id: string, displayName: string, avatar: string | null } | null, assignee: { id: string, displayName: string, avatar: string | null } | null } | null };

export type BugReportCountsQueryVariables = Exact<{ [key: string]: never; }>;


export type BugReportCountsQuery = { bugReportCounts: { open: number, inProgress: number, done: number, closed: number, mine: number } };

export type BugAssigneesQueryVariables = Exact<{ [key: string]: never; }>;


export type BugAssigneesQuery = { bugAssignees: Array<{ id: string, displayName: string, avatar: string | null }> };

export type UpdateBugReportMutationVariables = Exact<{
  id: string;
  input: BugReportUpdate;
}>;


export type UpdateBugReportMutation = { updateBugReport: { id: string, summary: string, details: string, page: string, client: string, status: BugReportStatus, priority: BugReportPriority | null, createdAt: string, updatedAt: string, doneAt: string | null, reporter: { id: string, displayName: string, avatar: string | null } | null, assignee: { id: string, displayName: string, avatar: string | null } | null } };

export type CampaignFieldsFragment = { id: string, name: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, repeat: CampaignRepeat, enabled: boolean, startsAt: string, endsAt: string | null, note: string | null, active: boolean, triggered: number, started: number, claimed: number, createdAt: string, updatedAt: string };

export type CampaignsQueryVariables = Exact<{ [key: string]: never; }>;


export type CampaignsQuery = { campaigns: Array<{ id: string, name: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, repeat: CampaignRepeat, enabled: boolean, startsAt: string, endsAt: string | null, note: string | null, active: boolean, triggered: number, started: number, claimed: number, createdAt: string, updatedAt: string }> };

export type CreateCampaignMutationVariables = Exact<{
  input: CampaignInput;
}>;


export type CreateCampaignMutation = { createCampaign: { id: string, name: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, repeat: CampaignRepeat, enabled: boolean, startsAt: string, endsAt: string | null, note: string | null, active: boolean, triggered: number, started: number, claimed: number, createdAt: string, updatedAt: string } };

export type UpdateCampaignMutationVariables = Exact<{
  id: string;
  input: CampaignInput;
}>;


export type UpdateCampaignMutation = { updateCampaign: { id: string, name: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, repeat: CampaignRepeat, enabled: boolean, startsAt: string, endsAt: string | null, note: string | null, active: boolean, triggered: number, started: number, claimed: number, createdAt: string, updatedAt: string } };

export type DeleteCampaignMutationVariables = Exact<{
  id: string;
}>;


export type DeleteCampaignMutation = { deleteCampaign: boolean };

export type CampaignOfferFieldsFragment = { campaignId: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, endsAt: string | null, state: CampaignOfferState, dismissed: boolean, reason: string | null, claimedAt: string | null, trialStartsAt: string | null, moves: boolean, firstPaymentAt: string | null };

export type MyCampaignOffersQueryVariables = Exact<{ [key: string]: never; }>;


export type MyCampaignOffersQuery = { myCampaignOffers: Array<{ campaignId: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, endsAt: string | null, state: CampaignOfferState, dismissed: boolean, reason: string | null, claimedAt: string | null, trialStartsAt: string | null, moves: boolean, firstPaymentAt: string | null }> };

export type ClaimCampaignOfferMutationVariables = Exact<{
  campaignId: string;
}>;


export type ClaimCampaignOfferMutation = { claimCampaignOffer: { offer: { campaignId: string, title: string, body: string | null, trigger: CampaignTrigger, reward: CampaignReward, trialDays: number, autoRenew: boolean, endsAt: string | null, state: CampaignOfferState, dismissed: boolean, reason: string | null, claimedAt: string | null, trialStartsAt: string | null, moves: boolean, firstPaymentAt: string | null }, checkout: { transactionId: string, checkoutUrl: string, provider: string } | null } };

export type DismissCampaignOfferMutationVariables = Exact<{
  campaignId: string;
}>;


export type DismissCampaignOfferMutation = { dismissCampaignOffer: boolean };

export type CampaignRuleFieldsFragment = { id: string, name: string, event: string, enabled: boolean, oncePerAccount: boolean, startsAt: string | null, endsAt: string | null, givesCampaignId: string | null, givesTrigger: CampaignTrigger | null, json: string, fired: number, lastFiredAt: string | null, createdAt: string, updatedAt: string };

export type CampaignRulesQueryVariables = Exact<{ [key: string]: never; }>;


export type CampaignRulesQuery = { campaignRules: Array<{ id: string, name: string, event: string, enabled: boolean, oncePerAccount: boolean, startsAt: string | null, endsAt: string | null, givesCampaignId: string | null, givesTrigger: CampaignTrigger | null, json: string, fired: number, lastFiredAt: string | null, createdAt: string, updatedAt: string }> };

export type CampaignRuleCatalogQueryVariables = Exact<{ [key: string]: never; }>;


export type CampaignRuleCatalogQuery = { campaignRuleCatalog: { version: number, events: Array<{ name: string, description: string, template: string, fields: Array<{ name: string, kind: FieldKind, description: string, ops: Array<string>, values: Array<string> }> }> } };

export type ValidateCampaignRuleQueryVariables = Exact<{
  json: string;
}>;


export type ValidateCampaignRuleQuery = { validateCampaignRule: { ok: boolean, json: string | null, notes: Array<string>, problems: Array<{ path: string, message: string }> } };

export type ImportCampaignRuleMutationVariables = Exact<{
  json: string;
}>;


export type ImportCampaignRuleMutation = { importCampaignRule: { id: string, name: string, event: string, enabled: boolean, oncePerAccount: boolean, startsAt: string | null, endsAt: string | null, givesCampaignId: string | null, givesTrigger: CampaignTrigger | null, json: string, fired: number, lastFiredAt: string | null, createdAt: string, updatedAt: string } };

export type SetCampaignRuleEnabledMutationVariables = Exact<{
  id: string;
  enabled: boolean;
}>;


export type SetCampaignRuleEnabledMutation = { setCampaignRuleEnabled: { id: string, name: string, event: string, enabled: boolean, oncePerAccount: boolean, startsAt: string | null, endsAt: string | null, givesCampaignId: string | null, givesTrigger: CampaignTrigger | null, json: string, fired: number, lastFiredAt: string | null, createdAt: string, updatedAt: string } };

export type DeleteCampaignRuleMutationVariables = Exact<{
  id: string;
}>;


export type DeleteCampaignRuleMutation = { deleteCampaignRule: boolean };

export type ChannelQueryVariables = Exact<{
  platform: Platform;
  login: string;
}>;


export type ChannelQuery = { channelByLogin: { platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, separateSets: boolean, allowPersonalEmotes: boolean, account: { id: string, displayName: string, avatar: string | null } } | null };

export type ChannelActivatableSetsQueryVariables = Exact<{
  platform: Platform;
  id: string;
}>;


export type ChannelActivatableSetsQuery = { channelActivatableSets: Array<{ account: { id: string, displayName: string, avatar: string | null }, sets: Array<{ id: string, name: string, visibility: SetVisibility, capacity: number, slotsUsed: number }> }> };

export type CosmeticImageFieldsFragment = { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> };

export type BadgeFieldsFragment = { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } };

export type PaintFieldsFragment = { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null };

export type CosmeticsQueryVariables = Exact<{ [key: string]: never; }>;


export type CosmeticsQuery = { cosmetics: { badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }>, fonts: Array<{ id: string, name: string, url: string }> } };

export type UserCosmeticsQueryVariables = Exact<{
  platform: Platform;
  userIds: Array<string> | string;
}>;


export type UserCosmeticsQuery = { userCosmetics: Array<{ platformUserId: string, badgeId: string | null, paintId: string | null, fontId: string | null }> };

export type AccountCosmeticsQueryVariables = Exact<{
  accountIds: Array<string> | string;
}>;


export type AccountCosmeticsQuery = { accountCosmetics: Array<{ accountId: string, fontId: string | null, nameColor: string | null, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> };

export type AccountProfileQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountProfileQuery = { accountProfile: { roleColor: string | null, createdAt: string, account: { id: string, displayName: string, avatar: string | null, avatarCustom: { animated: boolean } | null }, identities: Array<{ platform: Platform, login: string, displayName: string, platformUserId: string | null }>, roles: Array<{ id: string, name: string, color: string | null }>, activeSets: Array<{ platform: Platform, login: string, setId: string, setName: string }>, editors: Array<{ id: string, displayName: string, avatar: string | null }> } | null };

export type CosmeticCollectionQueryVariables = Exact<{
  accountId: string;
}>;


export type CosmeticCollectionQuery = { cosmeticCollection: { accountId: string, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> } };

export type MyCosmeticsQueryVariables = Exact<{
  accountId?: string | null | undefined;
}>;


export type MyCosmeticsQuery = { myCosmetics: { badgeId: string | null, paintId: string | null, fontId: string | null, canUseFonts: boolean, subscribed: boolean, subscriptionEndsAt: string | null, lockedBadgeIds: Array<string>, lockedPaintIds: Array<string>, rewardBadgeIds: Array<string>, rewardPaintIds: Array<string>, account: { id: string, displayName: string, avatar: string | null }, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> } };

export type SelectBadgeMutationVariables = Exact<{
  badgeId?: string | null | undefined;
  ownerId?: string | null | undefined;
}>;


export type SelectBadgeMutation = { selectCosmetics: { badgeId: string | null, paintId: string | null } };

export type SelectPaintMutationVariables = Exact<{
  paintId?: string | null | undefined;
  ownerId?: string | null | undefined;
}>;


export type SelectPaintMutation = { selectCosmetics: { badgeId: string | null, paintId: string | null } };

export type SelectFontMutationVariables = Exact<{
  fontId?: string | null | undefined;
  ownerId?: string | null | undefined;
}>;


export type SelectFontMutation = { selectCosmetics: { fontId: string | null } };

export type CosmeticImageQueryVariables = Exact<{
  id: string;
}>;


export type CosmeticImageQuery = { cosmeticImage: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null };

export type CosmeticCountsQueryVariables = Exact<{ [key: string]: never; }>;


export type CosmeticCountsQuery = { cosmeticCounts: { badges: Array<{ id: string, owners: number }>, paints: Array<{ id: string, owners: number }> } };

export type EntitlementsQueryVariables = Exact<{
  kind: CosmeticKind;
  accountId?: string | null | undefined;
  cosmeticId?: string | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type EntitlementsQuery = { cosmeticEntitlements: { total: number, items: Array<{ kind: CosmeticKind, cosmeticId: string, source: EntitlementSource, reason: string | null, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null }> } };

export type CreateBadgeMutationVariables = Exact<{
  input: CreateBadgeInput;
}>;


export type CreateBadgeMutation = { createBadge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } };

export type UpdateBadgeMutationVariables = Exact<{
  id: string;
  input: UpdateBadgeInput;
}>;


export type UpdateBadgeMutation = { updateBadge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } };

export type BadgeSiteNamesQueryVariables = Exact<{ [key: string]: never; }>;


export type BadgeSiteNamesQuery = { badgeSiteNames: Array<{ badgeId: string, siteName: string }> };

export type SetBadgeSiteNameMutationVariables = Exact<{
  badgeId: string;
  siteName?: string | null | undefined;
}>;


export type SetBadgeSiteNameMutation = { setBadgeSiteName: { badgeId: string, siteName: string } | null };

export type RemakeCosmeticImageMutationVariables = Exact<{
  id: string;
}>;


export type RemakeCosmeticImageMutation = { remakeCosmeticImage: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } };

export type DeleteBadgeMutationVariables = Exact<{
  id: string;
}>;


export type DeleteBadgeMutation = { deleteBadge: boolean };

export type SetCosmeticRequiresSubscriptionMutationVariables = Exact<{
  kind: CosmeticKind;
  id: string;
  required: boolean;
}>;


export type SetCosmeticRequiresSubscriptionMutation = { setCosmeticRequiresSubscription: boolean };

export type DeletePaintMutationVariables = Exact<{
  id: string;
}>;


export type DeletePaintMutation = { deletePaint: boolean };

export type GrantCosmeticMutationVariables = Exact<{
  input: GrantCosmeticInput;
}>;


export type GrantCosmeticMutation = { grantCosmetic: { cosmeticId: string } };

export type RevokeCosmeticMutationVariables = Exact<{
  accountId: string;
  kind: CosmeticKind;
  cosmeticId: string;
  reason?: string | null | undefined;
}>;


export type RevokeCosmeticMutation = { revokeCosmetic: boolean };

export type AccountAllCosmeticsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountAllCosmeticsQuery = { accountAllCosmetics: { accountId: string, enabled: boolean, since: string | null, by: string | null } };

export type SetAllCosmeticsMutationVariables = Exact<{
  accountId: string;
  enabled: boolean;
}>;


export type SetAllCosmeticsMutation = { setAllCosmetics: { accountId: string, enabled: boolean, since: string | null, by: string | null } };

export type DeckCosmeticsFieldsFragment = { available: boolean, twitchId: string | null, picked: string | null, shown: Array<string>, badges: Array<{ id: string, title: string, number: number | null, animated: boolean, images: Array<{ size: number, url: string }>, animatedImages: Array<{ size: number, url: string }> }>, plus: { active: boolean, status: string, shown: boolean, live: Array<{ size: number, url: string }> } };

export type MyDeckCosmeticsQueryVariables = Exact<{
  twitchId?: string | null | undefined;
}>;


export type MyDeckCosmeticsQuery = { myDeckCosmetics: { available: boolean, twitchId: string | null, picked: string | null, shown: Array<string>, badges: Array<{ id: string, title: string, number: number | null, animated: boolean, images: Array<{ size: number, url: string }>, animatedImages: Array<{ size: number, url: string }> }>, plus: { active: boolean, status: string, shown: boolean, live: Array<{ size: number, url: string }> } } };

export type PickDeckBadgeMutationVariables = Exact<{
  twitchId: string;
  badge?: string | null | undefined;
}>;


export type PickDeckBadgeMutation = { pickDeckBadge: { available: boolean, twitchId: string | null, picked: string | null, shown: Array<string>, badges: Array<{ id: string, title: string, number: number | null, animated: boolean, images: Array<{ size: number, url: string }>, animatedImages: Array<{ size: number, url: string }> }>, plus: { active: boolean, status: string, shown: boolean, live: Array<{ size: number, url: string }> } } };

export type StaffDeveloperAppFieldsFragment = { id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null };

export type DeveloperAppsQueryVariables = Exact<{
  page: number;
  perPage: number;
  filter?: DeveloperAppFilter | null | undefined;
  sort: DeveloperAppSort;
}>;


export type DeveloperAppsQuery = { developerApps: { total: number, page: number, perPage: number, items: Array<{ id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null }> } };

export type DeveloperAppQueryVariables = Exact<{
  id: string;
}>;


export type DeveloperAppQuery = { developerApp: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null } | null };

export type DeveloperAppStatsQueryVariables = Exact<{
  id: string;
  days: number;
}>;


export type DeveloperAppStatsQuery = { developerAppStats: { users: number, sessions: number, activeWeek: number, activeMonth: number, countedFrom: string, days: Array<{ day: string, requests: number, signIns: number, refused: number }>, scopes: Array<{ scope: string, users: number, uses: number }> } | null };

export type RevokeDeveloperAppMutationVariables = Exact<{
  id: string;
  reason?: string | null | undefined;
}>;


export type RevokeDeveloperAppMutation = { revokeDeveloperApp: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null } };

export type RestoreDeveloperAppMutationVariables = Exact<{
  id: string;
}>;


export type RestoreDeveloperAppMutation = { restoreDeveloperApp: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null } };

export type SetDeveloperAppScopesMutationVariables = Exact<{
  id: string;
  scopes: Array<string> | string;
}>;


export type SetDeveloperAppScopesMutation = { setDeveloperAppScopes: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, status: DeveloperAppStatus, scopes: Array<string>, blockedScopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, lastUsedAt: string | null, users: number, revokedAt: string | null, revokedReason: string | null, owner: { id: string, displayName: string, avatar: string | null } | null, revokedBy: { id: string, displayName: string } | null } };

export type MyApiKeysQueryVariables = Exact<{ [key: string]: never; }>;


export type MyApiKeysQuery = { myApiKeys: Array<{ id: string, name: string, prefix: string, createdAt: string, lastUsedAt: string | null, usage: Array<{ day: string, requests: number }> }> };

export type CreateApiKeyMutationVariables = Exact<{
  name: string;
}>;


export type CreateApiKeyMutation = { createApiKey: { key: string, apiKey: { id: string, name: string, prefix: string, createdAt: string, lastUsedAt: string | null, usage: Array<{ day: string, requests: number }> } } };

export type RevokeApiKeyMutationVariables = Exact<{
  id: string;
}>;


export type RevokeApiKeyMutation = { revokeApiKey: boolean };

export type DeveloperAppFieldsFragment = { id: string, clientId: string, name: string, description: string | null, homepage: string | null, scopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, revokedAt: string | null, revokedReason: string | null, blockedScopes: Array<string> };

export type MyAppsQueryVariables = Exact<{ [key: string]: never; }>;


export type MyAppsQuery = { myApps: Array<{ id: string, clientId: string, name: string, description: string | null, homepage: string | null, scopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, revokedAt: string | null, revokedReason: string | null, blockedScopes: Array<string> }> };

export type CreateAppMutationVariables = Exact<{
  input: DeveloperAppInput;
}>;


export type CreateAppMutation = { createApp: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, scopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, revokedAt: string | null, revokedReason: string | null, blockedScopes: Array<string> } };

export type UpdateAppMutationVariables = Exact<{
  id: string;
  input: DeveloperAppInput;
}>;


export type UpdateAppMutation = { updateApp: { id: string, clientId: string, name: string, description: string | null, homepage: string | null, scopes: Array<string>, deviceSignIn: boolean, redirectPath: string | null, redirectUris: Array<string>, createdAt: string, updatedAt: string, revokedAt: string | null, revokedReason: string | null, blockedScopes: Array<string> } };

export type DeleteAppMutationVariables = Exact<{
  id: string;
}>;


export type DeleteAppMutation = { deleteApp: boolean };

export type WebhookFieldsFragment = { id: string, url: string, events: Array<EventType>, enabled: boolean, disabledReason: string | null, failedDeliveries: number, createdAt: string };

export type ChannelWebhooksQueryVariables = Exact<{
  platform: Platform;
  id: string;
}>;


export type ChannelWebhooksQuery = { channelWebhooks: Array<{ id: string, url: string, events: Array<EventType>, enabled: boolean, disabledReason: string | null, failedDeliveries: number, createdAt: string }> };

export type CreateWebhookMutationVariables = Exact<{
  platform: Platform;
  id: string;
  input: CreateWebhookInput;
}>;


export type CreateWebhookMutation = { createWebhook: { secret: string, webhook: { id: string, url: string, events: Array<EventType>, enabled: boolean, disabledReason: string | null, failedDeliveries: number, createdAt: string } } };

export type UpdateWebhookMutationVariables = Exact<{
  id: string;
  input: UpdateWebhookInput;
}>;


export type UpdateWebhookMutation = { updateWebhook: { id: string, url: string, events: Array<EventType>, enabled: boolean, disabledReason: string | null, failedDeliveries: number, createdAt: string } };

export type DeleteWebhookMutationVariables = Exact<{
  id: string;
}>;


export type DeleteWebhookMutation = { deleteWebhook: boolean };

export type RotateWebhookSecretMutationVariables = Exact<{
  id: string;
}>;


export type RotateWebhookSecretMutation = { rotateWebhookSecret: { secret: string, webhook: { id: string, url: string, events: Array<EventType>, enabled: boolean, disabledReason: string | null, failedDeliveries: number, createdAt: string } } };

export type TestWebhookMutationVariables = Exact<{
  id: string;
}>;


export type TestWebhookMutation = { testWebhook: { id: string, state: string } };

export type WebhookDeliveriesQueryVariables = Exact<{
  id: string;
}>;


export type WebhookDeliveriesQuery = { webhookDeliveries: Array<{ id: string, eventType: string, eventId: string | null, state: string, attempts: number, responseStatus: number | null, error: string | null, durationMs: number | null, createdAt: string, finishedAt: string | null }> };

export type AccountEditorFieldsFragment = { permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null };

export type EditorsQueryVariables = Exact<{ [key: string]: never; }>;


export type EditorsQuery = { accountEditors: Array<{ permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null }>, editorOf: Array<{ permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null } }>, mySets: Array<{ id: string, name: string, kind: SetKind, owner: { id: string } | null }> };

export type AddAccountEditorMutationVariables = Exact<{
  input: AddAccountEditorInput;
}>;


export type AddAccountEditorMutation = { addAccountEditor: { permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null } };

export type UpdateAccountEditorMutationVariables = Exact<{
  ownerId?: string | null | undefined;
  accountId: string;
  permissions: Array<EditorPermission> | EditorPermission;
  setIds?: Array<string> | string | null | undefined;
}>;


export type UpdateAccountEditorMutation = { updateAccountEditor: { permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null } };

export type RemoveAccountEditorMutationVariables = Exact<{
  ownerId?: string | null | undefined;
  accountId: string;
}>;


export type RemoveAccountEditorMutation = { removeAccountEditor: boolean };

export type ReportEmoteMutationVariables = Exact<{
  id: string;
  reason: string;
}>;


export type ReportEmoteMutation = { reportEmote: { id: string } };

export type MySetNamesQueryVariables = Exact<{ [key: string]: never; }>;


export type MySetNamesQuery = { mySets: Array<{ id: string, name: string, kind: SetKind, emotes: Array<{ name: string, emote: { id: string } }> }> };

export type SearchByOwnerQueryVariables = Exact<{
  owner: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
  sort?: EmoteSort | null | undefined;
  after?: string | null | undefined;
}>;


export type SearchByOwnerQuery = { searchEmotes: { total: number, page: number, perPage: number, next: string | null, items: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type AdminAccountQueryVariables = Exact<{
  accountId: string;
}>;


export type AdminAccountQuery = { adminAccount: { id: string, displayName: string, avatar: string | null, createdAt: string, uploadsBlocked: boolean, ticketsBlocked: boolean, bugReportsBlocked: boolean, blocked: boolean, uploadsBlockedUntil: string | null, ticketsBlockedUntil: string | null, bugReportsBlockedUntil: string | null, blockedUntil: string | null, identities: Array<{ platform: Platform, platformUserId: string, login: string, displayName: string, avatar: string | null }> } };

export type TransferEmoteMutationVariables = Exact<{
  id: string;
  toAccountId: string;
}>;


export type TransferEmoteMutation = { transferEmote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } };

export type AccountEmotesQueryVariables = Exact<{
  accountId: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
  after?: string | null | undefined;
}>;


export type AccountEmotesQuery = { accountEmotes: { total: number, next: string | null, items: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type AccountReportsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountReportsQuery = { accountReports: { about: Array<{ id: string, kind: ReportKind, reason: string, reporterId: string | null, state: ReportState, resolution: string | null, createdAt: string, resolvedAt: string | null, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, picture: { sha256: string, current: boolean, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, picture: { id: string, state: AvatarState, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } } | null, offlineScreen: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null }>, by: Array<{ id: string, kind: ReportKind, reason: string, reporterId: string | null, state: ReportState, resolution: string | null, createdAt: string, resolvedAt: string | null, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, picture: { sha256: string, current: boolean, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, picture: { id: string, state: AvatarState, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } } | null, offlineScreen: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null }> } };

export type PublicAccountQueryVariables = Exact<{
  id: string;
}>;


export type PublicAccountQuery = { account: { id: string, displayName: string, avatar: string | null } | null };

export type EmoteChannelsQueryVariables = Exact<{
  id: string;
  limit?: number | null | undefined;
  offset?: number | null | undefined;
}>;


export type EmoteChannelsQuery = { emoteChannels: Array<{ platform: Platform, login: string, account: { id: string, displayName: string, avatar: string | null } }> };

export type RestoreEmoteMutationVariables = Exact<{
  id: string;
}>;


export type RestoreEmoteMutation = { restoreEmote: { id: string, name: string } };

export type EmoteChannelUsesQueryVariables = Exact<{
  id: string;
  limit?: number | null | undefined;
  offset?: number | null | undefined;
}>;


export type EmoteChannelUsesQuery = { emoteChannelUses: Array<{ setId: string, setName: string, alias: string, aliases: Array<string>, addedAt: string, channel: { platform: Platform, login: string, account: { id: string, displayName: string, avatar: string | null } }, others: Array<{ setId: string, setName: string, alias: string, aliases: Array<string>, channel: { platform: Platform, login: string } }> }> };

export type EmoteLifecycleQueryVariables = Exact<{
  emoteId: string;
  before?: string | null | undefined;
  limit?: number | null | undefined;
}>;


export type EmoteLifecycleQuery = { emoteLifecycle: { next: string | null, entries: Array<{ id: string, kind: EmoteLifecycleKind, at: string, detail: string | null, previous: string | null, actor: { id: string, displayName: string, avatar: string | null } | null }> } };

export type EmoteReviewApprovalsMutationVariables = Exact<{
  ids: Array<string> | string;
  input: ApprovalsInput;
  seen?: Array<SeenEmote> | SeenEmote | null | undefined;
  idempotencyKey?: string | null | undefined;
}>;


export type EmoteReviewApprovalsMutation = { reviewApprovals: { done: Array<string>, failed: Array<{ id: string, code: string, message: string }> } };

export type RequestEmoteListingMutationVariables = Exact<{
  id: string;
}>;


export type RequestEmoteListingMutation = { requestEmoteListing: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } };

export type EmoteMergePreviewQueryVariables = Exact<{
  id: string;
  intoId: string;
}>;


export type EmoteMergePreviewQuery = { emoteMergePreview: { followed: boolean, moves: number, dropped: number, source: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }, target: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }, collapses: Array<{ setId: string, setName: string, keptName: string, droppedName: string }> } };

export type MergeEmoteMutationVariables = Exact<{
  id: string;
  intoId: string;
}>;


export type MergeEmoteMutation = { mergeEmote: { sourceId: string, moved: number, dropped: number, target: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }, collapsed: Array<{ setId: string, setName: string, keptName: string, droppedName: string }> } };

export type EmoteSlotRulesQueryVariables = Exact<{ [key: string]: never; }>;


export type EmoteSlotRulesQuery = { emoteSlotSettings: { base: number, step: number, max: number } };

export type EmoteSlotSettingsQueryVariables = Exact<{ [key: string]: never; }>;


export type EmoteSlotSettingsQuery = { emoteSlotSettings: { base: number, step: number, max: number, updatedAt: string | null, updatedBy: { id: string, displayName: string } | null } };

export type EmoteSlotPreviewQueryVariables = Exact<{
  input: EmoteSlotSettingsInput;
}>;


export type EmoteSlotPreviewQuery = { emoteSlotPreview: { accounts: number, sets: number, kept: number } };

export type SetEmoteSlotSettingsMutationVariables = Exact<{
  input: EmoteSlotSettingsInput;
}>;


export type SetEmoteSlotSettingsMutation = { setEmoteSlotSettings: { accounts: number | null, sets: number | null, settings: { base: number, step: number, max: number, updatedAt: string | null, updatedBy: { id: string, displayName: string } | null } } };

export type EmoteFieldsFragment = { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> };

export type SearchQueryVariables = Exact<{
  query: string;
  animated?: boolean | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
  sort?: EmoteSort | null | undefined;
  flags?: Array<EmoteFlag> | EmoteFlag | null | undefined;
  tags?: Array<string> | string | null | undefined;
  exact?: boolean | null | undefined;
  window?: TrendingWindow | null | undefined;
  after?: string | null | undefined;
  includeDeleted?: boolean | null | undefined;
}>;


export type SearchQuery = { searchEmotes: { total: number, page: number, perPage: number, next: string | null, items: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type FindPeopleQueryVariables = Exact<{
  query: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
  after?: string | null | undefined;
}>;


export type FindPeopleQuery = { searchAccounts: { total: number, page: number, perPage: number, next: string | null, items: Array<{ account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> } };

export type EmoteQueryVariables = Exact<{
  id: string;
}>;


export type EmoteQuery = { emote: { mergedInto: string | null, id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, deleted: { at: string, restorableUntil: string, by: { id: string, displayName: string, avatar: string | null } | null } | null, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null };

export type EmoteTrendingQueryVariables = Exact<{
  id: string;
  window?: TrendingWindow | null | undefined;
}>;


export type EmoteTrendingQuery = { emoteTrending: { rank: number, channels: number, window: TrendingWindow } | null };

export type EventPageQueryVariables = Exact<{
  slug: string;
}>;


export type EventPageQuery = { event: { id: string, slug: string, title: string, description: string, state: EventState, claimFrom: string | null, claimUntil: string | null, claimRoleName: string | null, claimOpen: boolean, holderCount: number, held: boolean | null, banner: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null, set: { id: string, name: string, capacity: number, emotes: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> }, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }>, giftGoals: Array<{ giftsNeeded: number, countsFrom: string, countsUntil: string, cosmetics: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> }> } | null };

export type MyEventGiftProgressQueryVariables = Exact<{
  eventId: string;
}>;


export type MyEventGiftProgressQuery = { myEventGiftProgress: { gifts: number, goals: Array<{ goalId: string, giftsNeeded: number, gifts: number, reached: boolean }> } };

export type AccountEventSetsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountEventSetsQuery = { accountEventSets: Array<{ source: EventSetSource, earnedAt: string, event: { id: string, slug: string, title: string, state: EventState }, set: { id: string, name: string, kind: SetKind, capacity: number, slotsUsed: number, emotes: Array<{ name: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } }> };

export type ClaimEventMutationVariables = Exact<{
  eventId: string;
}>;


export type ClaimEventMutation = { claimEvent: { id: string, held: boolean | null, holderCount: number, claimOpen: boolean } };

export type GlobalSetsFieldsFragment = { activeId: string, returnSetId: string | null, returnAt: string | null, sets: Array<{ id: string, name: string, emoteCount: number, capacity: number, active: boolean, createdAt: string }>, schedule: { setId: string, startsAt: string, endsAt: string | null, revertSetId: string | null } | null };

export type GlobalSetsQueryVariables = Exact<{ [key: string]: never; }>;


export type GlobalSetsQuery = { globalSets: { activeId: string, returnSetId: string | null, returnAt: string | null, sets: Array<{ id: string, name: string, emoteCount: number, capacity: number, active: boolean, createdAt: string }>, schedule: { setId: string, startsAt: string, endsAt: string | null, revertSetId: string | null } | null } };

export type CreateGlobalSetMutationVariables = Exact<{
  name: string;
  copyFrom?: string | null | undefined;
}>;


export type CreateGlobalSetMutation = { createGlobalSet: { id: string, name: string } };

export type SetActiveGlobalSetMutationVariables = Exact<{
  id: string;
}>;


export type SetActiveGlobalSetMutation = { setActiveGlobalSet: { activeId: string, returnSetId: string | null, returnAt: string | null, sets: Array<{ id: string, name: string, emoteCount: number, capacity: number, active: boolean, createdAt: string }>, schedule: { setId: string, startsAt: string, endsAt: string | null, revertSetId: string | null } | null } };

export type ScheduleGlobalSetMutationVariables = Exact<{
  id: string;
  startsAt: string;
  endsAt?: string | null | undefined;
}>;


export type ScheduleGlobalSetMutation = { scheduleGlobalSet: { activeId: string, returnSetId: string | null, returnAt: string | null, sets: Array<{ id: string, name: string, emoteCount: number, capacity: number, active: boolean, createdAt: string }>, schedule: { setId: string, startsAt: string, endsAt: string | null, revertSetId: string | null } | null } };

export type CancelGlobalSetScheduleMutationVariables = Exact<{ [key: string]: never; }>;


export type CancelGlobalSetScheduleMutation = { cancelGlobalSetSchedule: { activeId: string, returnSetId: string | null, returnAt: string | null, sets: Array<{ id: string, name: string, emoteCount: number, capacity: number, active: boolean, createdAt: string }>, schedule: { setId: string, startsAt: string, endsAt: string | null, revertSetId: string | null } | null } };

export type ImportJobFieldsFragment = { id: string, provider: ImportProvider, state: ImportJobState, total: number, done: number, imported: number, skipped: number, failed: number, error: string | null, createdAt: string, finishedAt: string | null, items: Array<{ externalId: string, name: string, outcome: ImportOutcome, reason: string | null, emoteId: string | null }> };

export type ImportSourcesQueryVariables = Exact<{ [key: string]: never; }>;


export type ImportSourcesQuery = { importSources: Array<{ provider: ImportProvider, name: string, available: boolean, reason: ImportUnavailableReason | null, message: string | null, importable: number, alreadyImported: number, note: string | null, runningJobId: string | null }> };

export type ImportPreviewQueryVariables = Exact<{
  provider: ImportProvider;
}>;


export type ImportPreviewQuery = { importPreview: { provider: ImportProvider, note: string | null, maxPerImport: number, emotes: Array<{ externalId: string, name: string, tags: Array<string>, animated: boolean, width: number | null, height: number | null, originListing: string, originPersonal: string, publicListing: ApprovalState, personalUse: ApprovalState, personalReason: string | null, private: boolean, zeroWidth: boolean, notes: Array<string>, previewUrl: string, alreadyImported: boolean, emoteId: string | null, checked: boolean }> } };

export type StartImportMutationVariables = Exact<{
  input: StartImportInput;
}>;


export type StartImportMutation = { startImport: { id: string, provider: ImportProvider, state: ImportJobState, total: number, done: number, imported: number, skipped: number, failed: number, error: string | null, createdAt: string, finishedAt: string | null, items: Array<{ externalId: string, name: string, outcome: ImportOutcome, reason: string | null, emoteId: string | null }> } };

export type ImportJobQueryVariables = Exact<{
  id: string;
}>;


export type ImportJobQuery = { importJob: { id: string, provider: ImportProvider, state: ImportJobState, total: number, done: number, imported: number, skipped: number, failed: number, error: string | null, createdAt: string, finishedAt: string | null, items: Array<{ externalId: string, name: string, outcome: ImportOutcome, reason: string | null, emoteId: string | null }> } };

export type DismissImportPromptMutationVariables = Exact<{ [key: string]: never; }>;


export type DismissImportPromptMutation = { dismissImportPrompt: boolean };

export type IssuedTokenFieldsFragment = { id: string, name: string, createdAt: string, expiresAt: string | null, expired: boolean, revealedAt: string | null, lastUsedAt: string | null };

export type MyIssuedTokensQueryVariables = Exact<{ [key: string]: never; }>;


export type MyIssuedTokensQuery = { myIssuedTokens: Array<{ id: string, name: string, createdAt: string, expiresAt: string | null, expired: boolean, revealedAt: string | null, lastUsedAt: string | null }> };

export type RevealIssuedTokenMutationVariables = Exact<{
  id: string;
}>;


export type RevealIssuedTokenMutation = { revealIssuedToken: { token: string, issuedToken: { id: string, name: string, createdAt: string, expiresAt: string | null, expired: boolean, revealedAt: string | null, lastUsedAt: string | null } } };

export type RevokeIssuedTokenMutationVariables = Exact<{
  id: string;
}>;


export type RevokeIssuedTokenMutation = { revokeIssuedToken: boolean };

export type AccountIssuedTokensQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountIssuedTokensQuery = { accountIssuedTokens: Array<{ createdById: string | null, id: string, name: string, createdAt: string, expiresAt: string | null, expired: boolean, revealedAt: string | null, lastUsedAt: string | null }> };

export type CreateIssuedTokenMutationVariables = Exact<{
  accountId: string;
  input: IssuedTokenInput;
}>;


export type CreateIssuedTokenMutation = { createIssuedToken: { createdById: string | null, id: string, name: string, createdAt: string, expiresAt: string | null, expired: boolean, revealedAt: string | null, lastUsedAt: string | null } };

export type DeleteIssuedTokenMutationVariables = Exact<{
  id: string;
}>;


export type DeleteIssuedTokenMutation = { deleteIssuedToken: boolean };

export type IpRestrictionFieldsFragment = { id: string, address: string, kind: IpRestrictionKind, reason: string, endsAt: string | null, createdAt: string, createdBy: string | null };

export type LinkedAccountsQueryVariables = Exact<{
  accountId: string;
}>;


export type LinkedAccountsQuery = { linkedAccounts: Array<{ confidence: LinkConfidence, createdAt: string, blocked: boolean, uploadsBlocked: boolean, deleted: boolean, account: { id: string, displayName: string }, reasons: Array<{ kind: LinkReasonKind, address: string | null, sameDevice: boolean, accounts: number | null, lastSeenAt: string }> }> };

export type AccountAddressesQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountAddressesQuery = { accountAddresses: Array<{ address: string, firstSeenAt: string, lastSeenAt: string, accounts: number, restrictions: Array<{ id: string, address: string, kind: IpRestrictionKind, reason: string, endsAt: string | null, createdAt: string, createdBy: string | null }> }> };

export type IpRestrictionsQueryVariables = Exact<{ [key: string]: never; }>;


export type IpRestrictionsQuery = { ipRestrictions: Array<{ id: string, address: string, kind: IpRestrictionKind, reason: string, endsAt: string | null, createdAt: string, createdBy: string | null }> };

export type PlaceIpRestrictionMutationVariables = Exact<{
  input: IpRestrictionInput;
}>;


export type PlaceIpRestrictionMutation = { placeIpRestriction: { id: string, address: string, kind: IpRestrictionKind, reason: string, endsAt: string | null, createdAt: string, createdBy: string | null } };

export type LiftIpRestrictionMutationVariables = Exact<{
  id: string;
}>;


export type LiftIpRestrictionMutation = { liftIpRestriction: boolean };

export type EmoteModifiersQueryVariables = Exact<{
  ids: Array<string | number> | string | number;
  perPage?: number | null | undefined;
}>;


export type EmoteModifiersQuery = { emoteModifiers: Array<{ code: string, name: string, moving: boolean }>, featured: Array<{ id: string, name: string, host: string, animated: boolean, processing: EmoteProcessing, flags: { wide: boolean, zeroWidth: boolean }, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> }>, searchEmotes: { items: Array<{ id: string, name: string, host: string, animated: boolean, processing: EmoteProcessing, flags: { wide: boolean, zeroWidth: boolean }, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> }> } };

export type MyChannelsQueryVariables = Exact<{ [key: string]: never; }>;


export type MyChannelsQuery = { myChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, separateSets: boolean, allowPersonalEmotes: boolean, modifiers: EmoteModifierMode, account: { id: string, displayName: string } }>, mySets: Array<{ id: string, name: string, kind: SetKind, owner: { id: string } | null }>, editorChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, separateSets: boolean, allowPersonalEmotes: boolean, modifiers: EmoteModifierMode, account: { id: string, displayName: string } }>, editorSets: Array<{ id: string, name: string, kind: SetKind, owner: { id: string } | null }>, editorOf: Array<{ permissions: Array<EditorPermission>, account: { id: string } }> };

export type UpdateChannelMutationVariables = Exact<{
  platform: Platform;
  id: string;
  input: UpdateChannelSettingsInput;
}>;


export type UpdateChannelMutation = { updateChannelSettings: { activeSetId: string | null, allowPersonalEmotes: boolean, modifiers: EmoteModifierMode } };

export type MyEmotesQueryVariables = Exact<{
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type MyEmotesQuery = { myEmotes: { total: number, items: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type UpdateEmoteMutationVariables = Exact<{
  id: string;
  input: UpdateEmoteInput;
}>;


export type UpdateEmoteMutation = { updateEmote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } };

export type DeleteEmoteMutationVariables = Exact<{
  id: string;
}>;


export type DeleteEmoteMutation = { deleteEmote: boolean };

export type NameRulesQueryVariables = Exact<{ [key: string]: never; }>;


export type NameRulesQuery = { nameRules: { symbols: string, updatedAt: string | null, scripts: Array<{ id: string, name: string, sample: string, enabled: boolean }>, updatedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type SetNameScriptsMutationVariables = Exact<{
  blocked: Array<string> | string;
}>;


export type SetNameScriptsMutation = { setNameScripts: { symbols: string, updatedAt: string | null, scripts: Array<{ id: string, name: string, sample: string, enabled: boolean }>, updatedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type OfflineScreenFieldsFragment = { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> };

export type MyOfflineScreensFieldsFragment = { enabled: boolean, subscribed: boolean, twitch: boolean, kick: boolean, uploadsLeft: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, history: Array<{ id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> }>, blocked: { until: string | null } | null, limits: { maxBytes: number, minDurationMs: number, maxDurationMs: number, minWidth: number, minHeight: number, maxWidth: number, maxHeight: number, history: number, uploadsPerDay: number, formats: Array<string> } };

export type MyOfflineScreensQueryVariables = Exact<{ [key: string]: never; }>;


export type MyOfflineScreensQuery = { myOfflineScreens: { enabled: boolean, subscribed: boolean, twitch: boolean, kick: boolean, uploadsLeft: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, history: Array<{ id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> }>, blocked: { until: string | null } | null, limits: { maxBytes: number, minDurationMs: number, maxDurationMs: number, minWidth: number, minHeight: number, maxWidth: number, maxHeight: number, history: number, uploadsPerDay: number, formats: Array<string> } } };

export type SetOfflineScreenMutationVariables = Exact<{
  id?: string | null | undefined;
}>;


export type SetOfflineScreenMutation = { setOfflineScreen: { enabled: boolean, subscribed: boolean, twitch: boolean, kick: boolean, uploadsLeft: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, history: Array<{ id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> }>, blocked: { until: string | null } | null, limits: { maxBytes: number, minDurationMs: number, maxDurationMs: number, minWidth: number, minHeight: number, maxWidth: number, maxHeight: number, history: number, uploadsPerDay: number, formats: Array<string> } } };

export type SetOfflineScreenPlatformsMutationVariables = Exact<{
  twitch?: boolean | null | undefined;
  kick?: boolean | null | undefined;
}>;


export type SetOfflineScreenPlatformsMutation = { setOfflineScreenPlatforms: { enabled: boolean, subscribed: boolean, twitch: boolean, kick: boolean, uploadsLeft: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, history: Array<{ id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> }>, blocked: { until: string | null } | null, limits: { maxBytes: number, minDurationMs: number, maxDurationMs: number, minWidth: number, minHeight: number, maxWidth: number, maxHeight: number, history: number, uploadsPerDay: number, formats: Array<string> } } };

export type DeleteOfflineScreenMutationVariables = Exact<{
  id: string;
}>;


export type DeleteOfflineScreenMutation = { deleteOfflineScreen: { enabled: boolean, subscribed: boolean, twitch: boolean, kick: boolean, uploadsLeft: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, history: Array<{ id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> }>, blocked: { until: string | null } | null, limits: { maxBytes: number, minDurationMs: number, maxDurationMs: number, minWidth: number, minHeight: number, maxWidth: number, maxHeight: number, history: number, uploadsPerDay: number, formats: Array<string> } } };

export type AdminOfflineScreenFieldsFragment = { shown: boolean, screens: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null };

export type AccountOfflineScreenQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountOfflineScreenQuery = { accountOfflineScreen: { shown: boolean, screens: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type RemoveAccountOfflineScreenMutationVariables = Exact<{
  accountId: string;
  id?: string | null | undefined;
  reason: string;
}>;


export type RemoveAccountOfflineScreenMutation = { removeAccountOfflineScreen: boolean };

export type RestrictOfflineScreenUploadsMutationVariables = Exact<{
  accountId: string;
  reason: string;
  until?: string | null | undefined;
  removeCurrent?: boolean | null | undefined;
}>;


export type RestrictOfflineScreenUploadsMutation = { restrictOfflineScreenUploads: { shown: boolean, screens: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type LiftOfflineScreenRestrictionMutationVariables = Exact<{
  accountId: string;
}>;


export type LiftOfflineScreenRestrictionMutation = { liftOfflineScreenRestriction: { shown: boolean, screens: number, current: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null, restriction: { id: string, until: string | null, reason: string, createdAt: string, createdBy: { id: string, displayName: string } | null } | null } };

export type OfflineScreenQueueQueryVariables = Exact<{
  tab: OfflineScreenTab;
  after?: string | null | undefined;
  perPage?: number | null | undefined;
}>;


export type OfflineScreenQueueQuery = { offlineScreenQueue: { next: string | null, items: Array<{ id: string, at: string, framesUrl: string | null, shown: boolean, openReports: number, reasons: Array<string>, sha256: string | null, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, removedBy: { id: string, displayName: string } | null, screen: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null }> } };

export type BlockedOfflineScreensQueryVariables = Exact<{ [key: string]: never; }>;


export type BlockedOfflineScreensQuery = { blockedOfflineScreens: { total: number, items: Array<{ sha256: string, createdAt: string, createdBy: { id: string, displayName: string } | null }> } };

export type LiftOfflineScreenBlockMutationVariables = Exact<{
  sha256: string;
}>;


export type LiftOfflineScreenBlockMutation = { liftOfflineScreenBlock: boolean };

export type PersonalListsQueryVariables = Exact<{ [key: string]: never; }>;


export type PersonalListsQuery = { hiddenEmotes: Array<{ emoteId: string }>, hiddenCreators: Array<{ accountId: string }> };

export type HiddenListsQueryVariables = Exact<{ [key: string]: never; }>;


export type HiddenListsQuery = { hiddenEmotes: Array<{ emoteId: string, hiddenAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null }>, hiddenCreators: Array<{ accountId: string, hiddenAt: string, account: { id: string, displayName: string, avatar: string | null } | null }> };

export type HideEmoteMutationVariables = Exact<{
  id: string;
}>;


export type HideEmoteMutation = { hideEmote: boolean };

export type UnhideEmoteMutationVariables = Exact<{
  id: string;
}>;


export type UnhideEmoteMutation = { unhideEmote: boolean };

export type HideCreatorMutationVariables = Exact<{
  accountId: string;
}>;


export type HideCreatorMutation = { hideCreator: boolean };

export type UnhideCreatorMutationVariables = Exact<{
  accountId: string;
}>;


export type UnhideCreatorMutation = { unhideCreator: boolean };

export type PlannerFieldsFragment = { id: string, title: string, notes: string, milestone: string, assigneeId: string | null, assigneeName: string, deadline: string | null, status: string, revision: number };

export type PlannerTasksQueryVariables = Exact<{ [key: string]: never; }>;


export type PlannerTasksQuery = { plannerTasks: Array<{ id: string, title: string, notes: string, milestone: string, assigneeId: string | null, assigneeName: string, deadline: string | null, status: string, revision: number }> };

export type SavePlannerTaskMutationVariables = Exact<{
  input: PlannerTaskInput;
  id?: string | null | undefined;
  revision?: number | null | undefined;
}>;


export type SavePlannerTaskMutation = { savePlannerTask: Array<{ id: string, title: string, notes: string, milestone: string, assigneeId: string | null, assigneeName: string, deadline: string | null, status: string, revision: number }> };

export type DeletePlannerTaskMutationVariables = Exact<{
  id: string;
  revision: number;
}>;


export type DeletePlannerTaskMutation = { deletePlannerTask: Array<{ id: string, title: string, notes: string, milestone: string, assigneeId: string | null, assigneeName: string, deadline: string | null, status: string, revision: number }> };

export type AccountRolesQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountRolesQuery = { accountRoles: Array<{ id: string, name: string, position: number, color: string | null }> };

export type AccountEditorsQueryVariables = Exact<{
  accountId?: string | null | undefined;
}>;


export type AccountEditorsQuery = { accountEditors: Array<{ permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, grantedAt: string, account: { id: string, displayName: string, avatar: string | null }, grantedBy: { id: string, displayName: string } | null }> };

export type EditorOfQueryVariables = Exact<{ [key: string]: never; }>;


export type EditorOfQuery = { editorOf: Array<{ permissions: Array<EditorPermission>, allSets: boolean, account: { id: string, displayName: string, avatar: string | null } }> };

export type AccountSetsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSetsQuery = { accountSets: Array<{ id: string, name: string, kind: SetKind, capacity: number, slotsUsed: number, active: boolean, preview: Array<{ emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> }> };

export type ProfileMineQueryVariables = Exact<{ [key: string]: never; }>;


export type ProfileMineQuery = { myChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null }>, mySets: Array<{ id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, slotsUsed: number, owner: { id: string, displayName: string, avatar: string | null } | null }> };

export type ProfileEditedQueryVariables = Exact<{ [key: string]: never; }>;


export type ProfileEditedQuery = { editorChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, account: { id: string } }>, editorSets: Array<{ id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, slotsUsed: number, owner: { id: string, displayName: string, avatar: string | null } | null }> };

export type ReportedPictureFieldsFragment = { sha256: string, current: boolean, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, picture: { id: string, state: AvatarState, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } };

export type ReportFieldsFragment = { id: string, kind: ReportKind, reason: string, reporterId: string | null, state: ReportState, resolution: string | null, createdAt: string, resolvedAt: string | null, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, picture: { sha256: string, current: boolean, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, picture: { id: string, state: AvatarState, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } } | null, offlineScreen: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null };

export type ReportQueueQueryVariables = Exact<{
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type ReportQueueQuery = { reportQueue: { total: number, items: Array<{ id: string, kind: ReportKind, reason: string, reporterId: string | null, state: ReportState, createdAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, sameFile: Array<{ id: string, name: string, state: EmoteState, deleted: boolean, owner: { id: string, displayName: string } | null }>, picture: { sha256: string, current: boolean, blocked: boolean, account: { id: string, displayName: string, avatar: string | null } | null, picture: { id: string, state: AvatarState, animated: boolean, width: number, height: number, createdAt: string, files: { animated: boolean, animatedPreferred: boolean, staticUrl: string, animatedUrl: string | null, sizes: Array<{ size: number, staticUrl: string, animatedUrl: string | null }> } } } | null, offlineScreen: { id: string, state: OfflineScreenState, progress: number, errorCode: string | null, error: string | null, animated: boolean, width: number | null, height: number | null, durationMs: number | null, flashing: boolean, createdAt: string, posterUrl: string | null, files: Array<{ height: number, url: string, bytes: number }> } | null }> } };

export type ResolveReportMutationVariables = Exact<{
  id: string;
  action: ReportAction;
  note?: string | null | undefined;
  seenName?: string | null | undefined;
  seenTags?: Array<string> | string | null | undefined;
}>;


export type ResolveReportMutation = { resolveReport: { id: string, state: ReportState } };

export type ReportPictureMutationVariables = Exact<{
  accountId: string;
  reason: string;
}>;


export type ReportPictureMutation = { reportPicture: { id: string } };

export type BlockedEmoteFilesQueryVariables = Exact<{
  sha256?: string | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type BlockedEmoteFilesQuery = { blockedEmoteFiles: { total: number, items: Array<{ id: string, sha256: string | null, reason: string, emoteId: string | null, emoteName: string | null, createdAt: string, createdBy: { id: string, displayName: string } | null }> } };

export type LiftEmoteFileBlockMutationVariables = Exact<{
  id: string;
  reason?: string | null | undefined;
}>;


export type LiftEmoteFileBlockMutation = { liftEmoteFileBlock: boolean };

export type ReviewEmotesMutationVariables = Exact<{
  ids: Array<string> | string;
  verdict: ReviewVerdict;
  visibility?: EmoteVisibility | null | undefined;
  reason?: string | null | undefined;
  seen?: Array<SeenEmote> | SeenEmote | null | undefined;
}>;


export type ReviewEmotesMutation = { reviewEmotes: { done: Array<string>, failed: Array<{ id: string, code: string, message: string }> } };

export type ReviewApprovalsMutationVariables = Exact<{
  ids: Array<string> | string;
  input: ApprovalsInput;
  seen?: Array<SeenEmote> | SeenEmote | null | undefined;
  idempotencyKey?: string | null | undefined;
}>;


export type ReviewApprovalsMutation = { reviewApprovals: { done: Array<string>, failed: Array<{ id: string, code: string, message: string }> } };

export type RequeueEmotesMutationVariables = Exact<{
  ids: Array<string> | string;
}>;


export type RequeueEmotesMutation = { requeueEmotes: { done: Array<string>, failed: Array<{ id: string, code: string, message: string }> } };

export type SetEmoteFlagsMutationVariables = Exact<{
  id: string;
  input: EmoteFlagsInput;
}>;


export type SetEmoteFlagsMutation = { setEmoteFlags: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } };

export type DismissReportsMutationVariables = Exact<{
  ids: Array<string> | string;
  note?: string | null | undefined;
}>;


export type DismissReportsMutation = { dismissReports: { done: Array<string>, failed: Array<{ id: string, code: string, message: string }> } };

export type EmoteDuplicatesQueryVariables = Exact<{
  emoteId: string;
}>;


export type EmoteDuplicatesQuery = { emoteDuplicates: Array<{ sameFile: boolean, similarity: number, picture: number | null, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> };

export type ReviewReasonsQueryVariables = Exact<{ [key: string]: never; }>;


export type ReviewReasonsQuery = { reviewReasons: Array<string> };

export type SetReviewReasonsMutationVariables = Exact<{
  reasons: Array<string> | string;
}>;


export type SetReviewReasonsMutation = { setReviewReasons: Array<string> };

export type AccountsByLoginQueryVariables = Exact<{
  logins: Array<string> | string;
}>;


export type AccountsByLoginQuery = { accountsByLogin: Array<{ login: string, problem: string | null, account: { id: string, displayName: string, avatar: string | null } | null }> };

export type EmotesWithSameFileQueryVariables = Exact<{
  sha256: string;
}>;


export type EmotesWithSameFileQuery = { emotesWithSameFile: Array<{ id: string, name: string, owner: { id: string, displayName: string } | null }> };

export type AdminCountsQueryVariables = Exact<{
  review: boolean;
  reports: boolean;
  personal: boolean;
  bugs: boolean;
  screens: boolean;
}>;


export type AdminCountsQuery = { reportedOfflineScreens?: number, reviewQueue?: { total: number, counts: { personal: number } }, personalQueue?: { total: number }, reportQueue?: { total: number }, bugReportCounts?: { open: number, inProgress: number }, globalSet: { id: string } };

export type ReviewQueueQueryVariables = Exact<{
  page?: number | null | undefined;
  perPage?: number | null | undefined;
  filter?: ReviewQueueFilter | null | undefined;
  order?: ReviewQueueOrder | null | undefined;
}>;


export type ReviewQueueQuery = { reviewQueue: { total: number, subscriberIds: Array<string>, counts: { pending: number, public: number, limited: number, personal: number }, items: Array<{ uploadCountry: string | null, uploadRegion: UploadRegion | null, nameScript: NameScript | null, frameCount: number | null, id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type ReviewQueueFacetsQueryVariables = Exact<{
  filter?: ReviewQueueFilter | null | undefined;
}>;


export type ReviewQueueFacetsQuery = { reviewQueueFacets: { regions: Array<{ key: string, count: number }>, countries: Array<{ key: string, count: number }>, scripts: Array<{ key: string, count: number }> } };

export type ApproveMutationVariables = Exact<{
  id: string;
  visibility?: EmoteVisibility | null | undefined;
  seenName?: string | null | undefined;
  seenTags?: Array<string> | string | null | undefined;
}>;


export type ApproveMutation = { approveEmote: { id: string, state: EmoteState, visibility: EmoteVisibility } };

export type EmoteHistoryQueryVariables = Exact<{
  emoteId: string;
}>;


export type EmoteHistoryQuery = { emoteHistory: Array<{ id: string, actorId: string | null, action: string, before: string | null, after: string | null, createdAt: string }> };

export type EmoteNotesQueryVariables = Exact<{
  emoteId: string;
}>;


export type EmoteNotesQuery = { emoteNotes: Array<{ id: string, authorId: string | null, body: string, createdAt: string }> };

export type AddEmoteNoteMutationVariables = Exact<{
  emoteId: string;
  body: string;
}>;


export type AddEmoteNoteMutation = { addEmoteNote: { id: string, authorId: string | null, body: string, createdAt: string } };

export type DeleteEmoteNoteMutationVariables = Exact<{
  id: string;
}>;


export type DeleteEmoteNoteMutation = { deleteEmoteNote: boolean };

export type ReviewUploaderNamesQueryVariables = Exact<{
  accountIds: Array<string> | string;
}>;


export type ReviewUploaderNamesQuery = { accountCosmetics: Array<{ accountId: string, nameColor: string | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> };

export type MyKarmaQueryVariables = Exact<{ [key: string]: never; }>;


export type MyKarmaQuery = { myKarma: { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean } };

export type AccountKarmaQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountKarmaQuery = { accountKarma: { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean } };

export type ResetAccountKarmaMutationVariables = Exact<{
  accountId: string;
}>;


export type ResetAccountKarmaMutation = { resetAccountKarma: { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean } };

export type KarmaHistoryFieldsFragment = { events: Array<{ at: string, kind: KarmaEventKind, delta: number, pointsAfter: number, streakAfter: number, emoteId: string | null, emoteName: string | null, derived: boolean }>, series: Array<{ at: string, points: number }> };

export type MyKarmaHistoryQueryVariables = Exact<{
  first?: number | null | undefined;
}>;


export type MyKarmaHistoryQuery = { myKarma: { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean }, myKarmaHistory: { events: Array<{ at: string, kind: KarmaEventKind, delta: number, pointsAfter: number, streakAfter: number, emoteId: string | null, emoteName: string | null, derived: boolean }>, series: Array<{ at: string, points: number }> } };

export type AccountKarmaHistoryQueryVariables = Exact<{
  accountId: string;
  first?: number | null | undefined;
}>;


export type AccountKarmaHistoryQuery = { accountKarma: { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean }, accountKarmaHistory: { events: Array<{ at: string, kind: KarmaEventKind, delta: number, pointsAfter: number, streakAfter: number, emoteId: string | null, emoteName: string | null, derived: boolean }>, series: Array<{ at: string, points: number }> } };

export type KarmaFieldsFragment = { points: number, streak: number, nextApprovalAdds: number, threshold: number, floor: number, instantApproval: boolean, lastApprovedAt: string | null, nextDecayAt: string | null, paused: boolean };

export type AccountInstantApprovalQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountInstantApprovalQuery = { accountInstantApproval: { accountId: string, enabled: boolean, since: string | null, by: string | null } };

export type SetInstantApprovalMutationVariables = Exact<{
  accountId: string;
  enabled: boolean;
}>;


export type SetInstantApprovalMutation = { setInstantApproval: { accountId: string, enabled: boolean, since: string | null, by: string | null } };

export type RoleFieldsFragment = { id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean };

export type RolesQueryVariables = Exact<{ [key: string]: never; }>;


export type RolesQuery = { permissions: Array<string>, roles: Array<{ id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean }> };

export type RoleLimitFieldsFragment = { key: string, group: LimitGroup, default: number, max: number, windowSeconds: number | null, value: number | null };

export type LimitDefaultsQueryVariables = Exact<{ [key: string]: never; }>;


export type LimitDefaultsQuery = { limitDefaults: Array<{ key: string, group: LimitGroup, default: number, max: number, windowSeconds: number | null, value: number | null }> };

export type RoleLimitsQueryVariables = Exact<{
  id: string;
}>;


export type RoleLimitsQuery = { roleLimits: Array<{ key: string, group: LimitGroup, default: number, max: number, windowSeconds: number | null, value: number | null }> };

export type SetRoleLimitsMutationVariables = Exact<{
  id: string;
  limits: Array<RoleLimitInput> | RoleLimitInput;
}>;


export type SetRoleLimitsMutation = { setRoleLimits: Array<{ key: string, group: LimitGroup, default: number, max: number, windowSeconds: number | null, value: number | null }> };

export type UploadQuotaQueryVariables = Exact<{
  ownerId?: string | null | undefined;
}>;


export type UploadQuotaQuery = { uploadQuota: { accountId: string, pending: number, pendingMax: number | null, uploadsThisHour: number, uploadsPerHour: number, maxBytes: number, maxSide: number, maxFrames: number, maxFps: number, maxAspect: number, maxTall: number, instantApproval: boolean } };

export type MediaLimitFieldsFragment = { maxBytes: number, maxSide: number, maxFrames: number, maxFps: number | null, maxTotalPixels: number, maxDurationMs: number | null, minSide: number | null, maxAspect: number | null, maxTall: number | null, maxServedSide: number };

export type PublicLimitsQueryVariables = Exact<{ [key: string]: never; }>;


export type PublicLimitsQuery = { limits: { emote: { maxBytes: number, maxSide: number, maxFrames: number, maxFps: number | null, maxTotalPixels: number, maxDurationMs: number | null, minSide: number | null, maxAspect: number | null, maxTall: number | null, maxServedSide: number }, badge: { maxBytes: number, maxSide: number, maxFrames: number, maxFps: number | null, maxTotalPixels: number, maxDurationMs: number | null, minSide: number | null, maxAspect: number | null, maxTall: number | null, maxServedSide: number }, paint: { maxBytes: number, maxSide: number, maxFrames: number, maxFps: number | null, maxTotalPixels: number, maxDurationMs: number | null, minSide: number | null, maxAspect: number | null, maxTall: number | null, maxServedSide: number }, names: { emote: { min: number, max: number }, set: { min: number, max: number }, badge: { min: number, max: number }, paint: { min: number, max: number }, tooltip: { min: number, max: number } }, tags: { max: number, maxLen: number }, rates: Array<{ key: string, count: number, windowSeconds: number }>, account: Array<{ key: string, default: number, effective: number, windowSeconds: number | null }> } };

export type CreateRoleMutationVariables = Exact<{
  input: CreateRoleInput;
}>;


export type CreateRoleMutation = { createRole: { id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean } };

export type UpdateRoleMutationVariables = Exact<{
  id: string;
  input: UpdateRoleInput;
}>;


export type UpdateRoleMutation = { updateRole: { id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean } };

export type SetRoleLockedMutationVariables = Exact<{
  id: string;
  locked: boolean;
}>;


export type SetRoleLockedMutation = { setRoleLocked: { id: string, name: string, description: string | null, position: number, permissions: Array<string>, denies: Array<string>, public: boolean, invisible: boolean, color: string | null, builtIn: BuiltInRole | null, locked: boolean, editable: boolean, movable: boolean, lockable: boolean, assignable: boolean } };

export type DeleteRoleMutationVariables = Exact<{
  id: string;
}>;


export type DeleteRoleMutation = { deleteRole: boolean };

export type QuickSearchQueryVariables = Exact<{
  query: string;
  includeDeleted?: boolean | null | undefined;
}>;


export type QuickSearchQuery = { quickSearch: { emotes: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }>, users: Array<{ account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> } };

export type EditableChannelsQueryVariables = Exact<{ [key: string]: never; }>;


export type EditableChannelsQuery = { myEditableChannels: Array<{ role: ChannelRole, channel: { platform: Platform, login: string, account: { id: string, displayName: string, avatar: string | null } }, onlySets: Array<{ id: string, name: string }> | null }> };

export type SeasonFieldsFragment = { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> };

export type SeasonalLinkFieldsFragment = { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null };

export type EmoteFamilyFieldsFragment = { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> };

export type SeasonsQueryVariables = Exact<{
  includeRetired?: boolean;
}>;


export type SeasonsQuery = { seasons: Array<{ id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }> };

export type EmoteSeasonalQueryVariables = Exact<{
  id: string;
}>;


export type EmoteSeasonalQuery = { emoteSeasonal: { versions: Array<{ linkId: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }>, versionOf: Array<{ linkId: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } };

export type SeasonalPermitQueryVariables = Exact<{ [key: string]: never; }>;


export type SeasonalPermitQuery = { seasonalPermit: { allowed: boolean, code: string | null, message: string | null, reviewer: boolean, allowedFrom: string | null } };

export type SuggestSeasonalVersionMutationVariables = Exact<{
  input: SuggestSeasonalInput;
}>;


export type SuggestSeasonalVersionMutation = { suggestSeasonalVersion: { id: string, state: SeasonalLinkState } };

export type ReportSeasonalLinkMutationVariables = Exact<{
  id: string;
  reason: string;
}>;


export type ReportSeasonalLinkMutation = { reportSeasonalLink: boolean };

export type SeasonalQueueQueryVariables = Exact<{
  section?: SeasonalQueueSection;
  page?: number;
  perPage?: number;
}>;


export type SeasonalQueueQuery = { seasonalQueue: { total: number, page: number, perPage: number, items: Array<{ id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null }> } };

export type SeasonalLinkQueryVariables = Exact<{
  id: string;
}>;


export type SeasonalLinkQuery = { seasonalLink: { link: { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null }, family: { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> }, reports: Array<{ id: string, reason: string, state: string, createdAt: string, resolvedAt: string | null, reporter: { id: string, displayName: string, avatar: string | null } | null }>, otherLinks: Array<{ id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null }> } | null };

export type SeasonalCountsQueryVariables = Exact<{ [key: string]: never; }>;


export type SeasonalCountsQuery = { seasonalCounts: { pending: number, secondApproval: number, reported: number } };

export type ApproveSeasonalLinkMutationVariables = Exact<{
  id: string;
}>;


export type ApproveSeasonalLinkMutation = { approveSeasonalLink: { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type RejectSeasonalLinkMutationVariables = Exact<{
  id: string;
  reason?: string | null | undefined;
}>;


export type RejectSeasonalLinkMutation = { rejectSeasonalLink: { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type UpdateSeasonalLinkMutationVariables = Exact<{
  id: string;
  input: SeasonalLinkChange;
}>;


export type UpdateSeasonalLinkMutation = { updateSeasonalLink: { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type KeepSeasonalLinkMutationVariables = Exact<{
  id: string;
}>;


export type KeepSeasonalLinkMutation = { keepSeasonalLink: { id: string, state: SeasonalLinkState, familyId: string, similarity: number | null, needsSecond: boolean, nearIdentical: boolean, source: SeasonalLinkSource, firstReviewedAt: string | null, decidedAt: string | null, reason: string | null, pulledAt: string | null, openReports: number, versionListed: boolean, fileChanged: boolean, served: boolean, createdAt: string, queuedAt: string, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, original: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, creator: { id: string, displayName: string, avatar: string | null } | null, firstReviewer: { id: string, displayName: string, avatar: string | null } | null, secondReviewer: { id: string, displayName: string, avatar: string | null } | null, decidedBy: { id: string, displayName: string, avatar: string | null } | null } };

export type EmoteFamilyQueryVariables = Exact<{
  emoteId: string;
}>;


export type EmoteFamilyQuery = { emoteFamily: { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } | null };

export type EmoteFamilySuggestionsQueryVariables = Exact<{
  emoteId: string;
}>;


export type EmoteFamilySuggestionsQuery = { emoteFamilySuggestions: Array<{ similarity: number | null, sameFile: boolean, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> };

export type AddEmoteFamilyMemberMutationVariables = Exact<{
  emoteId: string;
  memberId: string;
}>;


export type AddEmoteFamilyMemberMutation = { addEmoteFamilyMember: { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type RemoveEmoteFamilyMemberMutationVariables = Exact<{
  emoteId: string;
}>;


export type RemoveEmoteFamilyMemberMutation = { removeEmoteFamilyMember: { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type MergeEmoteFamiliesMutationVariables = Exact<{
  intoEmoteId: string;
  fromEmoteId: string;
}>;


export type MergeEmoteFamiliesMutation = { mergeEmoteFamilies: { id: string, members: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> } };

export type CreateSeasonMutationVariables = Exact<{
  input: SeasonInput;
}>;


export type CreateSeasonMutation = { createSeason: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } };

export type UpdateSeasonMutationVariables = Exact<{
  id: string;
  input: SeasonUpdate;
}>;


export type UpdateSeasonMutation = { updateSeason: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } };

export type SetSeasonYearMutationVariables = Exact<{
  id: string;
  year: number;
  startsOn: string;
  endsOn: string;
}>;


export type SetSeasonYearMutation = { setSeasonYear: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } };

export type ClearSeasonYearMutationVariables = Exact<{
  id: string;
  year: number;
}>;


export type ClearSeasonYearMutation = { clearSeasonYear: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } };

export type DeleteSeasonMutationVariables = Exact<{
  id: string;
}>;


export type DeleteSeasonMutation = { deleteSeason: number };

export type SetFieldsFragment = { id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, slotsUsed: number, owner: { id: string, displayName: string, avatar: string | null } | null };

export type MySetsQueryVariables = Exact<{ [key: string]: never; }>;


export type MySetsQuery = { mySets: Array<{ id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, slotsUsed: number, owner: { id: string, displayName: string, avatar: string | null } | null }>, editorSets: Array<{ id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, slotsUsed: number, owner: { id: string, displayName: string, avatar: string | null } | null }>, editorOf: Array<{ permissions: Array<EditorPermission>, account: { id: string, displayName: string } }> };

export type MySetMembersQueryVariables = Exact<{ [key: string]: never; }>;


export type MySetMembersQuery = { mySets: Array<{ id: string, emotes: Array<{ name: string, emote: { id: string } }> }>, editorSets: Array<{ id: string, emotes: Array<{ name: string, emote: { id: string } }> }> };

export type SetEmotesQueryVariables = Exact<{
  id: string;
  query?: string | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type SetEmotesQuery = { setEmotes: { total: number, items: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } };

export type SetSlotsQueryVariables = Exact<{
  id: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type SetSlotsQuery = { set: { id: string, capacity: number, slotsUsed: number } | null, setEmotes: { total: number, items: Array<{ name: string, emote: { id: string } }> } };

export type CreateSetMutationVariables = Exact<{
  input: CreateSetInput;
}>;


export type CreateSetMutation = { createSet: { id: string } };

export type UpdateSetMutationVariables = Exact<{
  id: string;
  input: UpdateSetInput;
}>;


export type UpdateSetMutation = { updateSet: { id: string, name: string, visibility: SetVisibility, capacity: number, capacityOverride: number | null, tags: Array<string> } };

export type DeleteSetMutationVariables = Exact<{
  id: string;
}>;


export type DeleteSetMutation = { deleteSet: boolean };

export type SetCapacityRangeQueryVariables = Exact<{
  id: string;
}>;


export type SetCapacityRangeQuery = { setCapacityRange: { min: number, max: number, ownerMax: number, used: number, staff: boolean, unlocked: number | null } | null };

export type SetMenuQueryVariables = Exact<{
  id: string;
}>;


export type SetMenuQuery = { setCapacityRange: { min: number, max: number, ownerMax: number, used: number, staff: boolean, unlocked: number | null } | null, editorOf: Array<{ permissions: Array<EditorPermission>, allSets: boolean, setIds: Array<string>, account: { id: string } }>, myChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, account: { id: string } }>, editorChannels: Array<{ platform: Platform, platformChannelId: string, login: string, activeSetId: string | null, account: { id: string } }> };

export type AddSetEmoteMutationVariables = Exact<{
  setId: string;
  emoteId: string;
  input?: AddSetEmoteInput | null | undefined;
}>;


export type AddSetEmoteMutation = { addSetEmote: { name: string } };

export type UpdateSetEmoteMutationVariables = Exact<{
  setId: string;
  emoteId: string;
  name?: string | null | undefined;
  input: UpdateSetEmoteInput;
}>;


export type UpdateSetEmoteMutation = { updateSetEmote: { name: string, zeroWidth: boolean } };

export type RemoveSetEmoteMutationVariables = Exact<{
  setId: string;
  emoteId: string;
  name?: string | null | undefined;
}>;


export type RemoveSetEmoteMutation = { removeSetEmote: boolean };

export type RemoveSetEditorMutationVariables = Exact<{
  setId: string;
  accountId: string;
}>;


export type RemoveSetEditorMutation = { removeSetEditor: boolean };

export type SetHistoryQueryVariables = Exact<{
  setId: string;
}>;


export type SetHistoryQuery = { setHistory: { version: string, actions: Array<{ actorId: string | null, actorName: string | null, action: string, name: string, nextName: string | null, at: string }>, snapshots: Array<{ at: string, total: number, added: number, removed: number, unavailable: number }> } };

export type RestoreSetSnapshotMutationVariables = Exact<{
  setId: string;
  at: string;
  expectedVersion: string;
}>;


export type RestoreSetSnapshotMutation = { restoreSetSnapshot: boolean };

export type SetSchedulesFieldsFragment = { activeSetId: string | null, activeSetName: string | null, runningId: string | null, returnSetId: string | null, schedules: Array<{ id: string, setId: string, setName: string, kind: SetScheduleKind, timeZone: string, startsAt: string | null, endsAt: string | null, days: Array<number>, startTime: string | null, endTime: string | null }>, next: { at: string, starts: boolean, setId: string | null, setName: string | null } | null };

export type ChannelSetSchedulesQueryVariables = Exact<{
  platform: Platform;
  id: string;
}>;


export type ChannelSetSchedulesQuery = { channelSetSchedules: { activeSetId: string | null, activeSetName: string | null, runningId: string | null, returnSetId: string | null, schedules: Array<{ id: string, setId: string, setName: string, kind: SetScheduleKind, timeZone: string, startsAt: string | null, endsAt: string | null, days: Array<number>, startTime: string | null, endTime: string | null }>, next: { at: string, starts: boolean, setId: string | null, setName: string | null } | null } };

export type AddSetScheduleMutationVariables = Exact<{
  platform: Platform;
  id: string;
  input: SetScheduleInput;
}>;


export type AddSetScheduleMutation = { addSetSchedule: { activeSetId: string | null, activeSetName: string | null, runningId: string | null, returnSetId: string | null, schedules: Array<{ id: string, setId: string, setName: string, kind: SetScheduleKind, timeZone: string, startsAt: string | null, endsAt: string | null, days: Array<number>, startTime: string | null, endTime: string | null }>, next: { at: string, starts: boolean, setId: string | null, setName: string | null } | null } };

export type RemoveSetScheduleMutationVariables = Exact<{
  platform: Platform;
  id: string;
  scheduleId: string;
}>;


export type RemoveSetScheduleMutation = { removeSetSchedule: { activeSetId: string | null, activeSetName: string | null, runningId: string | null, returnSetId: string | null, schedules: Array<{ id: string, setId: string, setName: string, kind: SetScheduleKind, timeZone: string, startsAt: string | null, endsAt: string | null, days: Array<number>, startTime: string | null, endTime: string | null }>, next: { at: string, starts: boolean, setId: string | null, setName: string | null } | null } };

export type SetThemesFieldsFragment = { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> };

export type SetThemesQueryVariables = Exact<{
  setId: string;
}>;


export type SetThemesQuery = { setThemes: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type SetThemeSlotsQueryVariables = Exact<{
  themeId: string;
}>;


export type SetThemeSlotsQuery = { setThemeSlots: Array<{ name: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }, version: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } | null, suggestions: Array<{ id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> }> }> };

export type CreateSetThemeMutationVariables = Exact<{
  setId: string;
  season?: string | null | undefined;
  name?: string | null | undefined;
}>;


export type CreateSetThemeMutation = { createSetTheme: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type UpdateSetThemeMutationVariables = Exact<{
  id: string;
  name?: string | null | undefined;
  automatic?: boolean | null | undefined;
  timeZone?: string | null | undefined;
}>;


export type UpdateSetThemeMutation = { updateSetTheme: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type SwitchSetThemeMutationVariables = Exact<{
  setId: string;
  themeId?: string | null | undefined;
  untilSeasonEnds: boolean;
}>;


export type SwitchSetThemeMutation = { switchSetTheme: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type PickSetThemeVersionMutationVariables = Exact<{
  themeId: string;
  name: string;
  emoteId?: string | null | undefined;
}>;


export type PickSetThemeVersionMutation = { pickSetThemeVersion: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type DeleteSetThemeMutationVariables = Exact<{
  id: string;
}>;


export type DeleteSetThemeMutation = { deleteSetTheme: { setId: string, activeId: string | null, endsWithSeason: boolean, themes: Array<{ id: string, name: string, automatic: boolean, timeZone: string, versions: number, runningUntil: string | null, season: { id: string, key: string, name: string, defaultStart: string | null, defaultEnd: string | null, moving: boolean, retired: boolean, years: Array<{ year: number, startsOn: string, endsOn: string }> } | null }> } };

export type PublicSetQueryVariables = Exact<{
  id: string;
  emotesUpTo?: number | null | undefined;
}>;


export type PublicSetQuery = { set: { id: string, name: string, kind: SetKind, isDefault: boolean, isExtra: boolean, visibility: SetVisibility, capacity: number, capacityOverride: number | null, slotsUsed: number, tags: Array<string>, createdAt: string, version: number, owner: { id: string, displayName: string, avatar: string | null } | null, emotes: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } | null };

export type SetChangesQueryVariables = Exact<{
  id: string;
  since: number;
}>;


export type SetChangesQuery = { setChanges: { version: number, full: boolean, removedNames: Array<string>, added: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }>, renamed: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }>, updated: Array<{ name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } | null };

export type SetMemberFieldsFragment = { name: string, zeroWidth: boolean, addedAt: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } };

export type SetEditorsQueryVariables = Exact<{
  id: string;
}>;


export type SetEditorsQuery = { setEditors: Array<{ id: string, displayName: string, avatar: string | null }> };

export type SetNameClashesQueryVariables = Exact<{
  id: string;
}>;


export type SetNameClashesQuery = { setNameClashes: { channel: string | null, checked: Array<ImportProvider>, unavailable: Array<ImportProvider>, note: string | null, clashes: Array<{ name: string, emote: { name: string, emote: { id: string, name: string, state: EmoteState, processing: EmoteProcessing, animated: boolean, tags: Array<string>, host: string, createdAt: string, channelCount: number, visibility: EmoteVisibility, approvals: { publicListing: ApprovalState, personalUse: ApprovalState, listingRequested: boolean }, flags: { zeroWidth: boolean, private: boolean, wide: boolean }, owner: { id: string, displayName: string, avatar: string | null } | null, deleted: { at: string } | null, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }, sources: Array<{ provider: ImportProvider, scope: NameClashScope }> }> } };

export type CloneSetMutationVariables = Exact<{
  id: string;
  name?: string | null | undefined;
  visibility?: SetVisibility | null | undefined;
}>;


export type CloneSetMutation = { cloneSet: { copied: number, skipped: number, set: { id: string, name: string } } };

export type ShopItemFieldsFragment = { id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> };

export type ShopItemsQueryVariables = Exact<{
  all?: boolean | null | undefined;
}>;


export type ShopItemsQuery = { shopItems: Array<{ id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> }> };

export type ShopLayoutFieldsFragment = { version: number, rest: ShopRest, rows: Array<{ height: ShopRowHeight, blocks: Array<{ width: number, columns: number, itemIds: Array<string> }> }> };

export type ShopLayoutQueryVariables = Exact<{
  all?: boolean | null | undefined;
}>;


export type ShopLayoutQuery = { shopLayout: { version: number, rest: ShopRest, rows: Array<{ height: ShopRowHeight, blocks: Array<{ width: number, columns: number, itemIds: Array<string> }> }> } | null };

export type SaveShopLayoutMutationVariables = Exact<{
  input: ShopLayoutInput;
}>;


export type SaveShopLayoutMutation = { saveShopLayout: { version: number, rest: ShopRest, rows: Array<{ height: ShopRowHeight, blocks: Array<{ width: number, columns: number, itemIds: Array<string> }> }> } };

export type ShopItemQueryVariables = Exact<{
  id: string;
}>;


export type ShopItemQuery = { shopItem: { id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> } | null };

export type ShopBannerFieldsFragment = { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null };

export type ShopStatusQueryVariables = Exact<{ [key: string]: never; }>;


export type ShopStatusQuery = { shopStatus: { paused: boolean, banner: { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null } | null } };

export type ShopSettingsFieldsFragment = { paused: boolean, pausedAt: string | null, bannerLive: boolean, updatedAt: string | null, banner: { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null } | null, updatedBy: { id: string, displayName: string } | null };

export type ShopSettingsQueryVariables = Exact<{ [key: string]: never; }>;


export type ShopSettingsQuery = { shopSettings: { paused: boolean, pausedAt: string | null, bannerLive: boolean, updatedAt: string | null, banner: { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null } | null, updatedBy: { id: string, displayName: string } | null } };

export type SetShopPausedMutationVariables = Exact<{
  paused: boolean;
}>;


export type SetShopPausedMutation = { setShopPaused: { paused: boolean, pausedAt: string | null, bannerLive: boolean, updatedAt: string | null, banner: { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null } | null, updatedBy: { id: string, displayName: string } | null } };

export type SetShopBannerMutationVariables = Exact<{
  input?: ShopBannerInput | null | undefined;
}>;


export type SetShopBannerMutation = { setShopBanner: { paused: boolean, pausedAt: string | null, bannerLive: boolean, updatedAt: string | null, banner: { text: string, linkUrl: string | null, tone: ShopBannerTone, version: number, enabled: boolean, startsAt: string | null, endsAt: string | null } | null, updatedBy: { id: string, displayName: string } | null } };

export type OrderFieldsFragment = { id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> };

export type StartCheckoutMutationVariables = Exact<{
  itemId: string;
  recipient?: RecipientInput | null | undefined;
  idempotencyKey?: string | null | undefined;
}>;


export type StartCheckoutMutation = { startCheckout: { transactionId: string, checkoutUrl: string | null, environment: string, provider: string, order: { id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> } } };

export type StartCartCheckoutMutationVariables = Exact<{
  lines: Array<CartLineInput> | CartLineInput;
  idempotencyKey?: string | null | undefined;
}>;


export type StartCartCheckoutMutation = { startCartCheckout: { transactionId: string, checkoutUrl: string | null, environment: string, provider: string, order: { id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> } } };

export type CartGiftCheckQueryVariables = Exact<{
  lines: Array<CartLineInput> | CartLineInput;
}>;


export type CartGiftCheckQuery = { cartGiftCheck: Array<{ itemId: string, recipientId: string, canReceive: boolean, owned: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> };

export type OrderQueryVariables = Exact<{
  id: string;
}>;


export type OrderQuery = { order: { id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> } | null };

export type MyOrdersQueryVariables = Exact<{
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type MyOrdersQuery = { myOrders: { total: number, items: Array<{ id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> }> } };

export type RedeemCodeMutationVariables = Exact<{
  code: string;
  idempotencyKey?: string | null | undefined;
}>;


export type RedeemCodeMutation = { redeemCode: { name: string, subscriptionDays: number | null, subscriptionEndsAt: string | null, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }>, checkout: { transactionId: string, checkoutUrl: string | null, environment: string, heldUntil: string, renews: boolean, provider: string, plan: SubscriptionPlan, freeUntil: string | null, replaces: boolean } | null } };

export type CreateShopItemMutationVariables = Exact<{
  input: ShopItemInput;
}>;


export type CreateShopItemMutation = { createShopItem: { id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> } };

export type UpdateShopItemMutationVariables = Exact<{
  id: string;
  input: ShopItemInput;
}>;


export type UpdateShopItemMutation = { updateShopItem: { id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> } };

export type DeleteShopItemMutationVariables = Exact<{
  id: string;
}>;


export type DeleteShopItemMutation = { deleteShopItem: boolean };

export type ArrangeShopItemsMutationVariables = Exact<{
  ids: Array<string> | string;
}>;


export type ArrangeShopItemsMutation = { arrangeShopItems: Array<{ id: string, name: string, description: string, priceCents: number, currency: string, polarProductId: string | null, subscriptionDays: number | null, activeFrom: string | null, activeTo: string | null, stockLimit: number | null, stockLeft: number | null, visible: boolean, sortOrder: number, available: boolean, owned: boolean, deleted: boolean, badges: Array<{ id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } }>, paints: Array<{ id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> }> };

export type AdminOrdersQueryVariables = Exact<{
  status?: OrderStatus | null | undefined;
  accountId?: string | null | undefined;
  itemId?: string | null | undefined;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type AdminOrdersQuery = { orders: { total: number, items: Array<{ provider: string, providerTransactionId: string | null, refundRejectedAt: string | null, id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> }> } };

export type RefundOrderMutationVariables = Exact<{
  id: string;
  reason: string;
}>;


export type RefundOrderMutation = { refundOrder: { provider: string, providerTransactionId: string | null, refundRejectedAt: string | null, id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> } };

export type RefundOrderLineMutationVariables = Exact<{
  orderId: string;
  lineId: string;
  reason: string;
}>;


export type RefundOrderLineMutation = { refundOrderLine: { provider: string, providerTransactionId: string | null, refundRejectedAt: string | null, id: string, gift: boolean, itemId: string, itemName: string, status: OrderStatus, amountCents: number, currency: string, paidTotalCents: number | null, paidCurrency: string | null, refundReason: string | null, createdAt: string, paidAt: string | null, refundedAt: string | null, failedAt: string | null, cart: boolean, soldOut: boolean, buyer: { id: string, displayName: string, avatar: string | null } | null, recipient: { id: string, displayName: string, avatar: string | null } | null, lines: Array<{ id: string, itemId: string, itemName: string, amountCents: number, status: OrderLineStatus, unfulfilledReason: string | null, refundReason: string | null, refundedAt: string | null, gift: boolean, recipient: { id: string, displayName: string, avatar: string | null } | null }> } };

export type CodeBatchFieldsFragment = { id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null };

export type CodeBatchesQueryVariables = Exact<{
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type CodeBatchesQuery = { codeBatches: { total: number, items: Array<{ id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null }> } };

export type CreateCodeBatchMutationVariables = Exact<{
  input: CodeBatchInput;
}>;


export type CreateCodeBatchMutation = { createCodeBatch: { codes: Array<string>, revealable: boolean, batch: { id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null } } };

export type DisableCodeBatchMutationVariables = Exact<{
  id: string;
}>;


export type DisableCodeBatchMutation = { disableCodeBatch: { id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null } };

export type DeleteCodeBatchMutationVariables = Exact<{
  id: string;
}>;


export type DeleteCodeBatchMutation = { deleteCodeBatch: boolean };

export type EnableCodeBatchMutationVariables = Exact<{
  id: string;
}>;


export type EnableCodeBatchMutation = { enableCodeBatch: { id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null } };

export type CodeBatchQueryVariables = Exact<{
  id: string;
}>;


export type CodeBatchQuery = { codeBatch: { id: string, name: string, prefix: string, itemId: string | null, itemName: string | null, badgeIds: Array<string>, paintIds: Array<string>, eventIds: Array<string>, codeCount: number, usesPerCode: number, redemptions: number, expiresAt: string | null, disabledAt: string | null, createdAt: string, custom: boolean, customCode: string | null, codeLength: number, maxUses: number | null, perAccountLimit: number | null, startsAt: string | null, note: string, subscriptionDays: number | null, skipCheckout: boolean, autoRenew: boolean, pending: number, disabledCodes: number, status: CodeBatchStatus, createdBy: { id: string, displayName: string } | null } | null };

export type RedeemCodesQueryVariables = Exact<{
  batchId: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type RedeemCodesQuery = { redeemCodes: { total: number, items: Array<{ id: string, hint: string, uses: number, pending: number, disabledAt: string | null, createdAt: string, revealable: boolean }> } };

export type RevealRedeemCodesMutationVariables = Exact<{
  batchId: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type RevealRedeemCodesMutation = { revealRedeemCodes: { total: number, items: Array<{ id: string, hint: string, code: string | null }> } };

export type SetRedeemCodeDisabledMutationVariables = Exact<{
  id: string;
  disabled: boolean;
}>;


export type SetRedeemCodeDisabledMutation = { setRedeemCodeDisabled: { id: string, hint: string, uses: number, pending: number, disabledAt: string | null, createdAt: string, revealable: boolean } };

export type CodeRedemptionsQueryVariables = Exact<{
  batchId: string;
  page?: number | null | undefined;
  perPage?: number | null | undefined;
}>;


export type CodeRedemptionsQuery = { codeRedemptions: { total: number, items: Array<{ codeId: string, codeHint: string, status: CodeRedemptionStatus, redeemedAt: string, completedAt: string | null, heldUntil: string | null, account: { id: string, displayName: string, avatar: string | null } | null }> } };

export type ShopCountsQueryVariables = Exact<{
  items: boolean;
  orders: boolean;
  codes: boolean;
}>;


export type ShopCountsQuery = { shopItems?: Array<{ id: string }>, orders?: { total: number }, codeBatches?: { total: number } };

export type SubscriptionFieldsFragment = { available: boolean, state: BillingState, paidUntil: string | null, renewsAt: string | null, canManage: boolean, trial: boolean };

export type SubscriptionPortalMutationVariables = Exact<{ [key: string]: never; }>;


export type SubscriptionPortalMutation = { subscriptionPortal: string };

export type AccountSubscriptionBillingQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSubscriptionBillingQuery = { accountSubscriptionBilling: { available: boolean, state: BillingState, paidUntil: string | null, renewsAt: string | null, canManage: boolean, trial: boolean } };

export type AnnouncementFieldsFragment = { id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null };

export type ActiveAnnouncementQueryVariables = Exact<{ [key: string]: never; }>;


export type ActiveAnnouncementQuery = { activeAnnouncement: { id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null };

export type ActivePopupsQueryVariables = Exact<{ [key: string]: never; }>;


export type ActivePopupsQuery = { activePopups: Array<{ id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> };

export type AnnouncementsQueryVariables = Exact<{ [key: string]: never; }>;


export type AnnouncementsQuery = { announcements: Array<{ id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null }> };

export type CreateAnnouncementMutationVariables = Exact<{
  input: AnnouncementInput;
}>;


export type CreateAnnouncementMutation = { createAnnouncement: { id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } };

export type UpdateAnnouncementMutationVariables = Exact<{
  id: string;
  input: AnnouncementInput;
}>;


export type UpdateAnnouncementMutation = { updateAnnouncement: { id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } };

export type EndAnnouncementMutationVariables = Exact<{
  id: string;
}>;


export type EndAnnouncementMutation = { endAnnouncement: { id: string, kind: AnnouncementKind, text: string, linkUrl: string | null, linkLabel: string | null, badgeId: string | null, types: Array<AnnouncementType>, title: string | null, details: string | null, startsAt: string | null, endsAt: string | null, endedAt: string | null, createdAt: string, updatedAt: string, live: boolean, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } };

export type NotificationPrefsQueryVariables = Exact<{ [key: string]: never; }>;


export type NotificationPrefsQuery = { myNotificationPrefs: Array<{ kind: string, notify: boolean, toast: boolean, required: boolean }> };

export type SetNotificationPrefsMutationVariables = Exact<{
  prefs: Array<NotificationPrefInput> | NotificationPrefInput;
}>;


export type SetNotificationPrefsMutation = { setNotificationPrefs: Array<{ kind: string, notify: boolean, toast: boolean, required: boolean }> };

export type SignInPlatformsQueryVariables = Exact<{ [key: string]: never; }>;


export type SignInPlatformsQuery = { signInPlatforms: Array<Platform> };

export type SentMessageFieldsFragment = { id: string, tone: StaffMessageTone, types: Array<AnnouncementType>, title: string, text: string, showSender: boolean, createdAt: string, withdrawnAt: string | null, recipientCount: number, seenCount: number, sentBy: { id: string, displayName: string, avatar: string | null } | null };

export type StaffMessagesQueryVariables = Exact<{
  before?: string | null | undefined;
  accountId?: string | null | undefined;
}>;


export type StaffMessagesQuery = { staffMessages: Array<{ id: string, tone: StaffMessageTone, types: Array<AnnouncementType>, title: string, text: string, showSender: boolean, createdAt: string, withdrawnAt: string | null, recipientCount: number, seenCount: number, sentBy: { id: string, displayName: string, avatar: string | null } | null }> };

export type StaffMessageRecipientsQueryVariables = Exact<{
  id: string;
}>;


export type StaffMessageRecipientsQuery = { staffMessageRecipients: Array<{ seenAt: string | null, account: { id: string, displayName: string, avatar: string | null } }> };

export type SendStaffMessageMutationVariables = Exact<{
  input: StaffMessageInput;
}>;


export type SendStaffMessageMutation = { sendStaffMessage: { id: string, tone: StaffMessageTone, types: Array<AnnouncementType>, title: string, text: string, showSender: boolean, createdAt: string, withdrawnAt: string | null, recipientCount: number, seenCount: number, sentBy: { id: string, displayName: string, avatar: string | null } | null } };

export type WithdrawStaffMessageMutationVariables = Exact<{
  id: string;
}>;


export type WithdrawStaffMessageMutation = { withdrawStaffMessage: boolean };

export type MyStaffMessagesQueryVariables = Exact<{ [key: string]: never; }>;


export type MyStaffMessagesQuery = { myStaffMessages: Array<{ id: string, tone: StaffMessageTone, title: string, text: string, senderName: string | null, open: Array<AnnouncementType>, createdAt: string }> };

export type CloseStaffMessageMutationVariables = Exact<{
  id: string;
  place: AnnouncementType;
}>;


export type CloseStaffMessageMutation = { closeStaffMessage: boolean };

export type PublicRestrictionQueryVariables = Exact<{
  accountId: string;
}>;


export type PublicRestrictionQuery = { publicRestriction: { wholeAccount: boolean, temporary: boolean } | null };

export type MyRestrictionsQueryVariables = Exact<{ [key: string]: never; }>;


export type MyRestrictionsQuery = { myRestrictions: Array<{ kind: OwnRestrictionKind, endsAt: string | null }> };

export type StaffNotesQueryVariables = Exact<{
  accountId: string;
}>;


export type StaffNotesQuery = { staffNotes: Array<{ id: string, authorId: string | null, body: string, createdAt: string }> };

export type AddStaffNoteMutationVariables = Exact<{
  accountId: string;
  body: string;
}>;


export type AddStaffNoteMutation = { addStaffNote: { id: string, authorId: string | null, body: string, createdAt: string } };

export type DeleteStaffNoteMutationVariables = Exact<{
  id: string;
}>;


export type DeleteStaffNoteMutation = { deleteStaffNote: boolean };

export type AccountSessionsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSessionsQuery = { accountSessions: Array<{ id: string, kind: SessionKind, device: string, createdAt: string, lastSeenAt: string, expiresAt: string }> };

export type SubscriptionPaymentFieldsFragment = { provider: string, polarOrderId: string, polarSubscriptionId: string, amountCents: number, currency: string, billingReason: string | null, granted: boolean, status: SubscriptionPaymentStatus, paidAt: string, refundRequestedAt: string | null, refundedAt: string | null };

export type AccountSubscriptionPaymentsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSubscriptionPaymentsQuery = { accountSubscriptionPayments: Array<{ provider: string, polarOrderId: string, polarSubscriptionId: string, amountCents: number, currency: string, billingReason: string | null, granted: boolean, status: SubscriptionPaymentStatus, paidAt: string, refundRequestedAt: string | null, refundedAt: string | null }> };

export type RefundSubscriptionPaymentMutationVariables = Exact<{
  polarOrderId: string;
  reason: string;
}>;


export type RefundSubscriptionPaymentMutation = { refundSubscriptionPayment: { provider: string, polarOrderId: string, polarSubscriptionId: string, amountCents: number, currency: string, billingReason: string | null, granted: boolean, status: SubscriptionPaymentStatus, paidAt: string, refundRequestedAt: string | null, refundedAt: string | null } };

export type GrantSubscriptionMutationVariables = Exact<{
  accountId: string;
  days: number;
  reason: string;
}>;


export type GrantSubscriptionMutation = { grantSubscription: { id: string, plan: string, state: SubscriptionState, startsAt: string, endsAt: string | null, source: string } };

export type StaffGiftFieldsFragment = { id: string, provider: string, kind: GiftKind, anonymous: boolean, status: GiftStatus, amountCents: number | null, currency: string | null, polarOrderId: string | null, checkoutId: string, createdAt: string, paidAt: string | null, refundRequestedAt: string | null, refundedAt: string | null, buyer: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null, recipient: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null };

export type AccountSubscriptionGiftsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSubscriptionGiftsQuery = { accountSubscriptionGifts: Array<{ id: string, provider: string, kind: GiftKind, anonymous: boolean, status: GiftStatus, amountCents: number | null, currency: string | null, polarOrderId: string | null, checkoutId: string, createdAt: string, paidAt: string | null, refundRequestedAt: string | null, refundedAt: string | null, buyer: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null, recipient: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null }> };

export type RefundSubscriptionGiftMutationVariables = Exact<{
  giftId: string;
  reason: string;
}>;


export type RefundSubscriptionGiftMutation = { refundSubscriptionGift: { id: string, provider: string, kind: GiftKind, anonymous: boolean, status: GiftStatus, amountCents: number | null, currency: string | null, polarOrderId: string | null, checkoutId: string, createdAt: string, paidAt: string | null, refundRequestedAt: string | null, refundedAt: string | null, buyer: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null, recipient: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null } };

export type AccountSubscriptionsQueryVariables = Exact<{
  accountId: string;
}>;


export type AccountSubscriptionsQuery = { accountSubscriptions: Array<{ id: string, plan: string, state: SubscriptionState, startsAt: string, endsAt: string | null, source: string }> };

export type GrantFieldsFragment = { kind: GrantKind, itemId: string, itemName: string, accountId: string, source: GrantSource, reason: string | null, grantedBy: string | null, grantedAt: string | null, orderId: string | null, orderName: string | null, orderStatus: string | null, codeBatchId: string | null, codeBatchName: string | null, rewardId: string | null, rewardMonths: number | null, months: number | null, revokedAt: string | null, revokedBy: string | null, revokeReason: string | null, active: boolean };

export type EntitlementGraphQueryVariables = Exact<{
  accountId: string;
}>;


export type EntitlementGraphQuery = { entitlementGraph: Array<{ kind: GrantKind, itemId: string, itemName: string, accountId: string, source: GrantSource, reason: string | null, grantedBy: string | null, grantedAt: string | null, orderId: string | null, orderName: string | null, orderStatus: string | null, codeBatchId: string | null, codeBatchName: string | null, rewardId: string | null, rewardMonths: number | null, months: number | null, revokedAt: string | null, revokedBy: string | null, revokeReason: string | null, active: boolean }> };

export type EntitlementHoldersQueryVariables = Exact<{
  kind: GrantKind;
  id: string;
}>;


export type EntitlementHoldersQuery = { entitlementHolders: Array<{ kind: GrantKind, itemId: string, itemName: string, accountId: string, source: GrantSource, reason: string | null, grantedBy: string | null, grantedAt: string | null, orderId: string | null, orderName: string | null, orderStatus: string | null, codeBatchId: string | null, codeBatchName: string | null, rewardId: string | null, rewardMonths: number | null, months: number | null, revokedAt: string | null, revokedBy: string | null, revokeReason: string | null, active: boolean }> };

export type StandingSettingsQueryVariables = Exact<{ [key: string]: never; }>;


export type StandingSettingsQuery = { standingSettings: { threshold: number, floor: number, decayFloor: number, deniedPenalty: number, removedPenalty: number, decayPoints: number, decayDays: number, step1Points: number, step1UpTo: number, step2Points: number, step2UpTo: number, step3Points: number, seasonalMinPoints: number, updatedAt: string | null, updatedBy: { id: string, displayName: string } | null }, standingSettingsDefaults: { threshold: number, floor: number, decayFloor: number, deniedPenalty: number, removedPenalty: number, decayPoints: number, decayDays: number, step1Points: number, step1UpTo: number, step2Points: number, step2UpTo: number, step3Points: number, seasonalMinPoints: number } };

export type StandingRulesQueryVariables = Exact<{ [key: string]: never; }>;


export type StandingRulesQuery = { standingSettings: { threshold: number, floor: number, decayFloor: number, deniedPenalty: number, removedPenalty: number, decayPoints: number, decayDays: number, step1Points: number, step1UpTo: number, step2Points: number, step2UpTo: number, step3Points: number, seasonalMinPoints: number } };

export type SetStandingSettingsMutationVariables = Exact<{
  input: StandingSettingsInput;
}>;


export type SetStandingSettingsMutation = { setStandingSettings: { threshold: number, floor: number, decayFloor: number, deniedPenalty: number, removedPenalty: number, decayPoints: number, decayDays: number, step1Points: number, step1UpTo: number, step2Points: number, step2UpTo: number, step3Points: number, seasonalMinPoints: number, updatedAt: string | null, updatedBy: { id: string, displayName: string } | null } };

export type StatDayFieldsFragment = { day: string, accountsNew: number, accountsTotal: number, linksTwitch: number, linksKick: number, linksDiscord: number, identitiesTwitch: number, identitiesKick: number, identitiesDiscord: number, activeAccounts: number, visitors: number, emotesUploaded: number, emotesImported: number, emotesApproved: number, emotesRejected: number, emotesLive: number, setAdds: number, setRemoves: number, slotsTotal: number, channelAdds: number, channelRemoves: number, channelsNew: number, channelsTotal: number, setsNew: number, setsTotal: number, reportsNew: number };

export type SiteStatsQueryVariables = Exact<{
  days?: number | null | undefined;
}>;


export type SiteStatsQuery = { siteStats: { rangeDays: number, from: string, to: string, updatedAt: string | null, activeSince: string | null, visitorsSince: string | null, days: Array<{ day: string, accountsNew: number, accountsTotal: number, linksTwitch: number, linksKick: number, linksDiscord: number, identitiesTwitch: number, identitiesKick: number, identitiesDiscord: number, activeAccounts: number, visitors: number, emotesUploaded: number, emotesImported: number, emotesApproved: number, emotesRejected: number, emotesLive: number, setAdds: number, setRemoves: number, slotsTotal: number, channelAdds: number, channelRemoves: number, channelsNew: number, channelsTotal: number, setsNew: number, setsTotal: number, reportsNew: number }>, previousDays: Array<{ day: string, accountsNew: number, accountsTotal: number, linksTwitch: number, linksKick: number, linksDiscord: number, identitiesTwitch: number, identitiesKick: number, identitiesDiscord: number, activeAccounts: number, visitors: number, emotesUploaded: number, emotesImported: number, emotesApproved: number, emotesRejected: number, emotesLive: number, setAdds: number, setRemoves: number, slotsTotal: number, channelAdds: number, channelRemoves: number, channelsNew: number, channelsTotal: number, setsNew: number, setsTotal: number, reportsNew: number }>, topEmotes: Array<{ channels: number, sets: number, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }>, mostAdded: Array<{ channelsAdded: number, channelsRemoved: number, emote: { id: string, name: string, host: string, animated: boolean, files: Array<{ name: string, format: ImageFormat, scale: number, width: number, height: number, size: number, isStatic: boolean }> } }> } };

export type SiteMoneyStatsQueryVariables = Exact<{
  days?: number | null | undefined;
}>;


export type SiteMoneyStatsQuery = { siteMoneyStats: { rangeDays: number, from: string, to: string, days: Array<{ day: string, orders: number, subscriptionPayments: number, subscribers: number, subsNew: number, subsRenewed: number, subsEnded: number, trialsStarted: number, trialsConverted: number, gifts: number, revenue: Array<{ currency: string, cents: number }> }>, previousDays: Array<{ day: string, orders: number, subscriptionPayments: number, subscribers: number, subsNew: number, subsRenewed: number, subsEnded: number, trialsStarted: number, trialsConverted: number, gifts: number, revenue: Array<{ currency: string, cents: number }> }> } };

export type InsightDayFieldsFragment = { day: string, cohortSize: number, cohortLinked: number, cohortEmoted: number, cohortBack7: number, cohortBack30: number, queuePending: number, reviewMedianMinutes: number, reviewP90Minutes: number, uploadsFailed: number, apiKeys: number, apiKeysUsed: number, appSignIns: number, webhookDeliveries: number, webhookFailures: number, rateLimited: number, wsPeak: number, wsAverage: number, requests: number, serverErrors: number, latencyP95Ms: number, searches: number, searchesEmpty: number, channelsTwitch: number, channelsKick: number, activeChannelsTwitch: number, activeChannelsKick: number, channelsNewTwitch: number, channelsNewKick: number };

export type SiteInsightsQueryVariables = Exact<{
  days?: number | null | undefined;
}>;


export type SiteInsightsQuery = { siteInsights: { rangeDays: number, from: string, to: string, since: string | null, returnsSince: string | null, days: Array<{ day: string, cohortSize: number, cohortLinked: number, cohortEmoted: number, cohortBack7: number, cohortBack30: number, queuePending: number, reviewMedianMinutes: number, reviewP90Minutes: number, uploadsFailed: number, apiKeys: number, apiKeysUsed: number, appSignIns: number, webhookDeliveries: number, webhookFailures: number, rateLimited: number, wsPeak: number, wsAverage: number, requests: number, serverErrors: number, latencyP95Ms: number, searches: number, searchesEmpty: number, channelsTwitch: number, channelsKick: number, activeChannelsTwitch: number, activeChannelsKick: number, channelsNewTwitch: number, channelsNewKick: number }>, previousDays: Array<{ day: string, cohortSize: number, cohortLinked: number, cohortEmoted: number, cohortBack7: number, cohortBack30: number, queuePending: number, reviewMedianMinutes: number, reviewP90Minutes: number, uploadsFailed: number, apiKeys: number, apiKeysUsed: number, appSignIns: number, webhookDeliveries: number, webhookFailures: number, rateLimited: number, wsPeak: number, wsAverage: number, requests: number, serverErrors: number, latencyP95Ms: number, searches: number, searchesEmpty: number, channelsTwitch: number, channelsKick: number, activeChannelsTwitch: number, activeChannelsKick: number, channelsNewTwitch: number, channelsNewKick: number }>, zeroSearches: Array<{ query: string, count: number }>, badges: Array<{ id: string, name: string, shown: number, owned: number }>, paints: Array<{ id: string, name: string, shown: number, owned: number }> } };

export type SubscriberRewardFieldsFragment = { id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> };

export type SubscriberRewardRunFieldsFragment = { id: string, trigger: SubscriberRunTrigger, state: SubscriberRunState, rewardId: string | null, launched: number, given: number, accounts: number, error: string | null, createdAt: string, startedAt: string | null, finishedAt: string | null, requestedBy: { id: string, displayName: string } | null };

export type SubscriberRewardsQueryVariables = Exact<{ [key: string]: never; }>;


export type SubscriberRewardsQuery = { subscriberRewards: { subscribers: number, waiting: number, nextRunAt: string, rewards: Array<{ id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> }>, openRun: { id: string, trigger: SubscriberRunTrigger, state: SubscriberRunState, rewardId: string | null, launched: number, given: number, accounts: number, error: string | null, createdAt: string, startedAt: string | null, finishedAt: string | null, requestedBy: { id: string, displayName: string } | null } | null, runs: Array<{ id: string, trigger: SubscriberRunTrigger, state: SubscriberRunState, rewardId: string | null, launched: number, given: number, accounts: number, error: string | null, createdAt: string, startedAt: string | null, finishedAt: string | null, requestedBy: { id: string, displayName: string } | null }> } };

export type SubscriberRewardPreviewQueryVariables = Exact<{
  minMonths: number;
  items: Array<SubscriberRewardItemInput> | SubscriberRewardItemInput;
}>;


export type SubscriberRewardPreviewQuery = { subscriberRewardPreview: { accounts: number, cosmetics: number } };

export type MySubscriberProgressQueryVariables = Exact<{ [key: string]: never; }>;


export type MySubscriberProgressQuery = { mySubscriberProgress: { subscribed: boolean, months: number, steps: Array<number>, nextStep: number | null } };

export type CreateSubscriberRewardMutationVariables = Exact<{
  input: SubscriberRewardInput;
}>;


export type CreateSubscriberRewardMutation = { createSubscriberReward: { id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type UpdateSubscriberRewardMutationVariables = Exact<{
  id: string;
  input: SubscriberRewardInput;
}>;


export type UpdateSubscriberRewardMutation = { updateSubscriberReward: { id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type DeleteSubscriberRewardMutationVariables = Exact<{
  id: string;
}>;


export type DeleteSubscriberRewardMutation = { deleteSubscriberReward: boolean };

export type EndSubscriberRewardMutationVariables = Exact<{
  id: string;
}>;


export type EndSubscriberRewardMutation = { endSubscriberReward: { id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type SetSubscriberRewardItemHiddenMutationVariables = Exact<{
  rewardId: string;
  kind: CosmeticKind;
  cosmeticId: string;
  hidden: boolean;
}>;


export type SetSubscriberRewardItemHiddenMutation = { setSubscriberRewardItemHidden: { id: string, minMonths: number, note: string | null, state: SubscriberRewardState, launchAt: string | null, launchedAt: string | null, endsAt: string | null, holders: number, waiting: number, createdAt: string, updatedAt: string, items: Array<{ kind: CosmeticKind, id: string, name: string, hiddenInHub: boolean, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type PushSubscriberRewardMutationVariables = Exact<{
  id: string;
}>;


export type PushSubscriberRewardMutation = { pushSubscriberReward: { id: string, trigger: SubscriberRunTrigger, state: SubscriberRunState, rewardId: string | null, launched: number, given: number, accounts: number, error: string | null, createdAt: string, startedAt: string | null, finishedAt: string | null, requestedBy: { id: string, displayName: string } | null } };

export type RunSubscriberRewardsMutationVariables = Exact<{ [key: string]: never; }>;


export type RunSubscriberRewardsMutation = { runSubscriberRewards: { id: string, trigger: SubscriberRunTrigger, state: SubscriberRunState, rewardId: string | null, launched: number, given: number, accounts: number, error: string | null, createdAt: string, startedAt: string | null, finishedAt: string | null, requestedBy: { id: string, displayName: string } | null } };

export type HubBillingFieldsFragment = { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> };

export type GiftPartyFieldsFragment = { id: string, displayName: string, login: string, platform: Platform, avatar: string | null };

export type MySubscriptionQueryVariables = Exact<{ [key: string]: never; }>;


export type MySubscriptionQuery = { mySubscription: { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> } };

export type StartSubscriptionCheckoutMutationVariables = Exact<{
  plan: SubscriptionPlan;
}>;


export type StartSubscriptionCheckoutMutation = { startSubscriptionCheckout: { transactionId: string, checkoutUrl: string, provider: string, giftId: string | null } };

export type MoveSubscriptionMutationVariables = Exact<{ [key: string]: never; }>;


export type MoveSubscriptionMutation = { moveSubscription: { transactionId: string, checkoutUrl: string, provider: string, giftId: string | null } };

export type CancelSubscriptionMutationVariables = Exact<{ [key: string]: never; }>;


export type CancelSubscriptionMutation = { cancelSubscription: { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> } };

export type ResumeSubscriptionMutationVariables = Exact<{ [key: string]: never; }>;


export type ResumeSubscriptionMutation = { resumeSubscription: { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> } };

export type ChangeSubscriptionPlanMutationVariables = Exact<{
  plan: SubscriptionPlan;
}>;


export type ChangeSubscriptionPlanMutation = { changeSubscriptionPlan: { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> } };

export type KeepSubscriptionPlanMutationVariables = Exact<{ [key: string]: never; }>;


export type KeepSubscriptionPlanMutation = { keepSubscriptionPlan: { available: boolean, state: BillingState, plan: SubscriptionPlan | null, nextPlan: SubscriptionPlan | null, nextPlanAt: string | null, paidUntil: string | null, renewsAt: string | null, chargeMovedFrom: string | null, chargeMovingTo: string | null, nextChargeCents: number | null, nextChargeCurrency: string | null, canManage: boolean, canMove: boolean, moved: boolean, trial: boolean, offers: Array<{ plan: SubscriptionPlan, priceCents: number | null, currency: string | null }>, giftOffers: Array<{ kind: GiftKind, months: number, days: number, priceCents: number | null, currency: string | null }> } };

export type HubCosmeticFieldsFragment = { kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null };

export type HubProgressQueryVariables = Exact<{ [key: string]: never; }>;


export type HubProgressQuery = { mySubscriberProgress: { subscribed: boolean, months: number, steps: Array<number>, nextStep: number | null, totalDays: number, reachedStep: number | null, nextStepAt: string | null, reachedPending: number, nextRunAt: string, changesInSeconds: number | null, currentCosmetics: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }>, reachedCosmetics: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }>, nextCosmetics: Array<{ kind: CosmeticKind, id: string, name: string, badge: { id: string, name: string, tooltip: string, requiresSubscription: boolean, createdAt: string, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } } | null, paint: { id: string, name: string, kind: PaintKind, requiresSubscription: boolean, createdAt: string, angle: number, repeat: boolean, shape: PaintShape, color: string | null, stops: Array<{ at: number, color: string }>, shadows: Array<{ x: number, y: number, radius: number, color: string }>, image: { id: string, kind: CosmeticKind, host: string, animated: boolean, ready: boolean, width: number, height: number, files: Array<{ name: string, width: number, height: number, isStatic: boolean }> } | null } | null }> } };

export type MyReceivedGiftsQueryVariables = Exact<{
  limit?: number | null | undefined;
}>;


export type MyReceivedGiftsQuery = { myReceivedGifts: Array<{ id: string, kind: GiftKind, anonymous: boolean, startsAt: string | null, endsAt: string | null, state: ReceivedGiftState, from: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null }> };

export type MySentGiftsQueryVariables = Exact<{
  limit?: number | null | undefined;
}>;


export type MySentGiftsQuery = { mySentGifts: Array<{ id: string, kind: GiftKind, anonymous: boolean, status: GiftStatus, createdAt: string, paidAt: string | null, checkoutId: string, recipient: { id: string, displayName: string, login: string, platform: Platform, avatar: string | null } | null }> };

export type StartGiftCheckoutMutationVariables = Exact<{
  recipientId: string;
  kind: GiftKind;
  anonymous: boolean;
  recipientPlatform?: Platform | null | undefined;
  recipientLogin?: string | null | undefined;
}>;


export type StartGiftCheckoutMutation = { startGiftCheckout: { transactionId: string, checkoutUrl: string, provider: string, giftId: string | null } };

export type PersonCountFieldsFragment = { count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> };

export type ActivityTopActorsQueryVariables = Exact<{
  accountId?: string | null | undefined;
  emoteId?: string | null | undefined;
  filter?: ActivityFilter | null | undefined;
  limit?: number | null | undefined;
}>;


export type ActivityTopActorsQuery = { activityTopActors: Array<{ count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> };

export type AuditTopPeopleQueryVariables = Exact<{
  by?: AuditPersonRole | null | undefined;
  targetKind?: string | null | undefined;
  targetId?: string | null | undefined;
  actorId?: string | null | undefined;
  action?: string | null | undefined;
  actions?: Array<string> | string | null | undefined;
  since?: string | null | undefined;
  until?: string | null | undefined;
  limit?: number | null | undefined;
}>;


export type AuditTopPeopleQuery = { auditTopPeople: Array<{ count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> };

export type OrderTopBuyersQueryVariables = Exact<{
  status?: OrderStatus | null | undefined;
  itemId?: string | null | undefined;
  limit?: number | null | undefined;
}>;


export type OrderTopBuyersQuery = { orderTopBuyers: Array<{ count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> };

export type ReviewTopUploadersQueryVariables = Exact<{
  filter?: ReviewQueueFilter | null | undefined;
  limit?: number | null | undefined;
}>;


export type ReviewTopUploadersQuery = { reviewTopUploaders: Array<{ count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> };

export type EntitlementTopHoldersQueryVariables = Exact<{
  limit?: number | null | undefined;
}>;


export type EntitlementTopHoldersQuery = { entitlementTopHolders: Array<{ count: number, account: { id: string, displayName: string, avatar: string | null }, identities: Array<{ platform: Platform, login: string, displayName: string }> }> };

export class TypedDocumentString<TResult, TVariables>
  extends String
  implements DocumentTypeDecoration<TResult, TVariables>
{
  __apiType?: NonNullable<DocumentTypeDecoration<TResult, TVariables>['__apiType']>;
  private value: string;
  public __meta__?: Record<string, any> | undefined;

  constructor(value: string, __meta__?: Record<string, any> | undefined) {
    super(value);
    this.value = value;
    this.__meta__ = __meta__;
  }

  override toString(): string & DocumentTypeDecoration<TResult, TVariables> {
    return this.value;
  }
}
export const StudioPaintFieldsFragmentDoc = new TypedDocumentString(`
    fragment StudioPaintFields on Paint {
  id
  name
  kind
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    id
    host
    ready
    width
    height
    animated
    files {
      name
      format
      scale
      width
      height
      isStatic
    }
  }
  updatedAt
}
    `, {"fragmentName":"StudioPaintFields"}) as unknown as TypedDocumentString<StudioPaintFieldsFragment, unknown>;
export const CosmeticImageFieldsFragmentDoc = new TypedDocumentString(`
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
    `, {"fragmentName":"CosmeticImageFields"}) as unknown as TypedDocumentString<CosmeticImageFieldsFragment, unknown>;
export const AdminEventRowFragmentDoc = new TypedDocumentString(`
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`, {"fragmentName":"AdminEventRow"}) as unknown as TypedDocumentString<AdminEventRowFragment, unknown>;
export const AdminEventFieldsFragmentDoc = new TypedDocumentString(`
    fragment AdminEventFields on EmoteEvent {
  ...AdminEventRow
  set {
    emotes {
      name
      emote {
        id
        name
      }
    }
  }
}
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`, {"fragmentName":"AdminEventFields"}) as unknown as TypedDocumentString<AdminEventFieldsFragment, unknown>;
export const BadgeFieldsFragmentDoc = new TypedDocumentString(`
    fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`, {"fragmentName":"BadgeFields"}) as unknown as TypedDocumentString<BadgeFieldsFragment, unknown>;
export const PaintFieldsFragmentDoc = new TypedDocumentString(`
    fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`, {"fragmentName":"PaintFields"}) as unknown as TypedDocumentString<PaintFieldsFragment, unknown>;
export const EventGiftGoalFieldsFragmentDoc = new TypedDocumentString(`
    fragment EventGiftGoalFields on EventGiftGoal {
  id
  eventId
  giftsNeeded
  countsFrom
  countsUntil
  note
  reached
  createdAt
  updatedAt
  items {
    kind
    id
    name
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`, {"fragmentName":"EventGiftGoalFields"}) as unknown as TypedDocumentString<EventGiftGoalFieldsFragment, unknown>;
export const AvatarFilesFragmentDoc = new TypedDocumentString(`
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
    `, {"fragmentName":"AvatarFiles"}) as unknown as TypedDocumentString<AvatarFilesFragment, unknown>;
export const AvatarPictureFieldsFragmentDoc = new TypedDocumentString(`
    fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}`, {"fragmentName":"AvatarPictureFields"}) as unknown as TypedDocumentString<AvatarPictureFieldsFragment, unknown>;
export const MyAvatarsFieldsFragmentDoc = new TypedDocumentString(`
    fragment MyAvatarsFields on MyAvatars {
  subscribed
  currentId
  animated
  fallbackPlatform
  fallbackAvatar
  blocked {
    until
  }
  limits {
    maxBytes
    maxSide
    maxFrames
    maxDurationMs
    history
    uploadsPerHour
  }
  pictures {
    ...AvatarPictureFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}`, {"fragmentName":"MyAvatarsFields"}) as unknown as TypedDocumentString<MyAvatarsFieldsFragment, unknown>;
export const AdminAvatarFieldsFragmentDoc = new TypedDocumentString(`
    fragment AdminAvatarFields on AdminAvatar {
  shown
  pictures
  current {
    ...AvatarPictureFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}`, {"fragmentName":"AdminAvatarFields"}) as unknown as TypedDocumentString<AdminAvatarFieldsFragment, unknown>;
export const BugReportFieldsFragmentDoc = new TypedDocumentString(`
    fragment BugReportFields on BugReport {
  id
  summary
  details
  page
  client
  status
  priority
  reporter {
    id
    displayName
    avatar
  }
  assignee {
    id
    displayName
    avatar
  }
  createdAt
  updatedAt
  doneAt
}
    `, {"fragmentName":"BugReportFields"}) as unknown as TypedDocumentString<BugReportFieldsFragment, unknown>;
export const CampaignFieldsFragmentDoc = new TypedDocumentString(`
    fragment CampaignFields on Campaign {
  id
  name
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  repeat
  enabled
  startsAt
  endsAt
  note
  active
  triggered
  started
  claimed
  createdAt
  updatedAt
}
    `, {"fragmentName":"CampaignFields"}) as unknown as TypedDocumentString<CampaignFieldsFragment, unknown>;
export const CampaignOfferFieldsFragmentDoc = new TypedDocumentString(`
    fragment CampaignOfferFields on CampaignOffer {
  campaignId
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  endsAt
  state
  dismissed
  reason
  claimedAt
  trialStartsAt
  moves
  firstPaymentAt
}
    `, {"fragmentName":"CampaignOfferFields"}) as unknown as TypedDocumentString<CampaignOfferFieldsFragment, unknown>;
export const CampaignRuleFieldsFragmentDoc = new TypedDocumentString(`
    fragment CampaignRuleFields on CampaignRule {
  id
  name
  event
  enabled
  oncePerAccount
  startsAt
  endsAt
  givesCampaignId
  givesTrigger
  json
  fired
  lastFiredAt
  createdAt
  updatedAt
}
    `, {"fragmentName":"CampaignRuleFields"}) as unknown as TypedDocumentString<CampaignRuleFieldsFragment, unknown>;
export const DeckCosmeticsFieldsFragmentDoc = new TypedDocumentString(`
    fragment DeckCosmeticsFields on DeckCosmetics {
  available
  twitchId
  picked
  shown
  badges {
    id
    title
    number
    animated
    images {
      size
      url
    }
    animatedImages {
      size
      url
    }
  }
  plus {
    active
    status
    shown
    live {
      size
      url
    }
  }
}
    `, {"fragmentName":"DeckCosmeticsFields"}) as unknown as TypedDocumentString<DeckCosmeticsFieldsFragment, unknown>;
export const StaffDeveloperAppFieldsFragmentDoc = new TypedDocumentString(`
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}
    `, {"fragmentName":"StaffDeveloperAppFields"}) as unknown as TypedDocumentString<StaffDeveloperAppFieldsFragment, unknown>;
export const DeveloperAppFieldsFragmentDoc = new TypedDocumentString(`
    fragment DeveloperAppFields on DeveloperApp {
  id
  clientId
  name
  description
  homepage
  scopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  revokedAt
  revokedReason
  blockedScopes
}
    `, {"fragmentName":"DeveloperAppFields"}) as unknown as TypedDocumentString<DeveloperAppFieldsFragment, unknown>;
export const WebhookFieldsFragmentDoc = new TypedDocumentString(`
    fragment WebhookFields on Webhook {
  id
  url
  events
  enabled
  disabledReason
  failedDeliveries
  createdAt
}
    `, {"fragmentName":"WebhookFields"}) as unknown as TypedDocumentString<WebhookFieldsFragment, unknown>;
export const AccountEditorFieldsFragmentDoc = new TypedDocumentString(`
    fragment AccountEditorFields on AccountEditor {
  account {
    id
    displayName
    avatar
  }
  permissions
  allSets
  setIds
  grantedBy {
    id
    displayName
  }
  grantedAt
}
    `, {"fragmentName":"AccountEditorFields"}) as unknown as TypedDocumentString<AccountEditorFieldsFragment, unknown>;
export const GlobalSetsFieldsFragmentDoc = new TypedDocumentString(`
    fragment GlobalSetsFields on GlobalSets {
  activeId
  returnSetId
  returnAt
  sets {
    id
    name
    emoteCount
    capacity
    active
    createdAt
  }
  schedule {
    setId
    startsAt
    endsAt
    revertSetId
  }
}
    `, {"fragmentName":"GlobalSetsFields"}) as unknown as TypedDocumentString<GlobalSetsFieldsFragment, unknown>;
export const ImportJobFieldsFragmentDoc = new TypedDocumentString(`
    fragment ImportJobFields on ImportJob {
  id
  provider
  state
  total
  done
  imported
  skipped
  failed
  error
  createdAt
  finishedAt
  items {
    externalId
    name
    outcome
    reason
    emoteId
  }
}
    `, {"fragmentName":"ImportJobFields"}) as unknown as TypedDocumentString<ImportJobFieldsFragment, unknown>;
export const IssuedTokenFieldsFragmentDoc = new TypedDocumentString(`
    fragment IssuedTokenFields on IssuedToken {
  id
  name
  createdAt
  expiresAt
  expired
  revealedAt
  lastUsedAt
}
    `, {"fragmentName":"IssuedTokenFields"}) as unknown as TypedDocumentString<IssuedTokenFieldsFragment, unknown>;
export const IpRestrictionFieldsFragmentDoc = new TypedDocumentString(`
    fragment IpRestrictionFields on IpRestriction {
  id
  address
  kind
  reason
  endsAt
  createdAt
  createdBy
}
    `, {"fragmentName":"IpRestrictionFields"}) as unknown as TypedDocumentString<IpRestrictionFieldsFragment, unknown>;
export const OfflineScreenFieldsFragmentDoc = new TypedDocumentString(`
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
    `, {"fragmentName":"OfflineScreenFields"}) as unknown as TypedDocumentString<OfflineScreenFieldsFragment, unknown>;
export const MyOfflineScreensFieldsFragmentDoc = new TypedDocumentString(`
    fragment MyOfflineScreensFields on MyOfflineScreens {
  enabled
  subscribed
  twitch
  kick
  uploadsLeft
  current {
    ...OfflineScreenFields
  }
  history {
    ...OfflineScreenFields
  }
  blocked {
    until
  }
  limits {
    maxBytes
    minDurationMs
    maxDurationMs
    minWidth
    minHeight
    maxWidth
    maxHeight
    history
    uploadsPerDay
    formats
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}`, {"fragmentName":"MyOfflineScreensFields"}) as unknown as TypedDocumentString<MyOfflineScreensFieldsFragment, unknown>;
export const AdminOfflineScreenFieldsFragmentDoc = new TypedDocumentString(`
    fragment AdminOfflineScreenFields on AdminOfflineScreen {
  shown
  screens
  current {
    ...OfflineScreenFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}`, {"fragmentName":"AdminOfflineScreenFields"}) as unknown as TypedDocumentString<AdminOfflineScreenFieldsFragment, unknown>;
export const PlannerFieldsFragmentDoc = new TypedDocumentString(`
    fragment PlannerFields on PlannerTask {
  id
  title
  notes
  milestone
  assigneeId
  assigneeName
  deadline
  status
  revision
}
    `, {"fragmentName":"PlannerFields"}) as unknown as TypedDocumentString<PlannerFieldsFragment, unknown>;
export const EmoteFieldsFragmentDoc = new TypedDocumentString(`
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
    `, {"fragmentName":"EmoteFields"}) as unknown as TypedDocumentString<EmoteFieldsFragment, unknown>;
export const ReportedPictureFieldsFragmentDoc = new TypedDocumentString(`
    fragment ReportedPictureFields on ReportedPicture {
  sha256
  current
  blocked
  account {
    id
    displayName
    avatar
  }
  picture {
    id
    state
    animated
    width
    height
    createdAt
    files {
      ...AvatarFiles
    }
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}`, {"fragmentName":"ReportedPictureFields"}) as unknown as TypedDocumentString<ReportedPictureFieldsFragment, unknown>;
export const ReportFieldsFragmentDoc = new TypedDocumentString(`
    fragment ReportFields on Report {
  id
  kind
  reason
  reporterId
  state
  resolution
  createdAt
  resolvedAt
  emote {
    ...EmoteFields
  }
  picture {
    ...ReportedPictureFields
  }
  offlineScreen {
    ...OfflineScreenFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment ReportedPictureFields on ReportedPicture {
  sha256
  current
  blocked
  account {
    id
    displayName
    avatar
  }
  picture {
    id
    state
    animated
    width
    height
    createdAt
    files {
      ...AvatarFiles
    }
  }
}`, {"fragmentName":"ReportFields"}) as unknown as TypedDocumentString<ReportFieldsFragment, unknown>;
export const KarmaHistoryFieldsFragmentDoc = new TypedDocumentString(`
    fragment KarmaHistoryFields on KarmaHistory {
  events {
    at
    kind
    delta
    pointsAfter
    streakAfter
    emoteId
    emoteName
    derived
  }
  series {
    at
    points
  }
}
    `, {"fragmentName":"KarmaHistoryFields"}) as unknown as TypedDocumentString<KarmaHistoryFieldsFragment, unknown>;
export const KarmaFieldsFragmentDoc = new TypedDocumentString(`
    fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}
    `, {"fragmentName":"KarmaFields"}) as unknown as TypedDocumentString<KarmaFieldsFragment, unknown>;
export const RoleFieldsFragmentDoc = new TypedDocumentString(`
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}
    `, {"fragmentName":"RoleFields"}) as unknown as TypedDocumentString<RoleFieldsFragment, unknown>;
export const RoleLimitFieldsFragmentDoc = new TypedDocumentString(`
    fragment RoleLimitFields on RoleLimit {
  key
  group
  default
  max
  windowSeconds
  value
}
    `, {"fragmentName":"RoleLimitFields"}) as unknown as TypedDocumentString<RoleLimitFieldsFragment, unknown>;
export const MediaLimitFieldsFragmentDoc = new TypedDocumentString(`
    fragment MediaLimitFields on MediaLimits {
  maxBytes
  maxSide
  maxFrames
  maxFps
  maxTotalPixels
  maxDurationMs
  minSide
  maxAspect
  maxTall
  maxServedSide
}
    `, {"fragmentName":"MediaLimitFields"}) as unknown as TypedDocumentString<MediaLimitFieldsFragment, unknown>;
export const SeasonFieldsFragmentDoc = new TypedDocumentString(`
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
    `, {"fragmentName":"SeasonFields"}) as unknown as TypedDocumentString<SeasonFieldsFragment, unknown>;
export const SeasonalLinkFieldsFragmentDoc = new TypedDocumentString(`
    fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`, {"fragmentName":"SeasonalLinkFields"}) as unknown as TypedDocumentString<SeasonalLinkFieldsFragment, unknown>;
export const EmoteFamilyFieldsFragmentDoc = new TypedDocumentString(`
    fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`, {"fragmentName":"EmoteFamilyFields"}) as unknown as TypedDocumentString<EmoteFamilyFieldsFragment, unknown>;
export const SetFieldsFragmentDoc = new TypedDocumentString(`
    fragment SetFields on EmoteSet {
  id
  name
  kind
  isDefault
  isExtra
  visibility
  capacity
  slotsUsed
  owner {
    id
    displayName
    avatar
  }
}
    `, {"fragmentName":"SetFields"}) as unknown as TypedDocumentString<SetFieldsFragment, unknown>;
export const SetSchedulesFieldsFragmentDoc = new TypedDocumentString(`
    fragment SetSchedulesFields on SetSchedules {
  schedules {
    id
    setId
    setName
    kind
    timeZone
    startsAt
    endsAt
    days
    startTime
    endTime
  }
  activeSetId
  activeSetName
  runningId
  returnSetId
  next {
    at
    starts
    setId
    setName
  }
}
    `, {"fragmentName":"SetSchedulesFields"}) as unknown as TypedDocumentString<SetSchedulesFieldsFragment, unknown>;
export const SetThemesFieldsFragmentDoc = new TypedDocumentString(`
    fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`, {"fragmentName":"SetThemesFields"}) as unknown as TypedDocumentString<SetThemesFieldsFragment, unknown>;
export const SetMemberFieldsFragmentDoc = new TypedDocumentString(`
    fragment SetMemberFields on SetEmote {
  name
  zeroWidth
  addedAt
  emote {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`, {"fragmentName":"SetMemberFields"}) as unknown as TypedDocumentString<SetMemberFieldsFragment, unknown>;
export const ShopItemFieldsFragmentDoc = new TypedDocumentString(`
    fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`, {"fragmentName":"ShopItemFields"}) as unknown as TypedDocumentString<ShopItemFieldsFragment, unknown>;
export const ShopLayoutFieldsFragmentDoc = new TypedDocumentString(`
    fragment ShopLayoutFields on ShopLayout {
  version
  rest
  rows {
    height
    blocks {
      width
      columns
      itemIds
    }
  }
}
    `, {"fragmentName":"ShopLayoutFields"}) as unknown as TypedDocumentString<ShopLayoutFieldsFragment, unknown>;
export const ShopBannerFieldsFragmentDoc = new TypedDocumentString(`
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}
    `, {"fragmentName":"ShopBannerFields"}) as unknown as TypedDocumentString<ShopBannerFieldsFragment, unknown>;
export const ShopSettingsFieldsFragmentDoc = new TypedDocumentString(`
    fragment ShopSettingsFields on ShopSettings {
  paused
  pausedAt
  banner {
    ...ShopBannerFields
  }
  bannerLive
  updatedAt
  updatedBy {
    id
    displayName
  }
}
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}`, {"fragmentName":"ShopSettingsFields"}) as unknown as TypedDocumentString<ShopSettingsFieldsFragment, unknown>;
export const OrderFieldsFragmentDoc = new TypedDocumentString(`
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}
    `, {"fragmentName":"OrderFields"}) as unknown as TypedDocumentString<OrderFieldsFragment, unknown>;
export const CodeBatchFieldsFragmentDoc = new TypedDocumentString(`
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}
    `, {"fragmentName":"CodeBatchFields"}) as unknown as TypedDocumentString<CodeBatchFieldsFragment, unknown>;
export const SubscriptionFieldsFragmentDoc = new TypedDocumentString(`
    fragment SubscriptionFields on SubscriptionBilling {
  available
  state
  paidUntil
  renewsAt
  canManage
  trial
}
    `, {"fragmentName":"SubscriptionFields"}) as unknown as TypedDocumentString<SubscriptionFieldsFragment, unknown>;
export const AnnouncementFieldsFragmentDoc = new TypedDocumentString(`
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}
    `, {"fragmentName":"AnnouncementFields"}) as unknown as TypedDocumentString<AnnouncementFieldsFragment, unknown>;
export const SentMessageFieldsFragmentDoc = new TypedDocumentString(`
    fragment SentMessageFields on SentStaffMessage {
  id
  tone
  types
  title
  text
  showSender
  sentBy {
    id
    displayName
    avatar
  }
  createdAt
  withdrawnAt
  recipientCount
  seenCount
}
    `, {"fragmentName":"SentMessageFields"}) as unknown as TypedDocumentString<SentMessageFieldsFragment, unknown>;
export const SubscriptionPaymentFieldsFragmentDoc = new TypedDocumentString(`
    fragment SubscriptionPaymentFields on SubscriptionPayment {
  provider
  polarOrderId
  polarSubscriptionId
  amountCents
  currency
  billingReason
  granted
  status
  paidAt
  refundRequestedAt
  refundedAt
}
    `, {"fragmentName":"SubscriptionPaymentFields"}) as unknown as TypedDocumentString<SubscriptionPaymentFieldsFragment, unknown>;
export const GiftPartyFieldsFragmentDoc = new TypedDocumentString(`
    fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}
    `, {"fragmentName":"GiftPartyFields"}) as unknown as TypedDocumentString<GiftPartyFieldsFragment, unknown>;
export const StaffGiftFieldsFragmentDoc = new TypedDocumentString(`
    fragment StaffGiftFields on StaffGift {
  id
  provider
  kind
  anonymous
  status
  amountCents
  currency
  polarOrderId
  checkoutId
  createdAt
  paidAt
  refundRequestedAt
  refundedAt
  buyer {
    ...GiftPartyFields
  }
  recipient {
    ...GiftPartyFields
  }
}
    fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}`, {"fragmentName":"StaffGiftFields"}) as unknown as TypedDocumentString<StaffGiftFieldsFragment, unknown>;
export const GrantFieldsFragmentDoc = new TypedDocumentString(`
    fragment GrantFields on EntitlementGrant {
  kind
  itemId
  itemName
  accountId
  source
  reason
  grantedBy
  grantedAt
  orderId
  orderName
  orderStatus
  codeBatchId
  codeBatchName
  rewardId
  rewardMonths
  months
  revokedAt
  revokedBy
  revokeReason
  active
}
    `, {"fragmentName":"GrantFields"}) as unknown as TypedDocumentString<GrantFieldsFragment, unknown>;
export const StatDayFieldsFragmentDoc = new TypedDocumentString(`
    fragment StatDayFields on StatDay {
  day
  accountsNew
  accountsTotal
  linksTwitch
  linksKick
  linksDiscord
  identitiesTwitch
  identitiesKick
  identitiesDiscord
  activeAccounts
  visitors
  emotesUploaded
  emotesImported
  emotesApproved
  emotesRejected
  emotesLive
  setAdds
  setRemoves
  slotsTotal
  channelAdds
  channelRemoves
  channelsNew
  channelsTotal
  setsNew
  setsTotal
  reportsNew
}
    `, {"fragmentName":"StatDayFields"}) as unknown as TypedDocumentString<StatDayFieldsFragment, unknown>;
export const InsightDayFieldsFragmentDoc = new TypedDocumentString(`
    fragment InsightDayFields on InsightDay {
  day
  cohortSize
  cohortLinked
  cohortEmoted
  cohortBack7
  cohortBack30
  queuePending
  reviewMedianMinutes
  reviewP90Minutes
  uploadsFailed
  apiKeys
  apiKeysUsed
  appSignIns
  webhookDeliveries
  webhookFailures
  rateLimited
  wsPeak
  wsAverage
  requests
  serverErrors
  latencyP95Ms
  searches
  searchesEmpty
  channelsTwitch
  channelsKick
  activeChannelsTwitch
  activeChannelsKick
  channelsNewTwitch
  channelsNewKick
}
    `, {"fragmentName":"InsightDayFields"}) as unknown as TypedDocumentString<InsightDayFieldsFragment, unknown>;
export const SubscriberRewardFieldsFragmentDoc = new TypedDocumentString(`
    fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`, {"fragmentName":"SubscriberRewardFields"}) as unknown as TypedDocumentString<SubscriberRewardFieldsFragment, unknown>;
export const SubscriberRewardRunFieldsFragmentDoc = new TypedDocumentString(`
    fragment SubscriberRewardRunFields on SubscriberRewardRun {
  id
  trigger
  state
  rewardId
  requestedBy {
    id
    displayName
  }
  launched
  given
  accounts
  error
  createdAt
  startedAt
  finishedAt
}
    `, {"fragmentName":"SubscriberRewardRunFields"}) as unknown as TypedDocumentString<SubscriberRewardRunFieldsFragment, unknown>;
export const HubBillingFieldsFragmentDoc = new TypedDocumentString(`
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}
    `, {"fragmentName":"HubBillingFields"}) as unknown as TypedDocumentString<HubBillingFieldsFragment, unknown>;
export const HubCosmeticFieldsFragmentDoc = new TypedDocumentString(`
    fragment HubCosmeticFields on SubscriberRewardItem {
  kind
  id
  name
  badge {
    ...BadgeFields
  }
  paint {
    ...PaintFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`, {"fragmentName":"HubCosmeticFields"}) as unknown as TypedDocumentString<HubCosmeticFieldsFragment, unknown>;
export const PersonCountFieldsFragmentDoc = new TypedDocumentString(`
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}
    `, {"fragmentName":"PersonCountFields"}) as unknown as TypedDocumentString<PersonCountFieldsFragment, unknown>;
export const StudioPaintsDocument = new TypedDocumentString(`
    query StudioPaints {
  cosmetics {
    paints {
      ...StudioPaintFields
    }
  }
}
    fragment StudioPaintFields on Paint {
  id
  name
  kind
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    id
    host
    ready
    width
    height
    animated
    files {
      name
      format
      scale
      width
      height
      isStatic
    }
  }
  updatedAt
}`) as unknown as TypedDocumentString<StudioPaintsQuery, StudioPaintsQueryVariables>;
export const StudioCreatePaintDocument = new TypedDocumentString(`
    mutation StudioCreatePaint($input: PaintInput!) {
  createPaint(input: $input) {
    ...StudioPaintFields
  }
}
    fragment StudioPaintFields on Paint {
  id
  name
  kind
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    id
    host
    ready
    width
    height
    animated
    files {
      name
      format
      scale
      width
      height
      isStatic
    }
  }
  updatedAt
}`) as unknown as TypedDocumentString<StudioCreatePaintMutation, StudioCreatePaintMutationVariables>;
export const StudioUpdatePaintDocument = new TypedDocumentString(`
    mutation StudioUpdatePaint($id: String!, $input: PaintInput!) {
  updatePaint(id: $id, input: $input) {
    ...StudioPaintFields
  }
}
    fragment StudioPaintFields on Paint {
  id
  name
  kind
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    id
    host
    ready
    width
    height
    animated
    files {
      name
      format
      scale
      width
      height
      isStatic
    }
  }
  updatedAt
}`) as unknown as TypedDocumentString<StudioUpdatePaintMutation, StudioUpdatePaintMutationVariables>;
export const StudioCosmeticImageDocument = new TypedDocumentString(`
    query StudioCosmeticImage($id: String!) {
  cosmeticImage(id: $id) {
    id
    host
    ready
    width
    height
    animated
    files {
      name
      format
      scale
      width
      height
      isStatic
    }
  }
}
    `) as unknown as TypedDocumentString<StudioCosmeticImageQuery, StudioCosmeticImageQueryVariables>;
export const StudioHistoryDocument = new TypedDocumentString(`
    query StudioHistory {
  paintStudioHistory
}
    `) as unknown as TypedDocumentString<StudioHistoryQuery, StudioHistoryQueryVariables>;
export const StudioSaveHistoryDocument = new TypedDocumentString(`
    mutation StudioSaveHistory($history: String!) {
  savePaintStudioHistory(history: $history)
}
    `) as unknown as TypedDocumentString<StudioSaveHistoryMutation, StudioSaveHistoryMutationVariables>;
export const SetDisplayPlatformDocument = new TypedDocumentString(`
    mutation SetDisplayPlatform($platform: Platform!) {
  setDisplayPlatform(platform: $platform) {
    id
    displayPlatform
  }
}
    `) as unknown as TypedDocumentString<SetDisplayPlatformMutation, SetDisplayPlatformMutationVariables>;
export const SignOutEverywhereDocument = new TypedDocumentString(`
    mutation SignOutEverywhere {
  signOutEverywhere
}
    `) as unknown as TypedDocumentString<SignOutEverywhereMutation, SignOutEverywhereMutationVariables>;
export const UnlinkDocument = new TypedDocumentString(`
    mutation Unlink($platform: Platform!) {
  unlinkIdentity(platform: $platform) {
    id
  }
}
    `) as unknown as TypedDocumentString<UnlinkMutation, UnlinkMutationVariables>;
export const MyNotificationsDocument = new TypedDocumentString(`
    query MyNotifications {
  myNotifications {
    id
    kind
    payload
    createdAt
    read
  }
}
    `) as unknown as TypedDocumentString<MyNotificationsQuery, MyNotificationsQueryVariables>;
export const NoteEmotesDocument = new TypedDocumentString(`
    query NoteEmotes($ids: [ID!]!) {
  emotes(ids: $ids) {
    id
    host
    animated
    processing
    files {
      name
      width
      height
      isStatic
    }
  }
}
    `) as unknown as TypedDocumentString<NoteEmotesQuery, NoteEmotesQueryVariables>;
export const MarkReadDocument = new TypedDocumentString(`
    mutation MarkRead($ids: [String!]) {
  markNotificationsRead(ids: $ids)
}
    `) as unknown as TypedDocumentString<MarkReadMutation, MarkReadMutationVariables>;
export const UnreadCountDocument = new TypedDocumentString(`
    query UnreadCount {
  unreadNotificationCount
}
    `) as unknown as TypedDocumentString<UnreadCountQuery, UnreadCountQueryVariables>;
export const MySessionsDocument = new TypedDocumentString(`
    query MySessions {
  mySessions {
    id
    kind
    device
    createdAt
    lastSeenAt
    expiresAt
    current
  }
}
    `) as unknown as TypedDocumentString<MySessionsQuery, MySessionsQueryVariables>;
export const MyConsoleTokenDocument = new TypedDocumentString(`
    query MyConsoleToken {
  myConsoleToken {
    id
    createdAt
    expiresAt
  }
}
    `) as unknown as TypedDocumentString<MyConsoleTokenQuery, MyConsoleTokenQueryVariables>;
export const RevokeSessionDocument = new TypedDocumentString(`
    mutation RevokeSession($id: String!) {
  revokeSession(id: $id)
}
    `) as unknown as TypedDocumentString<RevokeSessionMutation, RevokeSessionMutationVariables>;
export const RevokeOtherSessionsDocument = new TypedDocumentString(`
    mutation RevokeOtherSessions {
  revokeOtherSessions
}
    `) as unknown as TypedDocumentString<RevokeOtherSessionsMutation, RevokeOtherSessionsMutationVariables>;
export const ExportMyDataDocument = new TypedDocumentString(`
    mutation ExportMyData {
  exportMyData
}
    `) as unknown as TypedDocumentString<ExportMyDataMutation, ExportMyDataMutationVariables>;
export const DeleteAccountDocument = new TypedDocumentString(`
    mutation DeleteAccount($confirm: String!) {
  deleteAccount(confirm: $confirm)
}
    `) as unknown as TypedDocumentString<DeleteAccountMutation, DeleteAccountMutationVariables>;
export const PendingDeletionDocument = new TypedDocumentString(`
    query PendingDeletion {
  pendingDeletion {
    requestedAt
    eraseAfter
    displayName
    avatar
  }
}
    `) as unknown as TypedDocumentString<PendingDeletionQuery, PendingDeletionQueryVariables>;
export const RestoreAccountDocument = new TypedDocumentString(`
    mutation RestoreAccount {
  restoreAccount
}
    `) as unknown as TypedDocumentString<RestoreAccountMutation, RestoreAccountMutationVariables>;
export const MyRolesDocument = new TypedDocumentString(`
    query MyRoles {
  me {
    id
    roles {
      id
      name
      public
      invisible
      color
    }
  }
}
    `) as unknown as TypedDocumentString<MyRolesQuery, MyRolesQueryVariables>;
export const MeDocument = new TypedDocumentString(`
    query Me {
  me {
    id
    createdAt
    permissions
    displayPlatform
    importPromptSeen
    subscribed
    bugReportsBlocked
    avatar
    setSlots {
      unlocked
      max
      step
      next
      nextAt
    }
    identities {
      platform
      platformUserId
      login
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<MeQuery, MeQueryVariables>;
export const AccountActivityDocument = new TypedDocumentString(`
    query AccountActivity($accountId: String!, $before: String, $limit: Int, $filter: ActivityFilter) {
  accountActivityPage(
    accountId: $accountId
    before: $before
    limit: $limit
    filter: $filter
  ) {
    entries {
      id
      kind
      actor {
        id
        displayName
        avatar
      }
      editor {
        id
        displayName
        avatar
      }
      set {
        id
        name
      }
      emote {
        id
        name
        host
        files {
          name
          width
          height
          isStatic
        }
      }
      fromName
      toName
      badge {
        fromId
        fromName
        toId
        toName
      }
      paint {
        fromId
        fromName
        toId
        toName
      }
      font {
        fromId
        fromName
        toId
        toName
      }
      createdAt
    }
    next
  }
}
    `) as unknown as TypedDocumentString<AccountActivityQuery, AccountActivityQueryVariables>;
export const EmoteActivityDocument = new TypedDocumentString(`
    query EmoteActivity($emoteId: String!, $before: String, $limit: Int, $actorId: String) {
  emoteActivityPage(
    emoteId: $emoteId
    before: $before
    limit: $limit
    actorId: $actorId
  ) {
    entries {
      id
      kind
      actor {
        id
        displayName
        avatar
      }
      set {
        id
        name
      }
      emote {
        id
        name
        host
        files {
          name
          width
          height
          isStatic
        }
      }
      fromName
      toName
      badge {
        fromId
        fromName
        toId
        toName
      }
      paint {
        fromId
        fromName
        toId
        toName
      }
      createdAt
    }
    next
  }
}
    `) as unknown as TypedDocumentString<EmoteActivityQuery, EmoteActivityQueryVariables>;
export const AdminEventsDocument = new TypedDocumentString(`
    query AdminEvents($state: EventState) {
  events(state: $state) {
    ...AdminEventRow
  }
}
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<AdminEventsQuery, AdminEventsQueryVariables>;
export const AdminEventDocument = new TypedDocumentString(`
    query AdminEvent($slug: String!) {
  event(slug: $slug) {
    ...AdminEventFields
  }
}
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
fragment AdminEventFields on EmoteEvent {
  ...AdminEventRow
  set {
    emotes {
      name
      emote {
        id
        name
      }
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<AdminEventQuery, AdminEventQueryVariables>;
export const CreateEventDocument = new TypedDocumentString(`
    mutation CreateEvent($input: CreateEvent!) {
  createEvent(input: $input) {
    ...AdminEventFields
  }
}
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
fragment AdminEventFields on EmoteEvent {
  ...AdminEventRow
  set {
    emotes {
      name
      emote {
        id
        name
      }
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<CreateEventMutation, CreateEventMutationVariables>;
export const UpdateEventDocument = new TypedDocumentString(`
    mutation UpdateEvent($id: String!, $input: UpdateEvent!) {
  updateEvent(id: $id, input: $input) {
    ...AdminEventFields
  }
}
    fragment AdminEventRow on EmoteEvent {
  id
  slug
  title
  description
  state
  claimFrom
  claimUntil
  claimRoleId
  claimRoleName
  claimOpen
  holderCount
  createdAt
  updatedAt
  set {
    id
    name
    capacity
    slotsUsed
  }
  banner {
    ...CosmeticImageFields
  }
  badges {
    id
    name
  }
  paints {
    id
    name
  }
}
fragment AdminEventFields on EmoteEvent {
  ...AdminEventRow
  set {
    emotes {
      name
      emote {
        id
        name
      }
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<UpdateEventMutation, UpdateEventMutationVariables>;
export const DeleteEventDocument = new TypedDocumentString(`
    mutation DeleteEvent($id: String!) {
  deleteEvent(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteEventMutation, DeleteEventMutationVariables>;
export const GrantEventSetDocument = new TypedDocumentString(`
    mutation GrantEventSet($eventId: String!, $accountId: String!, $reason: String) {
  grantEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)
}
    `) as unknown as TypedDocumentString<GrantEventSetMutation, GrantEventSetMutationVariables>;
export const GrantEventSetListDocument = new TypedDocumentString(`
    mutation GrantEventSetList($eventId: String!, $input: EventListGrant!) {
  grantEventSetList(eventId: $eventId, input: $input) {
    granted
    already
    notFound
    refused
  }
}
    `) as unknown as TypedDocumentString<GrantEventSetListMutation, GrantEventSetListMutationVariables>;
export const RevokeEventSetDocument = new TypedDocumentString(`
    mutation RevokeEventSet($eventId: String!, $accountId: String!, $reason: String) {
  revokeEventSet(eventId: $eventId, accountId: $accountId, reason: $reason)
}
    `) as unknown as TypedDocumentString<RevokeEventSetMutation, RevokeEventSetMutationVariables>;
export const RevokeEventEverythingDocument = new TypedDocumentString(`
    mutation RevokeEventEverything($eventId: String!, $accountId: String!, $reason: String) {
  revokeEventEverything(eventId: $eventId, accountId: $accountId, reason: $reason) {
    set
    badgeIds
    paintIds
  }
}
    `) as unknown as TypedDocumentString<RevokeEventEverythingMutation, RevokeEventEverythingMutationVariables>;
export const EventHoldersDocument = new TypedDocumentString(`
    query EventHolders($eventId: String!, $search: String, $page: Int, $perPage: Int) {
  eventHolders(eventId: $eventId, search: $search, page: $page, perPage: $perPage) {
    total
    items {
      account {
        id
        displayName
      }
      source
      reason
      grantedBy {
        id
        displayName
      }
      grantedAt
      badgeIds
      paintIds
    }
  }
}
    `) as unknown as TypedDocumentString<EventHoldersQuery, EventHoldersQueryVariables>;
export const EventGiftGoalsDocument = new TypedDocumentString(`
    query EventGiftGoals($eventId: String!) {
  eventGiftGoals(eventId: $eventId) {
    ...EventGiftGoalFields
  }
}
    fragment EventGiftGoalFields on EventGiftGoal {
  id
  eventId
  giftsNeeded
  countsFrom
  countsUntil
  note
  reached
  createdAt
  updatedAt
  items {
    kind
    id
    name
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<EventGiftGoalsQuery, EventGiftGoalsQueryVariables>;
export const CreateEventGiftGoalDocument = new TypedDocumentString(`
    mutation CreateEventGiftGoal($eventId: String!, $input: EventGiftGoalInput!) {
  createEventGiftGoal(eventId: $eventId, input: $input) {
    ...EventGiftGoalFields
  }
}
    fragment EventGiftGoalFields on EventGiftGoal {
  id
  eventId
  giftsNeeded
  countsFrom
  countsUntil
  note
  reached
  createdAt
  updatedAt
  items {
    kind
    id
    name
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<CreateEventGiftGoalMutation, CreateEventGiftGoalMutationVariables>;
export const UpdateEventGiftGoalDocument = new TypedDocumentString(`
    mutation UpdateEventGiftGoal($id: String!, $input: EventGiftGoalInput!) {
  updateEventGiftGoal(id: $id, input: $input) {
    ...EventGiftGoalFields
  }
}
    fragment EventGiftGoalFields on EventGiftGoal {
  id
  eventId
  giftsNeeded
  countsFrom
  countsUntil
  note
  reached
  createdAt
  updatedAt
  items {
    kind
    id
    name
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<UpdateEventGiftGoalMutation, UpdateEventGiftGoalMutationVariables>;
export const DeleteEventGiftGoalDocument = new TypedDocumentString(`
    mutation DeleteEventGiftGoal($id: String!) {
  deleteEventGiftGoal(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteEventGiftGoalMutation, DeleteEventGiftGoalMutationVariables>;
export const UserDocument = new TypedDocumentString(`
    query User($platform: Platform!, $login: String!) {
  channelByLogin(platform: $platform, login: $login) {
    platform
    platformChannelId
    login
    account {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<UserQuery, UserQueryVariables>;
export const UserDetailsDocument = new TypedDocumentString(`
    query UserDetails($accountId: String!, $status: Boolean!, $roles: Boolean!) {
  accountStatus(accountId: $accountId) @include(if: $status) {
    uploadsBlocked
    ticketsBlocked
    bugReportsBlocked
    blocked
    uploadsBlockedUntil
    ticketsBlockedUntil
    bugReportsBlockedUntil
    blockedUntil
  }
  accountRoles(accountId: $accountId) @include(if: $roles) {
    ...RoleFields
  }
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<UserDetailsQuery, UserDetailsQueryVariables>;
export const AccountPermissionsDocument = new TypedDocumentString(`
    query AccountPermissions($accountId: String!) {
  accountPermissions(accountId: $accountId) {
    permission
    granted
    effect
    roleId
    roleName
    owner
  }
}
    `) as unknown as TypedDocumentString<AccountPermissionsQuery, AccountPermissionsQueryVariables>;
export const AllRolesDocument = new TypedDocumentString(`
    query AllRoles {
  roles {
    ...RoleFields
  }
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<AllRolesQuery, AllRolesQueryVariables>;
export const PlaceRestrictionDocument = new TypedDocumentString(`
    mutation PlaceRestriction($accountId: String!, $input: RestrictionInput!) {
  placeRestriction(accountId: $accountId, input: $input) {
    uploadsBlocked
    ticketsBlocked
    bugReportsBlocked
    blocked
    uploadsBlockedUntil
    ticketsBlockedUntil
    bugReportsBlockedUntil
    blockedUntil
  }
}
    `) as unknown as TypedDocumentString<PlaceRestrictionMutation, PlaceRestrictionMutationVariables>;
export const LiftRestrictionDocument = new TypedDocumentString(`
    mutation LiftRestriction($accountId: String!, $kind: RestrictionKind!, $reason: String) {
  liftRestriction(accountId: $accountId, kind: $kind, reason: $reason) {
    uploadsBlocked
    ticketsBlocked
    bugReportsBlocked
    blocked
    uploadsBlockedUntil
    ticketsBlockedUntil
    bugReportsBlockedUntil
    blockedUntil
  }
}
    `) as unknown as TypedDocumentString<LiftRestrictionMutation, LiftRestrictionMutationVariables>;
export const AccountRestrictionsDocument = new TypedDocumentString(`
    query AccountRestrictions($accountId: String!) {
  accountRestrictions(accountId: $accountId) {
    id
    kind
    reason
    endsAt
    createdBy
    createdAt
    liftedAt
    liftedBy
    active
  }
}
    `) as unknown as TypedDocumentString<AccountRestrictionsQuery, AccountRestrictionsQueryVariables>;
export const AssignRoleDocument = new TypedDocumentString(`
    mutation AssignRole($accountId: String!, $roleId: String!) {
  assignRole(accountId: $accountId, roleId: $roleId)
}
    `) as unknown as TypedDocumentString<AssignRoleMutation, AssignRoleMutationVariables>;
export const UnassignRoleDocument = new TypedDocumentString(`
    mutation UnassignRole($accountId: String!, $roleId: String!) {
  unassignRole(accountId: $accountId, roleId: $roleId)
}
    `) as unknown as TypedDocumentString<UnassignRoleMutation, UnassignRoleMutationVariables>;
export const StartAvifBackfillDocument = new TypedDocumentString(`
    mutation StartAvifBackfill {
  startAvifBackfill
}
    `) as unknown as TypedDocumentString<StartAvifBackfillMutation, StartAvifBackfillMutationVariables>;
export const AuditDocument = new TypedDocumentString(`
    query Audit($targetKind: String, $targetId: String, $actorId: String, $action: String, $actions: [String!], $since: String, $until: String, $before: String, $limit: Int) {
  auditLog(
    targetKind: $targetKind
    targetId: $targetId
    actorId: $actorId
    action: $action
    actions: $actions
    since: $since
    until: $until
    before: $before
    limit: $limit
  ) {
    id
    actorId
    action
    targetKind
    targetId
    before
    after
    createdAt
  }
}
    `) as unknown as TypedDocumentString<AuditQuery, AuditQueryVariables>;
export const MyAvatarsDocument = new TypedDocumentString(`
    query MyAvatars {
  myAvatars {
    ...MyAvatarsFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment MyAvatarsFields on MyAvatars {
  subscribed
  currentId
  animated
  fallbackPlatform
  fallbackAvatar
  blocked {
    until
  }
  limits {
    maxBytes
    maxSide
    maxFrames
    maxDurationMs
    history
    uploadsPerHour
  }
  pictures {
    ...AvatarPictureFields
  }
}`) as unknown as TypedDocumentString<MyAvatarsQuery, MyAvatarsQueryVariables>;
export const SetAvatarDocument = new TypedDocumentString(`
    mutation SetAvatar($id: String) {
  setAvatar(id: $id) {
    ...MyAvatarsFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment MyAvatarsFields on MyAvatars {
  subscribed
  currentId
  animated
  fallbackPlatform
  fallbackAvatar
  blocked {
    until
  }
  limits {
    maxBytes
    maxSide
    maxFrames
    maxDurationMs
    history
    uploadsPerHour
  }
  pictures {
    ...AvatarPictureFields
  }
}`) as unknown as TypedDocumentString<SetAvatarMutation, SetAvatarMutationVariables>;
export const SetAvatarAnimatedDocument = new TypedDocumentString(`
    mutation SetAvatarAnimated($animated: Boolean!) {
  setAvatarAnimated(animated: $animated) {
    ...MyAvatarsFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment MyAvatarsFields on MyAvatars {
  subscribed
  currentId
  animated
  fallbackPlatform
  fallbackAvatar
  blocked {
    until
  }
  limits {
    maxBytes
    maxSide
    maxFrames
    maxDurationMs
    history
    uploadsPerHour
  }
  pictures {
    ...AvatarPictureFields
  }
}`) as unknown as TypedDocumentString<SetAvatarAnimatedMutation, SetAvatarAnimatedMutationVariables>;
export const DeleteAvatarDocument = new TypedDocumentString(`
    mutation DeleteAvatar($id: String!) {
  deleteAvatar(id: $id) {
    ...MyAvatarsFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment MyAvatarsFields on MyAvatars {
  subscribed
  currentId
  animated
  fallbackPlatform
  fallbackAvatar
  blocked {
    until
  }
  limits {
    maxBytes
    maxSide
    maxFrames
    maxDurationMs
    history
    uploadsPerHour
  }
  pictures {
    ...AvatarPictureFields
  }
}`) as unknown as TypedDocumentString<DeleteAvatarMutation, DeleteAvatarMutationVariables>;
export const AccountAvatarDocument = new TypedDocumentString(`
    query AccountAvatar($accountId: String!) {
  accountAvatar(accountId: $accountId) {
    ...AdminAvatarFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment AdminAvatarFields on AdminAvatar {
  shown
  pictures
  current {
    ...AvatarPictureFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<AccountAvatarQuery, AccountAvatarQueryVariables>;
export const RemoveAccountAvatarDocument = new TypedDocumentString(`
    mutation RemoveAccountAvatar($accountId: String!, $reason: String!) {
  removeAccountAvatar(accountId: $accountId, reason: $reason)
}
    `) as unknown as TypedDocumentString<RemoveAccountAvatarMutation, RemoveAccountAvatarMutationVariables>;
export const RestrictAvatarUploadsDocument = new TypedDocumentString(`
    mutation RestrictAvatarUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {
  restrictAvatarUploads(
    accountId: $accountId
    reason: $reason
    until: $until
    removeCurrent: $removeCurrent
  ) {
    ...AdminAvatarFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment AdminAvatarFields on AdminAvatar {
  shown
  pictures
  current {
    ...AvatarPictureFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<RestrictAvatarUploadsMutation, RestrictAvatarUploadsMutationVariables>;
export const LiftAvatarRestrictionDocument = new TypedDocumentString(`
    mutation LiftAvatarRestriction($accountId: String!) {
  liftAvatarRestriction(accountId: $accountId) {
    ...AdminAvatarFields
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment AvatarPictureFields on AvatarPicture {
  id
  state
  error
  animated
  width
  height
  createdAt
  files {
    ...AvatarFiles
  }
}
fragment AdminAvatarFields on AdminAvatar {
  shown
  pictures
  current {
    ...AvatarPictureFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<LiftAvatarRestrictionMutation, LiftAvatarRestrictionMutationVariables>;
export const BlockedPicturesDocument = new TypedDocumentString(`
    query BlockedPictures {
  blockedPictures {
    total
    items {
      sha256
      createdAt
      createdBy {
        id
        displayName
      }
    }
  }
}
    `) as unknown as TypedDocumentString<BlockedPicturesQuery, BlockedPicturesQueryVariables>;
export const LiftPictureBlockDocument = new TypedDocumentString(`
    mutation LiftPictureBlock($sha256: String!) {
  liftPictureBlock(sha256: $sha256)
}
    `) as unknown as TypedDocumentString<LiftPictureBlockMutation, LiftPictureBlockMutationVariables>;
export const ReportBugDocument = new TypedDocumentString(`
    mutation ReportBug($input: BugReportInput!) {
  reportBug(input: $input) {
    id
  }
}
    `) as unknown as TypedDocumentString<ReportBugMutation, ReportBugMutationVariables>;
export const BugReportsDocument = new TypedDocumentString(`
    query BugReports($page: Int!, $perPage: Int!, $filter: BugReportFilter) {
  bugReports(page: $page, perPage: $perPage, filter: $filter) {
    total
    page
    perPage
    items {
      ...BugReportFields
    }
  }
}
    fragment BugReportFields on BugReport {
  id
  summary
  details
  page
  client
  status
  priority
  reporter {
    id
    displayName
    avatar
  }
  assignee {
    id
    displayName
    avatar
  }
  createdAt
  updatedAt
  doneAt
}`) as unknown as TypedDocumentString<BugReportsQuery, BugReportsQueryVariables>;
export const BugReportDocument = new TypedDocumentString(`
    query BugReport($id: String!) {
  bugReport(id: $id) {
    ...BugReportFields
  }
}
    fragment BugReportFields on BugReport {
  id
  summary
  details
  page
  client
  status
  priority
  reporter {
    id
    displayName
    avatar
  }
  assignee {
    id
    displayName
    avatar
  }
  createdAt
  updatedAt
  doneAt
}`) as unknown as TypedDocumentString<BugReportQuery, BugReportQueryVariables>;
export const BugReportCountsDocument = new TypedDocumentString(`
    query BugReportCounts {
  bugReportCounts {
    open
    inProgress
    done
    closed
    mine
  }
}
    `) as unknown as TypedDocumentString<BugReportCountsQuery, BugReportCountsQueryVariables>;
export const BugAssigneesDocument = new TypedDocumentString(`
    query BugAssignees {
  bugAssignees {
    id
    displayName
    avatar
  }
}
    `) as unknown as TypedDocumentString<BugAssigneesQuery, BugAssigneesQueryVariables>;
export const UpdateBugReportDocument = new TypedDocumentString(`
    mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) {
  updateBugReport(id: $id, input: $input) {
    ...BugReportFields
  }
}
    fragment BugReportFields on BugReport {
  id
  summary
  details
  page
  client
  status
  priority
  reporter {
    id
    displayName
    avatar
  }
  assignee {
    id
    displayName
    avatar
  }
  createdAt
  updatedAt
  doneAt
}`) as unknown as TypedDocumentString<UpdateBugReportMutation, UpdateBugReportMutationVariables>;
export const CampaignsDocument = new TypedDocumentString(`
    query Campaigns {
  campaigns {
    ...CampaignFields
  }
}
    fragment CampaignFields on Campaign {
  id
  name
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  repeat
  enabled
  startsAt
  endsAt
  note
  active
  triggered
  started
  claimed
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<CampaignsQuery, CampaignsQueryVariables>;
export const CreateCampaignDocument = new TypedDocumentString(`
    mutation CreateCampaign($input: CampaignInput!) {
  createCampaign(input: $input) {
    ...CampaignFields
  }
}
    fragment CampaignFields on Campaign {
  id
  name
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  repeat
  enabled
  startsAt
  endsAt
  note
  active
  triggered
  started
  claimed
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<CreateCampaignMutation, CreateCampaignMutationVariables>;
export const UpdateCampaignDocument = new TypedDocumentString(`
    mutation UpdateCampaign($id: String!, $input: CampaignInput!) {
  updateCampaign(id: $id, input: $input) {
    ...CampaignFields
  }
}
    fragment CampaignFields on Campaign {
  id
  name
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  repeat
  enabled
  startsAt
  endsAt
  note
  active
  triggered
  started
  claimed
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<UpdateCampaignMutation, UpdateCampaignMutationVariables>;
export const DeleteCampaignDocument = new TypedDocumentString(`
    mutation DeleteCampaign($id: String!) {
  deleteCampaign(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteCampaignMutation, DeleteCampaignMutationVariables>;
export const MyCampaignOffersDocument = new TypedDocumentString(`
    query MyCampaignOffers {
  myCampaignOffers {
    ...CampaignOfferFields
  }
}
    fragment CampaignOfferFields on CampaignOffer {
  campaignId
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  endsAt
  state
  dismissed
  reason
  claimedAt
  trialStartsAt
  moves
  firstPaymentAt
}`) as unknown as TypedDocumentString<MyCampaignOffersQuery, MyCampaignOffersQueryVariables>;
export const ClaimCampaignOfferDocument = new TypedDocumentString(`
    mutation ClaimCampaignOffer($campaignId: String!) {
  claimCampaignOffer(campaignId: $campaignId) {
    offer {
      ...CampaignOfferFields
    }
    checkout {
      transactionId
      checkoutUrl
      provider
    }
  }
}
    fragment CampaignOfferFields on CampaignOffer {
  campaignId
  title
  body
  trigger
  reward
  trialDays
  autoRenew
  endsAt
  state
  dismissed
  reason
  claimedAt
  trialStartsAt
  moves
  firstPaymentAt
}`) as unknown as TypedDocumentString<ClaimCampaignOfferMutation, ClaimCampaignOfferMutationVariables>;
export const DismissCampaignOfferDocument = new TypedDocumentString(`
    mutation DismissCampaignOffer($campaignId: String!) {
  dismissCampaignOffer(campaignId: $campaignId)
}
    `) as unknown as TypedDocumentString<DismissCampaignOfferMutation, DismissCampaignOfferMutationVariables>;
export const CampaignRulesDocument = new TypedDocumentString(`
    query CampaignRules {
  campaignRules {
    ...CampaignRuleFields
  }
}
    fragment CampaignRuleFields on CampaignRule {
  id
  name
  event
  enabled
  oncePerAccount
  startsAt
  endsAt
  givesCampaignId
  givesTrigger
  json
  fired
  lastFiredAt
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<CampaignRulesQuery, CampaignRulesQueryVariables>;
export const CampaignRuleCatalogDocument = new TypedDocumentString(`
    query CampaignRuleCatalog {
  campaignRuleCatalog {
    version
    events {
      name
      description
      template
      fields {
        name
        kind
        description
        ops
        values
      }
    }
  }
}
    `) as unknown as TypedDocumentString<CampaignRuleCatalogQuery, CampaignRuleCatalogQueryVariables>;
export const ValidateCampaignRuleDocument = new TypedDocumentString(`
    query ValidateCampaignRule($json: String!) {
  validateCampaignRule(json: $json) {
    ok
    problems {
      path
      message
    }
    json
    notes
  }
}
    `) as unknown as TypedDocumentString<ValidateCampaignRuleQuery, ValidateCampaignRuleQueryVariables>;
export const ImportCampaignRuleDocument = new TypedDocumentString(`
    mutation ImportCampaignRule($json: String!) {
  importCampaignRule(json: $json) {
    ...CampaignRuleFields
  }
}
    fragment CampaignRuleFields on CampaignRule {
  id
  name
  event
  enabled
  oncePerAccount
  startsAt
  endsAt
  givesCampaignId
  givesTrigger
  json
  fired
  lastFiredAt
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<ImportCampaignRuleMutation, ImportCampaignRuleMutationVariables>;
export const SetCampaignRuleEnabledDocument = new TypedDocumentString(`
    mutation SetCampaignRuleEnabled($id: String!, $enabled: Boolean!) {
  setCampaignRuleEnabled(id: $id, enabled: $enabled) {
    ...CampaignRuleFields
  }
}
    fragment CampaignRuleFields on CampaignRule {
  id
  name
  event
  enabled
  oncePerAccount
  startsAt
  endsAt
  givesCampaignId
  givesTrigger
  json
  fired
  lastFiredAt
  createdAt
  updatedAt
}`) as unknown as TypedDocumentString<SetCampaignRuleEnabledMutation, SetCampaignRuleEnabledMutationVariables>;
export const DeleteCampaignRuleDocument = new TypedDocumentString(`
    mutation DeleteCampaignRule($id: String!) {
  deleteCampaignRule(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteCampaignRuleMutation, DeleteCampaignRuleMutationVariables>;
export const ChannelDocument = new TypedDocumentString(`
    query Channel($platform: Platform!, $login: String!) {
  channelByLogin(platform: $platform, login: $login) {
    platform
    platformChannelId
    login
    activeSetId
    separateSets
    allowPersonalEmotes
    account {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<ChannelQuery, ChannelQueryVariables>;
export const ChannelActivatableSetsDocument = new TypedDocumentString(`
    query ChannelActivatableSets($platform: Platform!, $id: String!) {
  channelActivatableSets(platform: $platform, id: $id) {
    account {
      id
      displayName
      avatar
    }
    sets {
      id
      name
      visibility
      capacity
      slotsUsed
    }
  }
}
    `) as unknown as TypedDocumentString<ChannelActivatableSetsQuery, ChannelActivatableSetsQueryVariables>;
export const CosmeticsDocument = new TypedDocumentString(`
    query Cosmetics {
  cosmetics {
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
    fonts {
      id
      name
      url
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<CosmeticsQuery, CosmeticsQueryVariables>;
export const UserCosmeticsDocument = new TypedDocumentString(`
    query UserCosmetics($platform: Platform!, $userIds: [String!]!) {
  userCosmetics(platform: $platform, userIds: $userIds) {
    platformUserId
    badgeId
    paintId
    fontId
  }
}
    `) as unknown as TypedDocumentString<UserCosmeticsQuery, UserCosmeticsQueryVariables>;
export const AccountCosmeticsDocument = new TypedDocumentString(`
    query AccountCosmetics($accountIds: [String!]!) {
  accountCosmetics(accountIds: $accountIds, withNameColor: true) {
    accountId
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
    fontId
    nameColor
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<AccountCosmeticsQuery, AccountCosmeticsQueryVariables>;
export const AccountProfileDocument = new TypedDocumentString(`
    query AccountProfile($accountId: String!) {
  accountProfile(accountId: $accountId) {
    account {
      id
      displayName
      avatar
      avatarCustom {
        animated
      }
    }
    identities {
      platform
      login
      displayName
      platformUserId
    }
    roles {
      id
      name
      color
    }
    roleColor
    activeSets {
      platform
      login
      setId
      setName
    }
    editors {
      id
      displayName
      avatar
    }
    createdAt
  }
}
    `) as unknown as TypedDocumentString<AccountProfileQuery, AccountProfileQueryVariables>;
export const CosmeticCollectionDocument = new TypedDocumentString(`
    query CosmeticCollection($accountId: String!) {
  cosmeticCollection(accountId: $accountId) {
    accountId
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<CosmeticCollectionQuery, CosmeticCollectionQueryVariables>;
export const MyCosmeticsDocument = new TypedDocumentString(`
    query MyCosmetics($accountId: String) {
  myCosmetics(accountId: $accountId) {
    account {
      id
      displayName
      avatar
    }
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
    badgeId
    paintId
    fontId
    canUseFonts
    subscribed
    subscriptionEndsAt
    lockedBadgeIds
    lockedPaintIds
    rewardBadgeIds
    rewardPaintIds
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<MyCosmeticsQuery, MyCosmeticsQueryVariables>;
export const SelectBadgeDocument = new TypedDocumentString(`
    mutation SelectBadge($badgeId: String, $ownerId: String) {
  selectCosmetics(badgeId: $badgeId, ownerId: $ownerId) {
    badgeId
    paintId
  }
}
    `) as unknown as TypedDocumentString<SelectBadgeMutation, SelectBadgeMutationVariables>;
export const SelectPaintDocument = new TypedDocumentString(`
    mutation SelectPaint($paintId: String, $ownerId: String) {
  selectCosmetics(paintId: $paintId, ownerId: $ownerId) {
    badgeId
    paintId
  }
}
    `) as unknown as TypedDocumentString<SelectPaintMutation, SelectPaintMutationVariables>;
export const SelectFontDocument = new TypedDocumentString(`
    mutation SelectFont($fontId: String, $ownerId: String) {
  selectCosmetics(fontId: $fontId, ownerId: $ownerId) {
    fontId
  }
}
    `) as unknown as TypedDocumentString<SelectFontMutation, SelectFontMutationVariables>;
export const CosmeticImageDocument = new TypedDocumentString(`
    query CosmeticImage($id: String!) {
  cosmeticImage(id: $id) {
    ...CosmeticImageFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<CosmeticImageQuery, CosmeticImageQueryVariables>;
export const CosmeticCountsDocument = new TypedDocumentString(`
    query CosmeticCounts {
  cosmeticCounts {
    badges {
      id
      owners
    }
    paints {
      id
      owners
    }
  }
}
    `) as unknown as TypedDocumentString<CosmeticCountsQuery, CosmeticCountsQueryVariables>;
export const EntitlementsDocument = new TypedDocumentString(`
    query Entitlements($kind: CosmeticKind!, $accountId: String, $cosmeticId: String, $page: Int, $perPage: Int) {
  cosmeticEntitlements(
    kind: $kind
    accountId: $accountId
    cosmeticId: $cosmeticId
    page: $page
    perPage: $perPage
  ) {
    total
    items {
      account {
        id
        displayName
        avatar
      }
      kind
      cosmeticId
      source
      reason
      grantedBy {
        id
        displayName
      }
      grantedAt
    }
  }
}
    `) as unknown as TypedDocumentString<EntitlementsQuery, EntitlementsQueryVariables>;
export const CreateBadgeDocument = new TypedDocumentString(`
    mutation CreateBadge($input: CreateBadgeInput!) {
  createBadge(input: $input) {
    ...BadgeFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<CreateBadgeMutation, CreateBadgeMutationVariables>;
export const UpdateBadgeDocument = new TypedDocumentString(`
    mutation UpdateBadge($id: String!, $input: UpdateBadgeInput!) {
  updateBadge(id: $id, input: $input) {
    ...BadgeFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<UpdateBadgeMutation, UpdateBadgeMutationVariables>;
export const BadgeSiteNamesDocument = new TypedDocumentString(`
    query BadgeSiteNames {
  badgeSiteNames {
    badgeId
    siteName
  }
}
    `) as unknown as TypedDocumentString<BadgeSiteNamesQuery, BadgeSiteNamesQueryVariables>;
export const SetBadgeSiteNameDocument = new TypedDocumentString(`
    mutation SetBadgeSiteName($badgeId: String!, $siteName: String) {
  setBadgeSiteName(badgeId: $badgeId, siteName: $siteName) {
    badgeId
    siteName
  }
}
    `) as unknown as TypedDocumentString<SetBadgeSiteNameMutation, SetBadgeSiteNameMutationVariables>;
export const RemakeCosmeticImageDocument = new TypedDocumentString(`
    mutation RemakeCosmeticImage($id: String!) {
  remakeCosmeticImage(id: $id) {
    ...CosmeticImageFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}`) as unknown as TypedDocumentString<RemakeCosmeticImageMutation, RemakeCosmeticImageMutationVariables>;
export const DeleteBadgeDocument = new TypedDocumentString(`
    mutation DeleteBadge($id: String!) {
  deleteBadge(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteBadgeMutation, DeleteBadgeMutationVariables>;
export const SetCosmeticRequiresSubscriptionDocument = new TypedDocumentString(`
    mutation SetCosmeticRequiresSubscription($kind: CosmeticKind!, $id: String!, $required: Boolean!) {
  setCosmeticRequiresSubscription(kind: $kind, id: $id, required: $required)
}
    `) as unknown as TypedDocumentString<SetCosmeticRequiresSubscriptionMutation, SetCosmeticRequiresSubscriptionMutationVariables>;
export const DeletePaintDocument = new TypedDocumentString(`
    mutation DeletePaint($id: String!) {
  deletePaint(id: $id)
}
    `) as unknown as TypedDocumentString<DeletePaintMutation, DeletePaintMutationVariables>;
export const GrantCosmeticDocument = new TypedDocumentString(`
    mutation GrantCosmetic($input: GrantCosmeticInput!) {
  grantCosmetic(input: $input) {
    cosmeticId
  }
}
    `) as unknown as TypedDocumentString<GrantCosmeticMutation, GrantCosmeticMutationVariables>;
export const RevokeCosmeticDocument = new TypedDocumentString(`
    mutation RevokeCosmetic($accountId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $reason: String) {
  revokeCosmetic(
    accountId: $accountId
    kind: $kind
    cosmeticId: $cosmeticId
    reason: $reason
  )
}
    `) as unknown as TypedDocumentString<RevokeCosmeticMutation, RevokeCosmeticMutationVariables>;
export const AccountAllCosmeticsDocument = new TypedDocumentString(`
    query AccountAllCosmetics($accountId: String!) {
  accountAllCosmetics(accountId: $accountId) {
    accountId
    enabled
    since
    by
  }
}
    `) as unknown as TypedDocumentString<AccountAllCosmeticsQuery, AccountAllCosmeticsQueryVariables>;
export const SetAllCosmeticsDocument = new TypedDocumentString(`
    mutation SetAllCosmetics($accountId: String!, $enabled: Boolean!) {
  setAllCosmetics(accountId: $accountId, enabled: $enabled) {
    accountId
    enabled
    since
    by
  }
}
    `) as unknown as TypedDocumentString<SetAllCosmeticsMutation, SetAllCosmeticsMutationVariables>;
export const MyDeckCosmeticsDocument = new TypedDocumentString(`
    query MyDeckCosmetics($twitchId: String) {
  myDeckCosmetics(twitchId: $twitchId) {
    ...DeckCosmeticsFields
  }
}
    fragment DeckCosmeticsFields on DeckCosmetics {
  available
  twitchId
  picked
  shown
  badges {
    id
    title
    number
    animated
    images {
      size
      url
    }
    animatedImages {
      size
      url
    }
  }
  plus {
    active
    status
    shown
    live {
      size
      url
    }
  }
}`) as unknown as TypedDocumentString<MyDeckCosmeticsQuery, MyDeckCosmeticsQueryVariables>;
export const PickDeckBadgeDocument = new TypedDocumentString(`
    mutation PickDeckBadge($twitchId: String!, $badge: String) {
  pickDeckBadge(twitchId: $twitchId, badge: $badge) {
    ...DeckCosmeticsFields
  }
}
    fragment DeckCosmeticsFields on DeckCosmetics {
  available
  twitchId
  picked
  shown
  badges {
    id
    title
    number
    animated
    images {
      size
      url
    }
    animatedImages {
      size
      url
    }
  }
  plus {
    active
    status
    shown
    live {
      size
      url
    }
  }
}`) as unknown as TypedDocumentString<PickDeckBadgeMutation, PickDeckBadgeMutationVariables>;
export const DeveloperAppsDocument = new TypedDocumentString(`
    query DeveloperApps($page: Int!, $perPage: Int!, $filter: DeveloperAppFilter, $sort: DeveloperAppSort!) {
  developerApps(page: $page, perPage: $perPage, filter: $filter, sort: $sort) {
    items {
      ...StaffDeveloperAppFields
    }
    total
    page
    perPage
  }
}
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<DeveloperAppsQuery, DeveloperAppsQueryVariables>;
export const DeveloperAppDocument = new TypedDocumentString(`
    query DeveloperApp($id: String!) {
  developerApp(id: $id) {
    ...StaffDeveloperAppFields
  }
}
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<DeveloperAppQuery, DeveloperAppQueryVariables>;
export const DeveloperAppStatsDocument = new TypedDocumentString(`
    query DeveloperAppStats($id: String!, $days: Int!) {
  developerAppStats(id: $id, days: $days) {
    users
    sessions
    activeWeek
    activeMonth
    countedFrom
    days {
      day
      requests
      signIns
      refused
    }
    scopes {
      scope
      users
      uses
    }
  }
}
    `) as unknown as TypedDocumentString<DeveloperAppStatsQuery, DeveloperAppStatsQueryVariables>;
export const RevokeDeveloperAppDocument = new TypedDocumentString(`
    mutation RevokeDeveloperApp($id: String!, $reason: String) {
  revokeDeveloperApp(id: $id, reason: $reason) {
    ...StaffDeveloperAppFields
  }
}
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<RevokeDeveloperAppMutation, RevokeDeveloperAppMutationVariables>;
export const RestoreDeveloperAppDocument = new TypedDocumentString(`
    mutation RestoreDeveloperApp($id: String!) {
  restoreDeveloperApp(id: $id) {
    ...StaffDeveloperAppFields
  }
}
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<RestoreDeveloperAppMutation, RestoreDeveloperAppMutationVariables>;
export const SetDeveloperAppScopesDocument = new TypedDocumentString(`
    mutation SetDeveloperAppScopes($id: String!, $scopes: [String!]!) {
  setDeveloperAppScopes(id: $id, scopes: $scopes) {
    ...StaffDeveloperAppFields
  }
}
    fragment StaffDeveloperAppFields on StaffDeveloperApp {
  id
  clientId
  name
  description
  homepage
  owner {
    id
    displayName
    avatar
  }
  status
  scopes
  blockedScopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  lastUsedAt
  users
  revokedAt
  revokedReason
  revokedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<SetDeveloperAppScopesMutation, SetDeveloperAppScopesMutationVariables>;
export const MyApiKeysDocument = new TypedDocumentString(`
    query MyApiKeys {
  myApiKeys {
    id
    name
    prefix
    createdAt
    lastUsedAt
    usage {
      day
      requests
    }
  }
}
    `) as unknown as TypedDocumentString<MyApiKeysQuery, MyApiKeysQueryVariables>;
export const CreateApiKeyDocument = new TypedDocumentString(`
    mutation CreateApiKey($name: String!) {
  createApiKey(name: $name) {
    key
    apiKey {
      id
      name
      prefix
      createdAt
      lastUsedAt
      usage {
        day
        requests
      }
    }
  }
}
    `) as unknown as TypedDocumentString<CreateApiKeyMutation, CreateApiKeyMutationVariables>;
export const RevokeApiKeyDocument = new TypedDocumentString(`
    mutation RevokeApiKey($id: String!) {
  revokeApiKey(id: $id)
}
    `) as unknown as TypedDocumentString<RevokeApiKeyMutation, RevokeApiKeyMutationVariables>;
export const MyAppsDocument = new TypedDocumentString(`
    query MyApps {
  myApps {
    ...DeveloperAppFields
  }
}
    fragment DeveloperAppFields on DeveloperApp {
  id
  clientId
  name
  description
  homepage
  scopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  revokedAt
  revokedReason
  blockedScopes
}`) as unknown as TypedDocumentString<MyAppsQuery, MyAppsQueryVariables>;
export const CreateAppDocument = new TypedDocumentString(`
    mutation CreateApp($input: DeveloperAppInput!) {
  createApp(input: $input) {
    ...DeveloperAppFields
  }
}
    fragment DeveloperAppFields on DeveloperApp {
  id
  clientId
  name
  description
  homepage
  scopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  revokedAt
  revokedReason
  blockedScopes
}`) as unknown as TypedDocumentString<CreateAppMutation, CreateAppMutationVariables>;
export const UpdateAppDocument = new TypedDocumentString(`
    mutation UpdateApp($id: String!, $input: DeveloperAppInput!) {
  updateApp(id: $id, input: $input) {
    ...DeveloperAppFields
  }
}
    fragment DeveloperAppFields on DeveloperApp {
  id
  clientId
  name
  description
  homepage
  scopes
  deviceSignIn
  redirectPath
  redirectUris
  createdAt
  updatedAt
  revokedAt
  revokedReason
  blockedScopes
}`) as unknown as TypedDocumentString<UpdateAppMutation, UpdateAppMutationVariables>;
export const DeleteAppDocument = new TypedDocumentString(`
    mutation DeleteApp($id: String!) {
  deleteApp(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteAppMutation, DeleteAppMutationVariables>;
export const ChannelWebhooksDocument = new TypedDocumentString(`
    query ChannelWebhooks($platform: Platform!, $id: String!) {
  channelWebhooks(platform: $platform, id: $id) {
    ...WebhookFields
  }
}
    fragment WebhookFields on Webhook {
  id
  url
  events
  enabled
  disabledReason
  failedDeliveries
  createdAt
}`) as unknown as TypedDocumentString<ChannelWebhooksQuery, ChannelWebhooksQueryVariables>;
export const CreateWebhookDocument = new TypedDocumentString(`
    mutation CreateWebhook($platform: Platform!, $id: String!, $input: CreateWebhookInput!) {
  createWebhook(platform: $platform, id: $id, input: $input) {
    secret
    webhook {
      ...WebhookFields
    }
  }
}
    fragment WebhookFields on Webhook {
  id
  url
  events
  enabled
  disabledReason
  failedDeliveries
  createdAt
}`) as unknown as TypedDocumentString<CreateWebhookMutation, CreateWebhookMutationVariables>;
export const UpdateWebhookDocument = new TypedDocumentString(`
    mutation UpdateWebhook($id: String!, $input: UpdateWebhookInput!) {
  updateWebhook(id: $id, input: $input) {
    ...WebhookFields
  }
}
    fragment WebhookFields on Webhook {
  id
  url
  events
  enabled
  disabledReason
  failedDeliveries
  createdAt
}`) as unknown as TypedDocumentString<UpdateWebhookMutation, UpdateWebhookMutationVariables>;
export const DeleteWebhookDocument = new TypedDocumentString(`
    mutation DeleteWebhook($id: String!) {
  deleteWebhook(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteWebhookMutation, DeleteWebhookMutationVariables>;
export const RotateWebhookSecretDocument = new TypedDocumentString(`
    mutation RotateWebhookSecret($id: String!) {
  rotateWebhookSecret(id: $id) {
    secret
    webhook {
      ...WebhookFields
    }
  }
}
    fragment WebhookFields on Webhook {
  id
  url
  events
  enabled
  disabledReason
  failedDeliveries
  createdAt
}`) as unknown as TypedDocumentString<RotateWebhookSecretMutation, RotateWebhookSecretMutationVariables>;
export const TestWebhookDocument = new TypedDocumentString(`
    mutation TestWebhook($id: String!) {
  testWebhook(id: $id) {
    id
    state
  }
}
    `) as unknown as TypedDocumentString<TestWebhookMutation, TestWebhookMutationVariables>;
export const WebhookDeliveriesDocument = new TypedDocumentString(`
    query WebhookDeliveries($id: String!) {
  webhookDeliveries(id: $id) {
    id
    eventType
    eventId
    state
    attempts
    responseStatus
    error
    durationMs
    createdAt
    finishedAt
  }
}
    `) as unknown as TypedDocumentString<WebhookDeliveriesQuery, WebhookDeliveriesQueryVariables>;
export const EditorsDocument = new TypedDocumentString(`
    query Editors {
  accountEditors {
    ...AccountEditorFields
  }
  editorOf {
    account {
      id
      displayName
      avatar
    }
    permissions
    allSets
    setIds
    grantedAt
  }
  mySets {
    id
    name
    kind
    owner {
      id
    }
  }
}
    fragment AccountEditorFields on AccountEditor {
  account {
    id
    displayName
    avatar
  }
  permissions
  allSets
  setIds
  grantedBy {
    id
    displayName
  }
  grantedAt
}`) as unknown as TypedDocumentString<EditorsQuery, EditorsQueryVariables>;
export const AddAccountEditorDocument = new TypedDocumentString(`
    mutation AddAccountEditor($input: AddAccountEditorInput!) {
  addAccountEditor(input: $input) {
    ...AccountEditorFields
  }
}
    fragment AccountEditorFields on AccountEditor {
  account {
    id
    displayName
    avatar
  }
  permissions
  allSets
  setIds
  grantedBy {
    id
    displayName
  }
  grantedAt
}`) as unknown as TypedDocumentString<AddAccountEditorMutation, AddAccountEditorMutationVariables>;
export const UpdateAccountEditorDocument = new TypedDocumentString(`
    mutation UpdateAccountEditor($ownerId: String, $accountId: String!, $permissions: [EditorPermission!]!, $setIds: [String!]) {
  updateAccountEditor(
    ownerId: $ownerId
    accountId: $accountId
    permissions: $permissions
    setIds: $setIds
  ) {
    ...AccountEditorFields
  }
}
    fragment AccountEditorFields on AccountEditor {
  account {
    id
    displayName
    avatar
  }
  permissions
  allSets
  setIds
  grantedBy {
    id
    displayName
  }
  grantedAt
}`) as unknown as TypedDocumentString<UpdateAccountEditorMutation, UpdateAccountEditorMutationVariables>;
export const RemoveAccountEditorDocument = new TypedDocumentString(`
    mutation RemoveAccountEditor($ownerId: String, $accountId: String!) {
  removeAccountEditor(ownerId: $ownerId, accountId: $accountId)
}
    `) as unknown as TypedDocumentString<RemoveAccountEditorMutation, RemoveAccountEditorMutationVariables>;
export const ReportEmoteDocument = new TypedDocumentString(`
    mutation ReportEmote($id: String!, $reason: String!) {
  reportEmote(id: $id, reason: $reason) {
    id
  }
}
    `) as unknown as TypedDocumentString<ReportEmoteMutation, ReportEmoteMutationVariables>;
export const MySetNamesDocument = new TypedDocumentString(`
    query MySetNames {
  mySets {
    id
    name
    kind
    emotes {
      name
      emote {
        id
      }
    }
  }
}
    `) as unknown as TypedDocumentString<MySetNamesQuery, MySetNamesQueryVariables>;
export const SearchByOwnerDocument = new TypedDocumentString(`
    query SearchByOwner($owner: String!, $page: Int, $perPage: Int, $sort: EmoteSort, $after: String) {
  searchEmotes(
    query: ""
    owner: $owner
    page: $page
    perPage: $perPage
    sort: $sort
    after: $after
  ) {
    total
    page
    perPage
    next
    items {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SearchByOwnerQuery, SearchByOwnerQueryVariables>;
export const AdminAccountDocument = new TypedDocumentString(`
    query AdminAccount($accountId: String!) {
  adminAccount(accountId: $accountId) {
    id
    displayName
    avatar
    createdAt
    uploadsBlocked
    ticketsBlocked
    bugReportsBlocked
    blocked
    uploadsBlockedUntil
    ticketsBlockedUntil
    bugReportsBlockedUntil
    blockedUntil
    identities {
      platform
      platformUserId
      login
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<AdminAccountQuery, AdminAccountQueryVariables>;
export const TransferEmoteDocument = new TypedDocumentString(`
    mutation TransferEmote($id: String!, $toAccountId: String!) {
  transferEmote(id: $id, toAccountId: $toAccountId) {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<TransferEmoteMutation, TransferEmoteMutationVariables>;
export const AccountEmotesDocument = new TypedDocumentString(`
    query AccountEmotes($accountId: String!, $page: Int, $perPage: Int, $after: String) {
  accountEmotes(
    accountId: $accountId
    page: $page
    perPage: $perPage
    after: $after
  ) {
    total
    next
    items {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<AccountEmotesQuery, AccountEmotesQueryVariables>;
export const AccountReportsDocument = new TypedDocumentString(`
    query AccountReports($accountId: String!) {
  accountReports(accountId: $accountId) {
    about {
      ...ReportFields
    }
    by {
      ...ReportFields
    }
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment ReportedPictureFields on ReportedPicture {
  sha256
  current
  blocked
  account {
    id
    displayName
    avatar
  }
  picture {
    id
    state
    animated
    width
    height
    createdAt
    files {
      ...AvatarFiles
    }
  }
}
fragment ReportFields on Report {
  id
  kind
  reason
  reporterId
  state
  resolution
  createdAt
  resolvedAt
  emote {
    ...EmoteFields
  }
  picture {
    ...ReportedPictureFields
  }
  offlineScreen {
    ...OfflineScreenFields
  }
}`) as unknown as TypedDocumentString<AccountReportsQuery, AccountReportsQueryVariables>;
export const PublicAccountDocument = new TypedDocumentString(`
    query PublicAccount($id: String!) {
  account(id: $id) {
    id
    displayName
    avatar
  }
}
    `) as unknown as TypedDocumentString<PublicAccountQuery, PublicAccountQueryVariables>;
export const EmoteChannelsDocument = new TypedDocumentString(`
    query EmoteChannels($id: String!, $limit: Int, $offset: Int) {
  emoteChannels(id: $id, limit: $limit, offset: $offset) {
    platform
    login
    account {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteChannelsQuery, EmoteChannelsQueryVariables>;
export const RestoreEmoteDocument = new TypedDocumentString(`
    mutation RestoreEmote($id: String!) {
  restoreEmote(id: $id) {
    id
    name
  }
}
    `) as unknown as TypedDocumentString<RestoreEmoteMutation, RestoreEmoteMutationVariables>;
export const EmoteChannelUsesDocument = new TypedDocumentString(`
    query EmoteChannelUses($id: String!, $limit: Int, $offset: Int) {
  emoteChannelUses(id: $id, limit: $limit, offset: $offset, perAccount: true) {
    setId
    setName
    alias
    aliases
    addedAt
    channel {
      platform
      login
      account {
        id
        displayName
        avatar
      }
    }
    others {
      setId
      setName
      alias
      aliases
      channel {
        platform
        login
      }
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteChannelUsesQuery, EmoteChannelUsesQueryVariables>;
export const EmoteLifecycleDocument = new TypedDocumentString(`
    query EmoteLifecycle($emoteId: String!, $before: String, $limit: Int) {
  emoteLifecycle(emoteId: $emoteId, before: $before, limit: $limit) {
    next
    entries {
      id
      kind
      at
      detail
      previous
      actor {
        id
        displayName
        avatar
      }
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteLifecycleQuery, EmoteLifecycleQueryVariables>;
export const EmoteReviewApprovalsDocument = new TypedDocumentString(`
    mutation EmoteReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {
  reviewApprovals(
    ids: $ids
    input: $input
    seen: $seen
    idempotencyKey: $idempotencyKey
  ) {
    done
    failed {
      id
      code
      message
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteReviewApprovalsMutation, EmoteReviewApprovalsMutationVariables>;
export const RequestEmoteListingDocument = new TypedDocumentString(`
    mutation RequestEmoteListing($id: String!) {
  requestEmoteListing(id: $id) {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<RequestEmoteListingMutation, RequestEmoteListingMutationVariables>;
export const EmoteMergePreviewDocument = new TypedDocumentString(`
    query EmoteMergePreview($id: String!, $intoId: String!) {
  emoteMergePreview(id: $id, intoId: $intoId) {
    source {
      ...EmoteFields
    }
    target {
      ...EmoteFields
    }
    followed
    moves
    collapses {
      setId
      setName
      keptName
      droppedName
    }
    dropped
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<EmoteMergePreviewQuery, EmoteMergePreviewQueryVariables>;
export const MergeEmoteDocument = new TypedDocumentString(`
    mutation MergeEmote($id: String!, $intoId: String!) {
  mergeEmote(id: $id, intoId: $intoId) {
    sourceId
    target {
      ...EmoteFields
    }
    moved
    collapsed {
      setId
      setName
      keptName
      droppedName
    }
    dropped
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<MergeEmoteMutation, MergeEmoteMutationVariables>;
export const EmoteSlotRulesDocument = new TypedDocumentString(`
    query EmoteSlotRules {
  emoteSlotSettings {
    base
    step
    max
  }
}
    `) as unknown as TypedDocumentString<EmoteSlotRulesQuery, EmoteSlotRulesQueryVariables>;
export const EmoteSlotSettingsDocument = new TypedDocumentString(`
    query EmoteSlotSettings {
  emoteSlotSettings {
    base
    step
    max
    updatedAt
    updatedBy {
      id
      displayName
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteSlotSettingsQuery, EmoteSlotSettingsQueryVariables>;
export const EmoteSlotPreviewDocument = new TypedDocumentString(`
    query EmoteSlotPreview($input: EmoteSlotSettingsInput!) {
  emoteSlotPreview(input: $input) {
    accounts
    sets
    kept
  }
}
    `) as unknown as TypedDocumentString<EmoteSlotPreviewQuery, EmoteSlotPreviewQueryVariables>;
export const SetEmoteSlotSettingsDocument = new TypedDocumentString(`
    mutation SetEmoteSlotSettings($input: EmoteSlotSettingsInput!) {
  setEmoteSlotSettings(input: $input) {
    settings {
      base
      step
      max
      updatedAt
      updatedBy {
        id
        displayName
      }
    }
    accounts
    sets
  }
}
    `) as unknown as TypedDocumentString<SetEmoteSlotSettingsMutation, SetEmoteSlotSettingsMutationVariables>;
export const SearchDocument = new TypedDocumentString(`
    query Search($query: String!, $animated: Boolean, $page: Int, $perPage: Int, $sort: EmoteSort, $flags: [EmoteFlag!], $tags: [String!], $exact: Boolean, $window: TrendingWindow, $after: String, $includeDeleted: Boolean) {
  searchEmotes(
    query: $query
    animated: $animated
    page: $page
    perPage: $perPage
    sort: $sort
    flags: $flags
    tags: $tags
    exact: $exact
    window: $window
    after: $after
    includeDeleted: $includeDeleted
  ) {
    total
    page
    perPage
    next
    items {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SearchQuery, SearchQueryVariables>;
export const FindPeopleDocument = new TypedDocumentString(`
    query FindPeople($query: String!, $page: Int, $perPage: Int, $after: String) {
  searchAccounts(query: $query, page: $page, perPage: $perPage, after: $after) {
    total
    page
    perPage
    next
    items {
      account {
        id
        displayName
        avatar
      }
      identities {
        platform
        login
        displayName
      }
    }
  }
}
    `) as unknown as TypedDocumentString<FindPeopleQuery, FindPeopleQueryVariables>;
export const EmoteDocument = new TypedDocumentString(`
    query Emote($id: String!) {
  emote(id: $id) {
    ...EmoteFields
    mergedInto
    deleted {
      at
      restorableUntil
      by {
        id
        displayName
        avatar
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<EmoteQuery, EmoteQueryVariables>;
export const EmoteTrendingDocument = new TypedDocumentString(`
    query EmoteTrending($id: String!, $window: TrendingWindow) {
  emoteTrending(id: $id, window: $window) {
    rank
    channels
    window
  }
}
    `) as unknown as TypedDocumentString<EmoteTrendingQuery, EmoteTrendingQueryVariables>;
export const EventPageDocument = new TypedDocumentString(`
    query EventPage($slug: String!) {
  event(slug: $slug) {
    id
    slug
    title
    description
    banner {
      ...CosmeticImageFields
    }
    state
    claimFrom
    claimUntil
    claimRoleName
    claimOpen
    holderCount
    held
    set {
      id
      name
      capacity
      emotes {
        name
        zeroWidth
        addedAt
        emote {
          ...EmoteFields
        }
      }
    }
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
    giftGoals {
      giftsNeeded
      countsFrom
      countsUntil
      cosmetics {
        kind
        id
        name
        badge {
          ...BadgeFields
        }
        paint {
          ...PaintFields
        }
      }
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<EventPageQuery, EventPageQueryVariables>;
export const MyEventGiftProgressDocument = new TypedDocumentString(`
    query MyEventGiftProgress($eventId: String!) {
  myEventGiftProgress(eventId: $eventId) {
    gifts
    goals {
      goalId
      giftsNeeded
      gifts
      reached
    }
  }
}
    `) as unknown as TypedDocumentString<MyEventGiftProgressQuery, MyEventGiftProgressQueryVariables>;
export const AccountEventSetsDocument = new TypedDocumentString(`
    query AccountEventSets($accountId: String!) {
  accountEventSets(accountId: $accountId) {
    event {
      id
      slug
      title
      state
    }
    set {
      id
      name
      kind
      capacity
      slotsUsed
      emotes {
        name
        emote {
          ...EmoteFields
        }
      }
    }
    source
    earnedAt
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<AccountEventSetsQuery, AccountEventSetsQueryVariables>;
export const ClaimEventDocument = new TypedDocumentString(`
    mutation ClaimEvent($eventId: String!) {
  claimEvent(eventId: $eventId) {
    id
    held
    holderCount
    claimOpen
  }
}
    `) as unknown as TypedDocumentString<ClaimEventMutation, ClaimEventMutationVariables>;
export const GlobalSetsDocument = new TypedDocumentString(`
    query GlobalSets {
  globalSets {
    ...GlobalSetsFields
  }
}
    fragment GlobalSetsFields on GlobalSets {
  activeId
  returnSetId
  returnAt
  sets {
    id
    name
    emoteCount
    capacity
    active
    createdAt
  }
  schedule {
    setId
    startsAt
    endsAt
    revertSetId
  }
}`) as unknown as TypedDocumentString<GlobalSetsQuery, GlobalSetsQueryVariables>;
export const CreateGlobalSetDocument = new TypedDocumentString(`
    mutation CreateGlobalSet($name: String!, $copyFrom: String) {
  createGlobalSet(name: $name, copyFrom: $copyFrom) {
    id
    name
  }
}
    `) as unknown as TypedDocumentString<CreateGlobalSetMutation, CreateGlobalSetMutationVariables>;
export const SetActiveGlobalSetDocument = new TypedDocumentString(`
    mutation SetActiveGlobalSet($id: String!) {
  setActiveGlobalSet(id: $id, keepSchedule: true) {
    ...GlobalSetsFields
  }
}
    fragment GlobalSetsFields on GlobalSets {
  activeId
  returnSetId
  returnAt
  sets {
    id
    name
    emoteCount
    capacity
    active
    createdAt
  }
  schedule {
    setId
    startsAt
    endsAt
    revertSetId
  }
}`) as unknown as TypedDocumentString<SetActiveGlobalSetMutation, SetActiveGlobalSetMutationVariables>;
export const ScheduleGlobalSetDocument = new TypedDocumentString(`
    mutation ScheduleGlobalSet($id: String!, $startsAt: String!, $endsAt: String) {
  scheduleGlobalSet(id: $id, startsAt: $startsAt, endsAt: $endsAt) {
    ...GlobalSetsFields
  }
}
    fragment GlobalSetsFields on GlobalSets {
  activeId
  returnSetId
  returnAt
  sets {
    id
    name
    emoteCount
    capacity
    active
    createdAt
  }
  schedule {
    setId
    startsAt
    endsAt
    revertSetId
  }
}`) as unknown as TypedDocumentString<ScheduleGlobalSetMutation, ScheduleGlobalSetMutationVariables>;
export const CancelGlobalSetScheduleDocument = new TypedDocumentString(`
    mutation CancelGlobalSetSchedule {
  cancelGlobalSetSchedule {
    ...GlobalSetsFields
  }
}
    fragment GlobalSetsFields on GlobalSets {
  activeId
  returnSetId
  returnAt
  sets {
    id
    name
    emoteCount
    capacity
    active
    createdAt
  }
  schedule {
    setId
    startsAt
    endsAt
    revertSetId
  }
}`) as unknown as TypedDocumentString<CancelGlobalSetScheduleMutation, CancelGlobalSetScheduleMutationVariables>;
export const ImportSourcesDocument = new TypedDocumentString(`
    query ImportSources {
  importSources {
    provider
    name
    available
    reason
    message
    importable
    alreadyImported
    note
    runningJobId
  }
}
    `) as unknown as TypedDocumentString<ImportSourcesQuery, ImportSourcesQueryVariables>;
export const ImportPreviewDocument = new TypedDocumentString(`
    query ImportPreview($provider: ImportProvider!) {
  importPreview(provider: $provider) {
    provider
    note
    maxPerImport
    emotes {
      externalId
      name
      tags
      animated
      width
      height
      originListing
      originPersonal
      publicListing
      personalUse
      personalReason
      private
      zeroWidth
      notes
      previewUrl
      alreadyImported
      emoteId
      checked
    }
  }
}
    `) as unknown as TypedDocumentString<ImportPreviewQuery, ImportPreviewQueryVariables>;
export const StartImportDocument = new TypedDocumentString(`
    mutation StartImport($input: StartImportInput!) {
  startImport(input: $input) {
    ...ImportJobFields
  }
}
    fragment ImportJobFields on ImportJob {
  id
  provider
  state
  total
  done
  imported
  skipped
  failed
  error
  createdAt
  finishedAt
  items {
    externalId
    name
    outcome
    reason
    emoteId
  }
}`) as unknown as TypedDocumentString<StartImportMutation, StartImportMutationVariables>;
export const ImportJobDocument = new TypedDocumentString(`
    query ImportJob($id: String!) {
  importJob(id: $id) {
    ...ImportJobFields
  }
}
    fragment ImportJobFields on ImportJob {
  id
  provider
  state
  total
  done
  imported
  skipped
  failed
  error
  createdAt
  finishedAt
  items {
    externalId
    name
    outcome
    reason
    emoteId
  }
}`) as unknown as TypedDocumentString<ImportJobQuery, ImportJobQueryVariables>;
export const DismissImportPromptDocument = new TypedDocumentString(`
    mutation DismissImportPrompt {
  dismissImportPrompt
}
    `) as unknown as TypedDocumentString<DismissImportPromptMutation, DismissImportPromptMutationVariables>;
export const MyIssuedTokensDocument = new TypedDocumentString(`
    query MyIssuedTokens {
  myIssuedTokens {
    ...IssuedTokenFields
  }
}
    fragment IssuedTokenFields on IssuedToken {
  id
  name
  createdAt
  expiresAt
  expired
  revealedAt
  lastUsedAt
}`) as unknown as TypedDocumentString<MyIssuedTokensQuery, MyIssuedTokensQueryVariables>;
export const RevealIssuedTokenDocument = new TypedDocumentString(`
    mutation RevealIssuedToken($id: String!) {
  revealIssuedToken(id: $id) {
    token
    issuedToken {
      ...IssuedTokenFields
    }
  }
}
    fragment IssuedTokenFields on IssuedToken {
  id
  name
  createdAt
  expiresAt
  expired
  revealedAt
  lastUsedAt
}`) as unknown as TypedDocumentString<RevealIssuedTokenMutation, RevealIssuedTokenMutationVariables>;
export const RevokeIssuedTokenDocument = new TypedDocumentString(`
    mutation RevokeIssuedToken($id: String!) {
  revokeIssuedToken(id: $id)
}
    `) as unknown as TypedDocumentString<RevokeIssuedTokenMutation, RevokeIssuedTokenMutationVariables>;
export const AccountIssuedTokensDocument = new TypedDocumentString(`
    query AccountIssuedTokens($accountId: String!) {
  accountIssuedTokens(accountId: $accountId) {
    ...IssuedTokenFields
    createdById
  }
}
    fragment IssuedTokenFields on IssuedToken {
  id
  name
  createdAt
  expiresAt
  expired
  revealedAt
  lastUsedAt
}`) as unknown as TypedDocumentString<AccountIssuedTokensQuery, AccountIssuedTokensQueryVariables>;
export const CreateIssuedTokenDocument = new TypedDocumentString(`
    mutation CreateIssuedToken($accountId: String!, $input: IssuedTokenInput!) {
  createIssuedToken(accountId: $accountId, input: $input) {
    ...IssuedTokenFields
    createdById
  }
}
    fragment IssuedTokenFields on IssuedToken {
  id
  name
  createdAt
  expiresAt
  expired
  revealedAt
  lastUsedAt
}`) as unknown as TypedDocumentString<CreateIssuedTokenMutation, CreateIssuedTokenMutationVariables>;
export const DeleteIssuedTokenDocument = new TypedDocumentString(`
    mutation DeleteIssuedToken($id: String!) {
  deleteIssuedToken(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteIssuedTokenMutation, DeleteIssuedTokenMutationVariables>;
export const LinkedAccountsDocument = new TypedDocumentString(`
    query LinkedAccounts($accountId: String!) {
  linkedAccounts(accountId: $accountId) {
    account {
      id
      displayName
    }
    confidence
    reasons {
      kind
      address
      sameDevice
      accounts
      lastSeenAt
    }
    createdAt
    blocked
    uploadsBlocked
    deleted
  }
}
    `) as unknown as TypedDocumentString<LinkedAccountsQuery, LinkedAccountsQueryVariables>;
export const AccountAddressesDocument = new TypedDocumentString(`
    query AccountAddresses($accountId: String!) {
  accountAddresses(accountId: $accountId) {
    address
    firstSeenAt
    lastSeenAt
    accounts
    restrictions {
      ...IpRestrictionFields
    }
  }
}
    fragment IpRestrictionFields on IpRestriction {
  id
  address
  kind
  reason
  endsAt
  createdAt
  createdBy
}`) as unknown as TypedDocumentString<AccountAddressesQuery, AccountAddressesQueryVariables>;
export const IpRestrictionsDocument = new TypedDocumentString(`
    query IpRestrictions {
  ipRestrictions {
    ...IpRestrictionFields
  }
}
    fragment IpRestrictionFields on IpRestriction {
  id
  address
  kind
  reason
  endsAt
  createdAt
  createdBy
}`) as unknown as TypedDocumentString<IpRestrictionsQuery, IpRestrictionsQueryVariables>;
export const PlaceIpRestrictionDocument = new TypedDocumentString(`
    mutation PlaceIpRestriction($input: IpRestrictionInput!) {
  placeIpRestriction(input: $input) {
    ...IpRestrictionFields
  }
}
    fragment IpRestrictionFields on IpRestriction {
  id
  address
  kind
  reason
  endsAt
  createdAt
  createdBy
}`) as unknown as TypedDocumentString<PlaceIpRestrictionMutation, PlaceIpRestrictionMutationVariables>;
export const LiftIpRestrictionDocument = new TypedDocumentString(`
    mutation LiftIpRestriction($id: String!) {
  liftIpRestriction(id: $id)
}
    `) as unknown as TypedDocumentString<LiftIpRestrictionMutation, LiftIpRestrictionMutationVariables>;
export const EmoteModifiersDocument = new TypedDocumentString(`
    query EmoteModifiers($ids: [ID!]!, $perPage: Int) {
  emoteModifiers {
    code
    name
    moving
  }
  featured: emotes(ids: $ids) {
    id
    name
    host
    animated
    processing
    flags {
      wide
      zeroWidth
    }
    files {
      name
      width
      height
      isStatic
    }
  }
  searchEmotes(query: "", perPage: $perPage, animated: false) {
    items {
      id
      name
      host
      animated
      processing
      flags {
        wide
        zeroWidth
      }
      files {
        name
        width
        height
        isStatic
      }
    }
  }
}
    `) as unknown as TypedDocumentString<EmoteModifiersQuery, EmoteModifiersQueryVariables>;
export const MyChannelsDocument = new TypedDocumentString(`
    query MyChannels {
  myChannels {
    platform
    platformChannelId
    login
    activeSetId
    separateSets
    allowPersonalEmotes
    modifiers
    account {
      id
      displayName
    }
  }
  mySets {
    id
    name
    kind
    owner {
      id
    }
  }
  editorChannels {
    platform
    platformChannelId
    login
    activeSetId
    separateSets
    allowPersonalEmotes
    modifiers
    account {
      id
      displayName
    }
  }
  editorSets {
    id
    name
    kind
    owner {
      id
    }
  }
  editorOf {
    account {
      id
    }
    permissions
  }
}
    `) as unknown as TypedDocumentString<MyChannelsQuery, MyChannelsQueryVariables>;
export const UpdateChannelDocument = new TypedDocumentString(`
    mutation UpdateChannel($platform: Platform!, $id: String!, $input: UpdateChannelSettingsInput!) {
  updateChannelSettings(platform: $platform, id: $id, input: $input) {
    activeSetId
    allowPersonalEmotes
    modifiers
  }
}
    `) as unknown as TypedDocumentString<UpdateChannelMutation, UpdateChannelMutationVariables>;
export const MyEmotesDocument = new TypedDocumentString(`
    query MyEmotes($page: Int, $perPage: Int) {
  myEmotes(page: $page, perPage: $perPage) {
    total
    items {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<MyEmotesQuery, MyEmotesQueryVariables>;
export const UpdateEmoteDocument = new TypedDocumentString(`
    mutation UpdateEmote($id: String!, $input: UpdateEmoteInput!) {
  updateEmote(id: $id, input: $input) {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<UpdateEmoteMutation, UpdateEmoteMutationVariables>;
export const DeleteEmoteDocument = new TypedDocumentString(`
    mutation DeleteEmote($id: String!) {
  deleteEmote(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteEmoteMutation, DeleteEmoteMutationVariables>;
export const NameRulesDocument = new TypedDocumentString(`
    query NameRules {
  nameRules {
    scripts {
      id
      name
      sample
      enabled
    }
    symbols
    updatedAt
    updatedBy {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<NameRulesQuery, NameRulesQueryVariables>;
export const SetNameScriptsDocument = new TypedDocumentString(`
    mutation SetNameScripts($blocked: [String!]!) {
  setNameScripts(blocked: $blocked) {
    scripts {
      id
      name
      sample
      enabled
    }
    symbols
    updatedAt
    updatedBy {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<SetNameScriptsMutation, SetNameScriptsMutationVariables>;
export const MyOfflineScreensDocument = new TypedDocumentString(`
    query MyOfflineScreens {
  myOfflineScreens {
    ...MyOfflineScreensFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment MyOfflineScreensFields on MyOfflineScreens {
  enabled
  subscribed
  twitch
  kick
  uploadsLeft
  current {
    ...OfflineScreenFields
  }
  history {
    ...OfflineScreenFields
  }
  blocked {
    until
  }
  limits {
    maxBytes
    minDurationMs
    maxDurationMs
    minWidth
    minHeight
    maxWidth
    maxHeight
    history
    uploadsPerDay
    formats
  }
}`) as unknown as TypedDocumentString<MyOfflineScreensQuery, MyOfflineScreensQueryVariables>;
export const SetOfflineScreenDocument = new TypedDocumentString(`
    mutation SetOfflineScreen($id: String) {
  setOfflineScreen(id: $id) {
    ...MyOfflineScreensFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment MyOfflineScreensFields on MyOfflineScreens {
  enabled
  subscribed
  twitch
  kick
  uploadsLeft
  current {
    ...OfflineScreenFields
  }
  history {
    ...OfflineScreenFields
  }
  blocked {
    until
  }
  limits {
    maxBytes
    minDurationMs
    maxDurationMs
    minWidth
    minHeight
    maxWidth
    maxHeight
    history
    uploadsPerDay
    formats
  }
}`) as unknown as TypedDocumentString<SetOfflineScreenMutation, SetOfflineScreenMutationVariables>;
export const SetOfflineScreenPlatformsDocument = new TypedDocumentString(`
    mutation SetOfflineScreenPlatforms($twitch: Boolean, $kick: Boolean) {
  setOfflineScreenPlatforms(twitch: $twitch, kick: $kick) {
    ...MyOfflineScreensFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment MyOfflineScreensFields on MyOfflineScreens {
  enabled
  subscribed
  twitch
  kick
  uploadsLeft
  current {
    ...OfflineScreenFields
  }
  history {
    ...OfflineScreenFields
  }
  blocked {
    until
  }
  limits {
    maxBytes
    minDurationMs
    maxDurationMs
    minWidth
    minHeight
    maxWidth
    maxHeight
    history
    uploadsPerDay
    formats
  }
}`) as unknown as TypedDocumentString<SetOfflineScreenPlatformsMutation, SetOfflineScreenPlatformsMutationVariables>;
export const DeleteOfflineScreenDocument = new TypedDocumentString(`
    mutation DeleteOfflineScreen($id: String!) {
  deleteOfflineScreen(id: $id) {
    ...MyOfflineScreensFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment MyOfflineScreensFields on MyOfflineScreens {
  enabled
  subscribed
  twitch
  kick
  uploadsLeft
  current {
    ...OfflineScreenFields
  }
  history {
    ...OfflineScreenFields
  }
  blocked {
    until
  }
  limits {
    maxBytes
    minDurationMs
    maxDurationMs
    minWidth
    minHeight
    maxWidth
    maxHeight
    history
    uploadsPerDay
    formats
  }
}`) as unknown as TypedDocumentString<DeleteOfflineScreenMutation, DeleteOfflineScreenMutationVariables>;
export const AccountOfflineScreenDocument = new TypedDocumentString(`
    query AccountOfflineScreen($accountId: String!) {
  accountOfflineScreen(accountId: $accountId) {
    ...AdminOfflineScreenFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment AdminOfflineScreenFields on AdminOfflineScreen {
  shown
  screens
  current {
    ...OfflineScreenFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<AccountOfflineScreenQuery, AccountOfflineScreenQueryVariables>;
export const RemoveAccountOfflineScreenDocument = new TypedDocumentString(`
    mutation RemoveAccountOfflineScreen($accountId: String!, $id: String, $reason: String!) {
  removeAccountOfflineScreen(accountId: $accountId, id: $id, reason: $reason)
}
    `) as unknown as TypedDocumentString<RemoveAccountOfflineScreenMutation, RemoveAccountOfflineScreenMutationVariables>;
export const RestrictOfflineScreenUploadsDocument = new TypedDocumentString(`
    mutation RestrictOfflineScreenUploads($accountId: String!, $reason: String!, $until: String, $removeCurrent: Boolean) {
  restrictOfflineScreenUploads(
    accountId: $accountId
    reason: $reason
    until: $until
    removeCurrent: $removeCurrent
  ) {
    ...AdminOfflineScreenFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment AdminOfflineScreenFields on AdminOfflineScreen {
  shown
  screens
  current {
    ...OfflineScreenFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<RestrictOfflineScreenUploadsMutation, RestrictOfflineScreenUploadsMutationVariables>;
export const LiftOfflineScreenRestrictionDocument = new TypedDocumentString(`
    mutation LiftOfflineScreenRestriction($accountId: String!) {
  liftOfflineScreenRestriction(accountId: $accountId) {
    ...AdminOfflineScreenFields
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment AdminOfflineScreenFields on AdminOfflineScreen {
  shown
  screens
  current {
    ...OfflineScreenFields
  }
  restriction {
    id
    until
    reason
    createdAt
    createdBy {
      id
      displayName
    }
  }
}`) as unknown as TypedDocumentString<LiftOfflineScreenRestrictionMutation, LiftOfflineScreenRestrictionMutationVariables>;
export const OfflineScreenQueueDocument = new TypedDocumentString(`
    query OfflineScreenQueue($tab: OfflineScreenTab!, $after: String, $perPage: Int) {
  offlineScreenQueue(tab: $tab, after: $after, perPage: $perPage) {
    next
    items {
      id
      at
      framesUrl
      shown
      openReports
      reasons
      sha256
      blocked
      account {
        id
        displayName
        avatar
      }
      removedBy {
        id
        displayName
      }
      screen {
        ...OfflineScreenFields
      }
    }
  }
}
    fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}`) as unknown as TypedDocumentString<OfflineScreenQueueQuery, OfflineScreenQueueQueryVariables>;
export const BlockedOfflineScreensDocument = new TypedDocumentString(`
    query BlockedOfflineScreens {
  blockedOfflineScreens {
    total
    items {
      sha256
      createdAt
      createdBy {
        id
        displayName
      }
    }
  }
}
    `) as unknown as TypedDocumentString<BlockedOfflineScreensQuery, BlockedOfflineScreensQueryVariables>;
export const LiftOfflineScreenBlockDocument = new TypedDocumentString(`
    mutation LiftOfflineScreenBlock($sha256: String!) {
  liftOfflineScreenBlock(sha256: $sha256)
}
    `) as unknown as TypedDocumentString<LiftOfflineScreenBlockMutation, LiftOfflineScreenBlockMutationVariables>;
export const PersonalListsDocument = new TypedDocumentString(`
    query PersonalLists {
  hiddenEmotes {
    emoteId
  }
  hiddenCreators {
    accountId
  }
}
    `) as unknown as TypedDocumentString<PersonalListsQuery, PersonalListsQueryVariables>;
export const HiddenListsDocument = new TypedDocumentString(`
    query HiddenLists {
  hiddenEmotes {
    emoteId
    hiddenAt
    emote {
      ...EmoteFields
    }
  }
  hiddenCreators {
    accountId
    hiddenAt
    account {
      id
      displayName
      avatar
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<HiddenListsQuery, HiddenListsQueryVariables>;
export const HideEmoteDocument = new TypedDocumentString(`
    mutation HideEmote($id: String!) {
  hideEmote(id: $id)
}
    `) as unknown as TypedDocumentString<HideEmoteMutation, HideEmoteMutationVariables>;
export const UnhideEmoteDocument = new TypedDocumentString(`
    mutation UnhideEmote($id: String!) {
  unhideEmote(id: $id)
}
    `) as unknown as TypedDocumentString<UnhideEmoteMutation, UnhideEmoteMutationVariables>;
export const HideCreatorDocument = new TypedDocumentString(`
    mutation HideCreator($accountId: String!) {
  hideCreator(accountId: $accountId)
}
    `) as unknown as TypedDocumentString<HideCreatorMutation, HideCreatorMutationVariables>;
export const UnhideCreatorDocument = new TypedDocumentString(`
    mutation UnhideCreator($accountId: String!) {
  unhideCreator(accountId: $accountId)
}
    `) as unknown as TypedDocumentString<UnhideCreatorMutation, UnhideCreatorMutationVariables>;
export const PlannerTasksDocument = new TypedDocumentString(`
    query PlannerTasks {
  plannerTasks {
    ...PlannerFields
  }
}
    fragment PlannerFields on PlannerTask {
  id
  title
  notes
  milestone
  assigneeId
  assigneeName
  deadline
  status
  revision
}`) as unknown as TypedDocumentString<PlannerTasksQuery, PlannerTasksQueryVariables>;
export const SavePlannerTaskDocument = new TypedDocumentString(`
    mutation SavePlannerTask($input: PlannerTaskInput!, $id: String, $revision: Int) {
  savePlannerTask(input: $input, id: $id, revision: $revision) {
    ...PlannerFields
  }
}
    fragment PlannerFields on PlannerTask {
  id
  title
  notes
  milestone
  assigneeId
  assigneeName
  deadline
  status
  revision
}`) as unknown as TypedDocumentString<SavePlannerTaskMutation, SavePlannerTaskMutationVariables>;
export const DeletePlannerTaskDocument = new TypedDocumentString(`
    mutation DeletePlannerTask($id: String!, $revision: Int!) {
  deletePlannerTask(id: $id, revision: $revision) {
    ...PlannerFields
  }
}
    fragment PlannerFields on PlannerTask {
  id
  title
  notes
  milestone
  assigneeId
  assigneeName
  deadline
  status
  revision
}`) as unknown as TypedDocumentString<DeletePlannerTaskMutation, DeletePlannerTaskMutationVariables>;
export const AccountRolesDocument = new TypedDocumentString(`
    query AccountRoles($accountId: String!) {
  accountRoles(accountId: $accountId) {
    id
    name
    position
    color
  }
}
    `) as unknown as TypedDocumentString<AccountRolesQuery, AccountRolesQueryVariables>;
export const AccountEditorsDocument = new TypedDocumentString(`
    query AccountEditors($accountId: String) {
  accountEditors(accountId: $accountId) {
    ...AccountEditorFields
  }
}
    fragment AccountEditorFields on AccountEditor {
  account {
    id
    displayName
    avatar
  }
  permissions
  allSets
  setIds
  grantedBy {
    id
    displayName
  }
  grantedAt
}`) as unknown as TypedDocumentString<AccountEditorsQuery, AccountEditorsQueryVariables>;
export const EditorOfDocument = new TypedDocumentString(`
    query EditorOf {
  editorOf {
    account {
      id
      displayName
      avatar
    }
    permissions
    allSets
  }
}
    `) as unknown as TypedDocumentString<EditorOfQuery, EditorOfQueryVariables>;
export const AccountSetsDocument = new TypedDocumentString(`
    query AccountSets($accountId: String!) {
  accountSets(accountId: $accountId, preview: 12) {
    id
    name
    kind
    capacity
    slotsUsed
    active
    preview {
      emote {
        ...EmoteFields
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<AccountSetsQuery, AccountSetsQueryVariables>;
export const ProfileMineDocument = new TypedDocumentString(`
    query ProfileMine {
  myChannels {
    platform
    platformChannelId
    login
    activeSetId
  }
  mySets {
    ...SetFields
  }
}
    fragment SetFields on EmoteSet {
  id
  name
  kind
  isDefault
  isExtra
  visibility
  capacity
  slotsUsed
  owner {
    id
    displayName
    avatar
  }
}`) as unknown as TypedDocumentString<ProfileMineQuery, ProfileMineQueryVariables>;
export const ProfileEditedDocument = new TypedDocumentString(`
    query ProfileEdited {
  editorChannels {
    platform
    platformChannelId
    login
    activeSetId
    account {
      id
    }
  }
  editorSets {
    ...SetFields
  }
}
    fragment SetFields on EmoteSet {
  id
  name
  kind
  isDefault
  isExtra
  visibility
  capacity
  slotsUsed
  owner {
    id
    displayName
    avatar
  }
}`) as unknown as TypedDocumentString<ProfileEditedQuery, ProfileEditedQueryVariables>;
export const ReportQueueDocument = new TypedDocumentString(`
    query ReportQueue($page: Int, $perPage: Int) {
  reportQueue(page: $page, perPage: $perPage) {
    total
    items {
      id
      kind
      reason
      reporterId
      state
      createdAt
      emote {
        ...EmoteFields
      }
      sameFile {
        id
        name
        state
        deleted
        owner {
          id
          displayName
        }
      }
      picture {
        ...ReportedPictureFields
      }
      offlineScreen {
        ...OfflineScreenFields
      }
    }
  }
}
    fragment AvatarFiles on CustomAvatar {
  animated
  animatedPreferred
  staticUrl
  animatedUrl
  sizes {
    size
    staticUrl
    animatedUrl
  }
}
fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment OfflineScreenFields on OfflineScreen {
  id
  state
  progress
  errorCode
  error
  animated
  width
  height
  durationMs
  flashing
  createdAt
  posterUrl
  files {
    height
    url
    bytes
  }
}
fragment ReportedPictureFields on ReportedPicture {
  sha256
  current
  blocked
  account {
    id
    displayName
    avatar
  }
  picture {
    id
    state
    animated
    width
    height
    createdAt
    files {
      ...AvatarFiles
    }
  }
}`) as unknown as TypedDocumentString<ReportQueueQuery, ReportQueueQueryVariables>;
export const ResolveReportDocument = new TypedDocumentString(`
    mutation ResolveReport($id: String!, $action: ReportAction!, $note: String, $seenName: String, $seenTags: [String!]) {
  resolveReport(
    id: $id
    action: $action
    note: $note
    seenName: $seenName
    seenTags: $seenTags
  ) {
    id
    state
  }
}
    `) as unknown as TypedDocumentString<ResolveReportMutation, ResolveReportMutationVariables>;
export const ReportPictureDocument = new TypedDocumentString(`
    mutation ReportPicture($accountId: String!, $reason: String!) {
  reportPicture(accountId: $accountId, reason: $reason) {
    id
  }
}
    `) as unknown as TypedDocumentString<ReportPictureMutation, ReportPictureMutationVariables>;
export const BlockedEmoteFilesDocument = new TypedDocumentString(`
    query BlockedEmoteFiles($sha256: String, $page: Int, $perPage: Int) {
  blockedEmoteFiles(sha256: $sha256, page: $page, perPage: $perPage) {
    total
    items {
      id
      sha256
      reason
      emoteId
      emoteName
      createdAt
      createdBy {
        id
        displayName
      }
    }
  }
}
    `) as unknown as TypedDocumentString<BlockedEmoteFilesQuery, BlockedEmoteFilesQueryVariables>;
export const LiftEmoteFileBlockDocument = new TypedDocumentString(`
    mutation LiftEmoteFileBlock($id: String!, $reason: String) {
  liftEmoteFileBlock(id: $id, reason: $reason)
}
    `) as unknown as TypedDocumentString<LiftEmoteFileBlockMutation, LiftEmoteFileBlockMutationVariables>;
export const ReviewEmotesDocument = new TypedDocumentString(`
    mutation ReviewEmotes($ids: [String!]!, $verdict: ReviewVerdict!, $visibility: EmoteVisibility, $reason: String, $seen: [SeenEmote!]) {
  reviewEmotes(
    ids: $ids
    verdict: $verdict
    visibility: $visibility
    reason: $reason
    seen: $seen
  ) {
    done
    failed {
      id
      code
      message
    }
  }
}
    `) as unknown as TypedDocumentString<ReviewEmotesMutation, ReviewEmotesMutationVariables>;
export const ReviewApprovalsDocument = new TypedDocumentString(`
    mutation ReviewApprovals($ids: [String!]!, $input: ApprovalsInput!, $seen: [SeenEmote!], $idempotencyKey: String) {
  reviewApprovals(
    ids: $ids
    input: $input
    seen: $seen
    idempotencyKey: $idempotencyKey
  ) {
    done
    failed {
      id
      code
      message
    }
  }
}
    `) as unknown as TypedDocumentString<ReviewApprovalsMutation, ReviewApprovalsMutationVariables>;
export const RequeueEmotesDocument = new TypedDocumentString(`
    mutation RequeueEmotes($ids: [String!]!) {
  requeueEmotes(ids: $ids) {
    done
    failed {
      id
      code
      message
    }
  }
}
    `) as unknown as TypedDocumentString<RequeueEmotesMutation, RequeueEmotesMutationVariables>;
export const SetEmoteFlagsDocument = new TypedDocumentString(`
    mutation SetEmoteFlags($id: String!, $input: EmoteFlagsInput!) {
  setEmoteFlags(id: $id, input: $input) {
    ...EmoteFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SetEmoteFlagsMutation, SetEmoteFlagsMutationVariables>;
export const DismissReportsDocument = new TypedDocumentString(`
    mutation DismissReports($ids: [String!]!, $note: String) {
  dismissReports(ids: $ids, note: $note) {
    done
    failed {
      id
      code
      message
    }
  }
}
    `) as unknown as TypedDocumentString<DismissReportsMutation, DismissReportsMutationVariables>;
export const EmoteDuplicatesDocument = new TypedDocumentString(`
    query EmoteDuplicates($emoteId: String!) {
  emoteDuplicates(emoteId: $emoteId) {
    sameFile
    similarity
    picture
    emote {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<EmoteDuplicatesQuery, EmoteDuplicatesQueryVariables>;
export const ReviewReasonsDocument = new TypedDocumentString(`
    query ReviewReasons {
  reviewReasons
}
    `) as unknown as TypedDocumentString<ReviewReasonsQuery, ReviewReasonsQueryVariables>;
export const SetReviewReasonsDocument = new TypedDocumentString(`
    mutation SetReviewReasons($reasons: [String!]!) {
  setReviewReasons(reasons: $reasons)
}
    `) as unknown as TypedDocumentString<SetReviewReasonsMutation, SetReviewReasonsMutationVariables>;
export const AccountsByLoginDocument = new TypedDocumentString(`
    query AccountsByLogin($logins: [String!]!) {
  accountsByLogin(logins: $logins) {
    login
    problem
    account {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<AccountsByLoginQuery, AccountsByLoginQueryVariables>;
export const EmotesWithSameFileDocument = new TypedDocumentString(`
    query EmotesWithSameFile($sha256: String!) {
  emotesWithSameFile(sha256: $sha256) {
    id
    name
    owner {
      id
      displayName
    }
  }
}
    `) as unknown as TypedDocumentString<EmotesWithSameFileQuery, EmotesWithSameFileQueryVariables>;
export const AdminCountsDocument = new TypedDocumentString(`
    query AdminCounts($review: Boolean!, $reports: Boolean!, $personal: Boolean!, $bugs: Boolean!, $screens: Boolean!) {
  reviewQueue(page: 1, perPage: 1) @include(if: $review) {
    total
    counts {
      personal
    }
  }
  personalQueue: reviewQueue(page: 1, perPage: 1, filter: {tab: PERSONAL}) @include(if: $personal) {
    total
  }
  reportQueue(page: 1, perPage: 1) @include(if: $reports) {
    total
  }
  bugReportCounts @include(if: $bugs) {
    open
    inProgress
  }
  reportedOfflineScreens @include(if: $screens)
  globalSet {
    id
  }
}
    `) as unknown as TypedDocumentString<AdminCountsQuery, AdminCountsQueryVariables>;
export const ReviewQueueDocument = new TypedDocumentString(`
    query ReviewQueue($page: Int, $perPage: Int, $filter: ReviewQueueFilter, $order: ReviewQueueOrder) {
  reviewQueue(page: $page, perPage: $perPage, filter: $filter, order: $order) {
    total
    counts {
      pending
      public
      limited
      personal
    }
    subscriberIds
    items {
      ...EmoteFields
      uploadCountry
      uploadRegion
      nameScript
      frameCount
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<ReviewQueueQuery, ReviewQueueQueryVariables>;
export const ReviewQueueFacetsDocument = new TypedDocumentString(`
    query ReviewQueueFacets($filter: ReviewQueueFilter) {
  reviewQueueFacets(filter: $filter) {
    regions {
      key
      count
    }
    countries {
      key
      count
    }
    scripts {
      key
      count
    }
  }
}
    `) as unknown as TypedDocumentString<ReviewQueueFacetsQuery, ReviewQueueFacetsQueryVariables>;
export const ApproveDocument = new TypedDocumentString(`
    mutation Approve($id: String!, $visibility: EmoteVisibility, $seenName: String, $seenTags: [String!]) {
  approveEmote(
    id: $id
    visibility: $visibility
    seenName: $seenName
    seenTags: $seenTags
  ) {
    id
    state
    visibility
  }
}
    `) as unknown as TypedDocumentString<ApproveMutation, ApproveMutationVariables>;
export const EmoteHistoryDocument = new TypedDocumentString(`
    query EmoteHistory($emoteId: String!) {
  emoteHistory(emoteId: $emoteId) {
    id
    actorId
    action
    before
    after
    createdAt
  }
}
    `) as unknown as TypedDocumentString<EmoteHistoryQuery, EmoteHistoryQueryVariables>;
export const EmoteNotesDocument = new TypedDocumentString(`
    query EmoteNotes($emoteId: String!) {
  emoteNotes(emoteId: $emoteId) {
    id
    authorId
    body
    createdAt
  }
}
    `) as unknown as TypedDocumentString<EmoteNotesQuery, EmoteNotesQueryVariables>;
export const AddEmoteNoteDocument = new TypedDocumentString(`
    mutation AddEmoteNote($emoteId: String!, $body: String!) {
  addEmoteNote(emoteId: $emoteId, body: $body) {
    id
    authorId
    body
    createdAt
  }
}
    `) as unknown as TypedDocumentString<AddEmoteNoteMutation, AddEmoteNoteMutationVariables>;
export const DeleteEmoteNoteDocument = new TypedDocumentString(`
    mutation DeleteEmoteNote($id: String!) {
  deleteEmoteNote(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteEmoteNoteMutation, DeleteEmoteNoteMutationVariables>;
export const ReviewUploaderNamesDocument = new TypedDocumentString(`
    query ReviewUploaderNames($accountIds: [String!]!) {
  accountCosmetics(accountIds: $accountIds, withNameColor: true) {
    accountId
    paint {
      ...PaintFields
    }
    nameColor
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<ReviewUploaderNamesQuery, ReviewUploaderNamesQueryVariables>;
export const MyKarmaDocument = new TypedDocumentString(`
    query MyKarma {
  myKarma {
    ...KarmaFields
  }
}
    fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}`) as unknown as TypedDocumentString<MyKarmaQuery, MyKarmaQueryVariables>;
export const AccountKarmaDocument = new TypedDocumentString(`
    query AccountKarma($accountId: String!) {
  accountKarma(accountId: $accountId) {
    ...KarmaFields
  }
}
    fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}`) as unknown as TypedDocumentString<AccountKarmaQuery, AccountKarmaQueryVariables>;
export const ResetAccountKarmaDocument = new TypedDocumentString(`
    mutation ResetAccountKarma($accountId: String!) {
  resetAccountKarma(accountId: $accountId) {
    ...KarmaFields
  }
}
    fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}`) as unknown as TypedDocumentString<ResetAccountKarmaMutation, ResetAccountKarmaMutationVariables>;
export const MyKarmaHistoryDocument = new TypedDocumentString(`
    query MyKarmaHistory($first: Int) {
  myKarma {
    ...KarmaFields
  }
  myKarmaHistory(first: $first) {
    ...KarmaHistoryFields
  }
}
    fragment KarmaHistoryFields on KarmaHistory {
  events {
    at
    kind
    delta
    pointsAfter
    streakAfter
    emoteId
    emoteName
    derived
  }
  series {
    at
    points
  }
}
fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}`) as unknown as TypedDocumentString<MyKarmaHistoryQuery, MyKarmaHistoryQueryVariables>;
export const AccountKarmaHistoryDocument = new TypedDocumentString(`
    query AccountKarmaHistory($accountId: String!, $first: Int) {
  accountKarma(accountId: $accountId) {
    ...KarmaFields
  }
  accountKarmaHistory(accountId: $accountId, first: $first) {
    ...KarmaHistoryFields
  }
}
    fragment KarmaHistoryFields on KarmaHistory {
  events {
    at
    kind
    delta
    pointsAfter
    streakAfter
    emoteId
    emoteName
    derived
  }
  series {
    at
    points
  }
}
fragment KarmaFields on UploaderKarma {
  points
  streak
  nextApprovalAdds
  threshold
  floor
  instantApproval
  lastApprovedAt
  nextDecayAt
  paused
}`) as unknown as TypedDocumentString<AccountKarmaHistoryQuery, AccountKarmaHistoryQueryVariables>;
export const AccountInstantApprovalDocument = new TypedDocumentString(`
    query AccountInstantApproval($accountId: String!) {
  accountInstantApproval(accountId: $accountId) {
    accountId
    enabled
    since
    by
  }
}
    `) as unknown as TypedDocumentString<AccountInstantApprovalQuery, AccountInstantApprovalQueryVariables>;
export const SetInstantApprovalDocument = new TypedDocumentString(`
    mutation SetInstantApproval($accountId: String!, $enabled: Boolean!) {
  setInstantApproval(accountId: $accountId, enabled: $enabled) {
    accountId
    enabled
    since
    by
  }
}
    `) as unknown as TypedDocumentString<SetInstantApprovalMutation, SetInstantApprovalMutationVariables>;
export const RolesDocument = new TypedDocumentString(`
    query Roles {
  roles {
    ...RoleFields
  }
  permissions
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<RolesQuery, RolesQueryVariables>;
export const LimitDefaultsDocument = new TypedDocumentString(`
    query LimitDefaults {
  limitDefaults {
    ...RoleLimitFields
  }
}
    fragment RoleLimitFields on RoleLimit {
  key
  group
  default
  max
  windowSeconds
  value
}`) as unknown as TypedDocumentString<LimitDefaultsQuery, LimitDefaultsQueryVariables>;
export const RoleLimitsDocument = new TypedDocumentString(`
    query RoleLimits($id: String!) {
  roleLimits(id: $id) {
    ...RoleLimitFields
  }
}
    fragment RoleLimitFields on RoleLimit {
  key
  group
  default
  max
  windowSeconds
  value
}`) as unknown as TypedDocumentString<RoleLimitsQuery, RoleLimitsQueryVariables>;
export const SetRoleLimitsDocument = new TypedDocumentString(`
    mutation SetRoleLimits($id: String!, $limits: [RoleLimitInput!]!) {
  setRoleLimits(id: $id, limits: $limits) {
    ...RoleLimitFields
  }
}
    fragment RoleLimitFields on RoleLimit {
  key
  group
  default
  max
  windowSeconds
  value
}`) as unknown as TypedDocumentString<SetRoleLimitsMutation, SetRoleLimitsMutationVariables>;
export const UploadQuotaDocument = new TypedDocumentString(`
    query UploadQuota($ownerId: String) {
  uploadQuota(ownerId: $ownerId) {
    accountId
    pending
    pendingMax
    uploadsThisHour
    uploadsPerHour
    maxBytes
    maxSide
    maxFrames
    maxFps
    maxAspect
    maxTall
    instantApproval
  }
}
    `) as unknown as TypedDocumentString<UploadQuotaQuery, UploadQuotaQueryVariables>;
export const PublicLimitsDocument = new TypedDocumentString(`
    query PublicLimits {
  limits {
    emote {
      ...MediaLimitFields
    }
    badge {
      ...MediaLimitFields
    }
    paint {
      ...MediaLimitFields
    }
    names {
      emote {
        min
        max
      }
      set {
        min
        max
      }
      badge {
        min
        max
      }
      paint {
        min
        max
      }
      tooltip {
        min
        max
      }
    }
    tags {
      max
      maxLen
    }
    rates {
      key
      count
      windowSeconds
    }
    account {
      key
      default
      effective
      windowSeconds
    }
  }
}
    fragment MediaLimitFields on MediaLimits {
  maxBytes
  maxSide
  maxFrames
  maxFps
  maxTotalPixels
  maxDurationMs
  minSide
  maxAspect
  maxTall
  maxServedSide
}`) as unknown as TypedDocumentString<PublicLimitsQuery, PublicLimitsQueryVariables>;
export const CreateRoleDocument = new TypedDocumentString(`
    mutation CreateRole($input: CreateRoleInput!) {
  createRole(input: $input) {
    ...RoleFields
  }
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<CreateRoleMutation, CreateRoleMutationVariables>;
export const UpdateRoleDocument = new TypedDocumentString(`
    mutation UpdateRole($id: String!, $input: UpdateRoleInput!) {
  updateRole(id: $id, input: $input) {
    ...RoleFields
  }
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<UpdateRoleMutation, UpdateRoleMutationVariables>;
export const SetRoleLockedDocument = new TypedDocumentString(`
    mutation SetRoleLocked($id: String!, $locked: Boolean!) {
  setRoleLocked(id: $id, locked: $locked) {
    ...RoleFields
  }
}
    fragment RoleFields on Role {
  id
  name
  description
  position
  permissions
  denies
  public
  invisible
  color
  builtIn
  locked
  editable
  movable
  lockable
  assignable
}`) as unknown as TypedDocumentString<SetRoleLockedMutation, SetRoleLockedMutationVariables>;
export const DeleteRoleDocument = new TypedDocumentString(`
    mutation DeleteRole($id: String!) {
  deleteRole(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteRoleMutation, DeleteRoleMutationVariables>;
export const QuickSearchDocument = new TypedDocumentString(`
    query QuickSearch($query: String!, $includeDeleted: Boolean) {
  quickSearch(query: $query, includeDeleted: $includeDeleted) {
    emotes {
      ...EmoteFields
    }
    users {
      account {
        id
        displayName
        avatar
      }
      identities {
        platform
        login
        displayName
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<QuickSearchQuery, QuickSearchQueryVariables>;
export const EditableChannelsDocument = new TypedDocumentString(`
    query EditableChannels {
  myEditableChannels {
    role
    channel {
      platform
      login
      account {
        id
        displayName
        avatar
      }
    }
    onlySets {
      id
      name
    }
  }
}
    `) as unknown as TypedDocumentString<EditableChannelsQuery, EditableChannelsQueryVariables>;
export const SeasonsDocument = new TypedDocumentString(`
    query Seasons($includeRetired: Boolean! = false) {
  seasons(includeRetired: $includeRetired) {
    ...SeasonFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<SeasonsQuery, SeasonsQueryVariables>;
export const EmoteSeasonalDocument = new TypedDocumentString(`
    query EmoteSeasonal($id: String!) {
  emoteSeasonal(id: $id) {
    versions {
      linkId
      season {
        ...SeasonFields
      }
      emote {
        ...EmoteFields
      }
    }
    versionOf {
      linkId
      season {
        ...SeasonFields
      }
      emote {
        ...EmoteFields
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<EmoteSeasonalQuery, EmoteSeasonalQueryVariables>;
export const SeasonalPermitDocument = new TypedDocumentString(`
    query SeasonalPermit {
  seasonalPermit {
    allowed
    code
    message
    reviewer
    allowedFrom
  }
}
    `) as unknown as TypedDocumentString<SeasonalPermitQuery, SeasonalPermitQueryVariables>;
export const SuggestSeasonalVersionDocument = new TypedDocumentString(`
    mutation SuggestSeasonalVersion($input: SuggestSeasonalInput!) {
  suggestSeasonalVersion(input: $input) {
    id
    state
  }
}
    `) as unknown as TypedDocumentString<SuggestSeasonalVersionMutation, SuggestSeasonalVersionMutationVariables>;
export const ReportSeasonalLinkDocument = new TypedDocumentString(`
    mutation ReportSeasonalLink($id: String!, $reason: String!) {
  reportSeasonalLink(id: $id, reason: $reason)
}
    `) as unknown as TypedDocumentString<ReportSeasonalLinkMutation, ReportSeasonalLinkMutationVariables>;
export const SeasonalQueueDocument = new TypedDocumentString(`
    query SeasonalQueue($section: SeasonalQueueSection! = PENDING, $page: Int! = 1, $perPage: Int! = 50) {
  seasonalQueue(section: $section, page: $page, perPage: $perPage) {
    total
    page
    perPage
    items {
      ...SeasonalLinkFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}`) as unknown as TypedDocumentString<SeasonalQueueQuery, SeasonalQueueQueryVariables>;
export const SeasonalLinkDocument = new TypedDocumentString(`
    query SeasonalLink($id: String!) {
  seasonalLink(id: $id) {
    link {
      ...SeasonalLinkFields
    }
    family {
      ...EmoteFamilyFields
    }
    reports {
      id
      reporter {
        id
        displayName
        avatar
      }
      reason
      state
      createdAt
      resolvedAt
    }
    otherLinks {
      ...SeasonalLinkFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}
fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<SeasonalLinkQuery, SeasonalLinkQueryVariables>;
export const SeasonalCountsDocument = new TypedDocumentString(`
    query SeasonalCounts {
  seasonalCounts {
    pending
    secondApproval
    reported
  }
}
    `) as unknown as TypedDocumentString<SeasonalCountsQuery, SeasonalCountsQueryVariables>;
export const ApproveSeasonalLinkDocument = new TypedDocumentString(`
    mutation ApproveSeasonalLink($id: String!) {
  approveSeasonalLink(id: $id) {
    ...SeasonalLinkFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}`) as unknown as TypedDocumentString<ApproveSeasonalLinkMutation, ApproveSeasonalLinkMutationVariables>;
export const RejectSeasonalLinkDocument = new TypedDocumentString(`
    mutation RejectSeasonalLink($id: String!, $reason: String) {
  rejectSeasonalLink(id: $id, reason: $reason) {
    ...SeasonalLinkFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}`) as unknown as TypedDocumentString<RejectSeasonalLinkMutation, RejectSeasonalLinkMutationVariables>;
export const UpdateSeasonalLinkDocument = new TypedDocumentString(`
    mutation UpdateSeasonalLink($id: String!, $input: SeasonalLinkChange!) {
  updateSeasonalLink(id: $id, input: $input) {
    ...SeasonalLinkFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}`) as unknown as TypedDocumentString<UpdateSeasonalLinkMutation, UpdateSeasonalLinkMutationVariables>;
export const KeepSeasonalLinkDocument = new TypedDocumentString(`
    mutation KeepSeasonalLink($id: String!) {
  keepSeasonalLink(id: $id) {
    ...SeasonalLinkFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SeasonalLinkFields on SeasonalLink {
  id
  state
  season {
    ...SeasonFields
  }
  version {
    ...EmoteFields
  }
  original {
    ...EmoteFields
  }
  familyId
  similarity
  needsSecond
  nearIdentical
  source
  creator {
    id
    displayName
    avatar
  }
  firstReviewer {
    id
    displayName
    avatar
  }
  firstReviewedAt
  secondReviewer {
    id
    displayName
    avatar
  }
  decidedBy {
    id
    displayName
    avatar
  }
  decidedAt
  reason
  pulledAt
  openReports
  versionListed
  fileChanged
  served
  createdAt
  queuedAt
}`) as unknown as TypedDocumentString<KeepSeasonalLinkMutation, KeepSeasonalLinkMutationVariables>;
export const EmoteFamilyDocument = new TypedDocumentString(`
    query EmoteFamily($emoteId: String!) {
  emoteFamily(emoteId: $emoteId) {
    ...EmoteFamilyFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<EmoteFamilyQuery, EmoteFamilyQueryVariables>;
export const EmoteFamilySuggestionsDocument = new TypedDocumentString(`
    query EmoteFamilySuggestions($emoteId: String!) {
  emoteFamilySuggestions(emoteId: $emoteId) {
    similarity
    sameFile
    emote {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<EmoteFamilySuggestionsQuery, EmoteFamilySuggestionsQueryVariables>;
export const AddEmoteFamilyMemberDocument = new TypedDocumentString(`
    mutation AddEmoteFamilyMember($emoteId: String!, $memberId: String!) {
  addEmoteFamilyMember(emoteId: $emoteId, memberId: $memberId) {
    ...EmoteFamilyFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<AddEmoteFamilyMemberMutation, AddEmoteFamilyMemberMutationVariables>;
export const RemoveEmoteFamilyMemberDocument = new TypedDocumentString(`
    mutation RemoveEmoteFamilyMember($emoteId: String!) {
  removeEmoteFamilyMember(emoteId: $emoteId) {
    ...EmoteFamilyFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<RemoveEmoteFamilyMemberMutation, RemoveEmoteFamilyMemberMutationVariables>;
export const MergeEmoteFamiliesDocument = new TypedDocumentString(`
    mutation MergeEmoteFamilies($intoEmoteId: String!, $fromEmoteId: String!) {
  mergeEmoteFamilies(intoEmoteId: $intoEmoteId, fromEmoteId: $fromEmoteId) {
    ...EmoteFamilyFields
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment EmoteFamilyFields on EmoteFamily {
  id
  members {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<MergeEmoteFamiliesMutation, MergeEmoteFamiliesMutationVariables>;
export const CreateSeasonDocument = new TypedDocumentString(`
    mutation CreateSeason($input: SeasonInput!) {
  createSeason(input: $input) {
    ...SeasonFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<CreateSeasonMutation, CreateSeasonMutationVariables>;
export const UpdateSeasonDocument = new TypedDocumentString(`
    mutation UpdateSeason($id: String!, $input: SeasonUpdate!) {
  updateSeason(id: $id, input: $input) {
    ...SeasonFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<UpdateSeasonMutation, UpdateSeasonMutationVariables>;
export const SetSeasonYearDocument = new TypedDocumentString(`
    mutation SetSeasonYear($id: String!, $year: Int!, $startsOn: String!, $endsOn: String!) {
  setSeasonYear(id: $id, year: $year, startsOn: $startsOn, endsOn: $endsOn) {
    ...SeasonFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<SetSeasonYearMutation, SetSeasonYearMutationVariables>;
export const ClearSeasonYearDocument = new TypedDocumentString(`
    mutation ClearSeasonYear($id: String!, $year: Int!) {
  clearSeasonYear(id: $id, year: $year) {
    ...SeasonFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}`) as unknown as TypedDocumentString<ClearSeasonYearMutation, ClearSeasonYearMutationVariables>;
export const DeleteSeasonDocument = new TypedDocumentString(`
    mutation DeleteSeason($id: String!) {
  deleteSeason(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteSeasonMutation, DeleteSeasonMutationVariables>;
export const MySetsDocument = new TypedDocumentString(`
    query MySets {
  mySets {
    ...SetFields
  }
  editorSets {
    ...SetFields
  }
  editorOf {
    account {
      id
      displayName
    }
    permissions
  }
}
    fragment SetFields on EmoteSet {
  id
  name
  kind
  isDefault
  isExtra
  visibility
  capacity
  slotsUsed
  owner {
    id
    displayName
    avatar
  }
}`) as unknown as TypedDocumentString<MySetsQuery, MySetsQueryVariables>;
export const MySetMembersDocument = new TypedDocumentString(`
    query MySetMembers {
  mySets {
    id
    emotes {
      name
      emote {
        id
      }
    }
  }
  editorSets {
    id
    emotes {
      name
      emote {
        id
      }
    }
  }
}
    `) as unknown as TypedDocumentString<MySetMembersQuery, MySetMembersQueryVariables>;
export const SetEmotesDocument = new TypedDocumentString(`
    query SetEmotes($id: String!, $query: String, $page: Int, $perPage: Int) {
  setEmotes(id: $id, query: $query, page: $page, perPage: $perPage) {
    total
    items {
      name
      zeroWidth
      addedAt
      emote {
        ...EmoteFields
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SetEmotesQuery, SetEmotesQueryVariables>;
export const SetSlotsDocument = new TypedDocumentString(`
    query SetSlots($id: String!, $page: Int, $perPage: Int) {
  set(id: $id) {
    id
    capacity
    slotsUsed
  }
  setEmotes(id: $id, page: $page, perPage: $perPage) {
    total
    items {
      name
      emote {
        id
      }
    }
  }
}
    `) as unknown as TypedDocumentString<SetSlotsQuery, SetSlotsQueryVariables>;
export const CreateSetDocument = new TypedDocumentString(`
    mutation CreateSet($input: CreateSetInput!) {
  createSet(input: $input) {
    id
  }
}
    `) as unknown as TypedDocumentString<CreateSetMutation, CreateSetMutationVariables>;
export const UpdateSetDocument = new TypedDocumentString(`
    mutation UpdateSet($id: String!, $input: UpdateSetInput!) {
  updateSet(id: $id, input: $input) {
    id
    name
    visibility
    capacity
    capacityOverride
    tags
  }
}
    `) as unknown as TypedDocumentString<UpdateSetMutation, UpdateSetMutationVariables>;
export const DeleteSetDocument = new TypedDocumentString(`
    mutation DeleteSet($id: String!) {
  deleteSet(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteSetMutation, DeleteSetMutationVariables>;
export const SetCapacityRangeDocument = new TypedDocumentString(`
    query SetCapacityRange($id: String!) {
  setCapacityRange(id: $id) {
    min
    max
    ownerMax
    used
    staff
    unlocked
  }
}
    `) as unknown as TypedDocumentString<SetCapacityRangeQuery, SetCapacityRangeQueryVariables>;
export const SetMenuDocument = new TypedDocumentString(`
    query SetMenu($id: String!) {
  setCapacityRange(id: $id) {
    min
    max
    ownerMax
    used
    staff
    unlocked
  }
  editorOf {
    account {
      id
    }
    permissions
    allSets
    setIds
  }
  myChannels {
    platform
    platformChannelId
    login
    activeSetId
    account {
      id
    }
  }
  editorChannels {
    platform
    platformChannelId
    login
    activeSetId
    account {
      id
    }
  }
}
    `) as unknown as TypedDocumentString<SetMenuQuery, SetMenuQueryVariables>;
export const AddSetEmoteDocument = new TypedDocumentString(`
    mutation AddSetEmote($setId: String!, $emoteId: String!, $input: AddSetEmoteInput) {
  addSetEmote(setId: $setId, emoteId: $emoteId, input: $input) {
    name
  }
}
    `) as unknown as TypedDocumentString<AddSetEmoteMutation, AddSetEmoteMutationVariables>;
export const UpdateSetEmoteDocument = new TypedDocumentString(`
    mutation UpdateSetEmote($setId: String!, $emoteId: String!, $name: String, $input: UpdateSetEmoteInput!) {
  updateSetEmote(setId: $setId, emoteId: $emoteId, name: $name, input: $input) {
    name
    zeroWidth
  }
}
    `) as unknown as TypedDocumentString<UpdateSetEmoteMutation, UpdateSetEmoteMutationVariables>;
export const RemoveSetEmoteDocument = new TypedDocumentString(`
    mutation RemoveSetEmote($setId: String!, $emoteId: String!, $name: String) {
  removeSetEmote(setId: $setId, emoteId: $emoteId, name: $name)
}
    `) as unknown as TypedDocumentString<RemoveSetEmoteMutation, RemoveSetEmoteMutationVariables>;
export const RemoveSetEditorDocument = new TypedDocumentString(`
    mutation RemoveSetEditor($setId: String!, $accountId: String!) {
  removeSetEditor(setId: $setId, accountId: $accountId)
}
    `) as unknown as TypedDocumentString<RemoveSetEditorMutation, RemoveSetEditorMutationVariables>;
export const SetHistoryDocument = new TypedDocumentString(`
    query SetHistory($setId: String!) {
  setHistory(setId: $setId) {
    version
    actions {
      actorId
      actorName
      action
      name
      nextName
      at
    }
    snapshots {
      at
      total
      added
      removed
      unavailable
    }
  }
}
    `) as unknown as TypedDocumentString<SetHistoryQuery, SetHistoryQueryVariables>;
export const RestoreSetSnapshotDocument = new TypedDocumentString(`
    mutation RestoreSetSnapshot($setId: String!, $at: String!, $expectedVersion: String!) {
  restoreSetSnapshot(setId: $setId, at: $at, expectedVersion: $expectedVersion)
}
    `) as unknown as TypedDocumentString<RestoreSetSnapshotMutation, RestoreSetSnapshotMutationVariables>;
export const ChannelSetSchedulesDocument = new TypedDocumentString(`
    query ChannelSetSchedules($platform: Platform!, $id: String!) {
  channelSetSchedules(platform: $platform, id: $id) {
    ...SetSchedulesFields
  }
}
    fragment SetSchedulesFields on SetSchedules {
  schedules {
    id
    setId
    setName
    kind
    timeZone
    startsAt
    endsAt
    days
    startTime
    endTime
  }
  activeSetId
  activeSetName
  runningId
  returnSetId
  next {
    at
    starts
    setId
    setName
  }
}`) as unknown as TypedDocumentString<ChannelSetSchedulesQuery, ChannelSetSchedulesQueryVariables>;
export const AddSetScheduleDocument = new TypedDocumentString(`
    mutation AddSetSchedule($platform: Platform!, $id: String!, $input: SetScheduleInput!) {
  addSetSchedule(platform: $platform, id: $id, input: $input) {
    ...SetSchedulesFields
  }
}
    fragment SetSchedulesFields on SetSchedules {
  schedules {
    id
    setId
    setName
    kind
    timeZone
    startsAt
    endsAt
    days
    startTime
    endTime
  }
  activeSetId
  activeSetName
  runningId
  returnSetId
  next {
    at
    starts
    setId
    setName
  }
}`) as unknown as TypedDocumentString<AddSetScheduleMutation, AddSetScheduleMutationVariables>;
export const RemoveSetScheduleDocument = new TypedDocumentString(`
    mutation RemoveSetSchedule($platform: Platform!, $id: String!, $scheduleId: String!) {
  removeSetSchedule(platform: $platform, id: $id, scheduleId: $scheduleId) {
    ...SetSchedulesFields
  }
}
    fragment SetSchedulesFields on SetSchedules {
  schedules {
    id
    setId
    setName
    kind
    timeZone
    startsAt
    endsAt
    days
    startTime
    endTime
  }
  activeSetId
  activeSetName
  runningId
  returnSetId
  next {
    at
    starts
    setId
    setName
  }
}`) as unknown as TypedDocumentString<RemoveSetScheduleMutation, RemoveSetScheduleMutationVariables>;
export const SetThemesDocument = new TypedDocumentString(`
    query SetThemes($setId: String!) {
  setThemes(setId: $setId) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<SetThemesQuery, SetThemesQueryVariables>;
export const SetThemeSlotsDocument = new TypedDocumentString(`
    query SetThemeSlots($themeId: String!) {
  setThemeSlots(themeId: $themeId) {
    name
    emote {
      ...EmoteFields
    }
    version {
      ...EmoteFields
    }
    suggestions {
      ...EmoteFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SetThemeSlotsQuery, SetThemeSlotsQueryVariables>;
export const CreateSetThemeDocument = new TypedDocumentString(`
    mutation CreateSetTheme($setId: String!, $season: String, $name: String) {
  createSetTheme(setId: $setId, season: $season, name: $name) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<CreateSetThemeMutation, CreateSetThemeMutationVariables>;
export const UpdateSetThemeDocument = new TypedDocumentString(`
    mutation UpdateSetTheme($id: String!, $name: String, $automatic: Boolean, $timeZone: String) {
  updateSetTheme(id: $id, name: $name, automatic: $automatic, timeZone: $timeZone) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<UpdateSetThemeMutation, UpdateSetThemeMutationVariables>;
export const SwitchSetThemeDocument = new TypedDocumentString(`
    mutation SwitchSetTheme($setId: String!, $themeId: String, $untilSeasonEnds: Boolean!) {
  switchSetTheme(
    setId: $setId
    themeId: $themeId
    untilSeasonEnds: $untilSeasonEnds
  ) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<SwitchSetThemeMutation, SwitchSetThemeMutationVariables>;
export const PickSetThemeVersionDocument = new TypedDocumentString(`
    mutation PickSetThemeVersion($themeId: String!, $name: String!, $emoteId: String) {
  pickSetThemeVersion(themeId: $themeId, name: $name, emoteId: $emoteId) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<PickSetThemeVersionMutation, PickSetThemeVersionMutationVariables>;
export const DeleteSetThemeDocument = new TypedDocumentString(`
    mutation DeleteSetTheme($id: String!) {
  deleteSetTheme(id: $id) {
    ...SetThemesFields
  }
}
    fragment SeasonFields on Season {
  id
  key
  name
  defaultStart
  defaultEnd
  moving
  retired
  years {
    year
    startsOn
    endsOn
  }
}
fragment SetThemesFields on SetThemes {
  setId
  themes {
    id
    name
    season {
      ...SeasonFields
    }
    automatic
    timeZone
    versions
    runningUntil
  }
  activeId
  endsWithSeason
}`) as unknown as TypedDocumentString<DeleteSetThemeMutation, DeleteSetThemeMutationVariables>;
export const PublicSetDocument = new TypedDocumentString(`
    query PublicSet($id: String!, $emotesUpTo: Int) {
  set(id: $id, emotesUpTo: $emotesUpTo) {
    id
    name
    kind
    isDefault
    isExtra
    visibility
    capacity
    capacityOverride
    slotsUsed
    tags
    createdAt
    version
    owner {
      id
      displayName
      avatar
    }
    emotes {
      name
      zeroWidth
      addedAt
      emote {
        ...EmoteFields
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<PublicSetQuery, PublicSetQueryVariables>;
export const SetChangesDocument = new TypedDocumentString(`
    query SetChanges($id: String!, $since: Int!) {
  setChanges(id: $id, since: $since) {
    version
    full
    removedNames
    added {
      ...SetMemberFields
    }
    renamed {
      ...SetMemberFields
    }
    updated {
      ...SetMemberFields
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}
fragment SetMemberFields on SetEmote {
  name
  zeroWidth
  addedAt
  emote {
    ...EmoteFields
  }
}`) as unknown as TypedDocumentString<SetChangesQuery, SetChangesQueryVariables>;
export const SetEditorsDocument = new TypedDocumentString(`
    query SetEditors($id: String!) {
  setEditors(setId: $id) {
    id
    displayName
    avatar
  }
}
    `) as unknown as TypedDocumentString<SetEditorsQuery, SetEditorsQueryVariables>;
export const SetNameClashesDocument = new TypedDocumentString(`
    query SetNameClashes($id: String!) {
  setNameClashes(setId: $id) {
    channel
    checked
    unavailable
    note
    clashes {
      name
      emote {
        name
        emote {
          ...EmoteFields
        }
      }
      sources {
        provider
        scope
      }
    }
  }
}
    fragment EmoteFields on Emote {
  id
  name
  state
  processing
  animated
  tags
  host
  createdAt
  channelCount
  visibility
  approvals {
    publicListing
    personalUse
    listingRequested
  }
  flags {
    zeroWidth
    private
    wide
  }
  owner {
    id
    displayName
    avatar
  }
  deleted {
    at
  }
  files {
    name
    format
    scale
    width
    height
    size
    isStatic
  }
}`) as unknown as TypedDocumentString<SetNameClashesQuery, SetNameClashesQueryVariables>;
export const CloneSetDocument = new TypedDocumentString(`
    mutation CloneSet($id: String!, $name: String, $visibility: SetVisibility) {
  cloneSet(id: $id, name: $name, visibility: $visibility) {
    copied
    skipped
    set {
      id
      name
    }
  }
}
    `) as unknown as TypedDocumentString<CloneSetMutation, CloneSetMutationVariables>;
export const ShopItemsDocument = new TypedDocumentString(`
    query ShopItems($all: Boolean) {
  shopItems(all: $all) {
    ...ShopItemFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}`) as unknown as TypedDocumentString<ShopItemsQuery, ShopItemsQueryVariables>;
export const ShopLayoutDocument = new TypedDocumentString(`
    query ShopLayout($all: Boolean) {
  shopLayout(all: $all) {
    ...ShopLayoutFields
  }
}
    fragment ShopLayoutFields on ShopLayout {
  version
  rest
  rows {
    height
    blocks {
      width
      columns
      itemIds
    }
  }
}`) as unknown as TypedDocumentString<ShopLayoutQuery, ShopLayoutQueryVariables>;
export const SaveShopLayoutDocument = new TypedDocumentString(`
    mutation SaveShopLayout($input: ShopLayoutInput!) {
  saveShopLayout(input: $input) {
    ...ShopLayoutFields
  }
}
    fragment ShopLayoutFields on ShopLayout {
  version
  rest
  rows {
    height
    blocks {
      width
      columns
      itemIds
    }
  }
}`) as unknown as TypedDocumentString<SaveShopLayoutMutation, SaveShopLayoutMutationVariables>;
export const ShopItemDocument = new TypedDocumentString(`
    query ShopItem($id: String!) {
  shopItem(id: $id) {
    ...ShopItemFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}`) as unknown as TypedDocumentString<ShopItemQuery, ShopItemQueryVariables>;
export const ShopStatusDocument = new TypedDocumentString(`
    query ShopStatus {
  shopStatus {
    paused
    banner {
      ...ShopBannerFields
    }
  }
}
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}`) as unknown as TypedDocumentString<ShopStatusQuery, ShopStatusQueryVariables>;
export const ShopSettingsDocument = new TypedDocumentString(`
    query ShopSettings {
  shopSettings {
    ...ShopSettingsFields
  }
}
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}
fragment ShopSettingsFields on ShopSettings {
  paused
  pausedAt
  banner {
    ...ShopBannerFields
  }
  bannerLive
  updatedAt
  updatedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<ShopSettingsQuery, ShopSettingsQueryVariables>;
export const SetShopPausedDocument = new TypedDocumentString(`
    mutation SetShopPaused($paused: Boolean!) {
  setShopPaused(paused: $paused) {
    ...ShopSettingsFields
  }
}
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}
fragment ShopSettingsFields on ShopSettings {
  paused
  pausedAt
  banner {
    ...ShopBannerFields
  }
  bannerLive
  updatedAt
  updatedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<SetShopPausedMutation, SetShopPausedMutationVariables>;
export const SetShopBannerDocument = new TypedDocumentString(`
    mutation SetShopBanner($input: ShopBannerInput) {
  setShopBanner(input: $input) {
    ...ShopSettingsFields
  }
}
    fragment ShopBannerFields on ShopBanner {
  text
  linkUrl
  tone
  version
  enabled
  startsAt
  endsAt
}
fragment ShopSettingsFields on ShopSettings {
  paused
  pausedAt
  banner {
    ...ShopBannerFields
  }
  bannerLive
  updatedAt
  updatedBy {
    id
    displayName
  }
}`) as unknown as TypedDocumentString<SetShopBannerMutation, SetShopBannerMutationVariables>;
export const StartCheckoutDocument = new TypedDocumentString(`
    mutation StartCheckout($itemId: String!, $recipient: RecipientInput, $idempotencyKey: String) {
  startCheckout(
    itemId: $itemId
    recipient: $recipient
    idempotencyKey: $idempotencyKey
  ) {
    order {
      ...OrderFields
    }
    transactionId
    checkoutUrl
    environment
    provider
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<StartCheckoutMutation, StartCheckoutMutationVariables>;
export const StartCartCheckoutDocument = new TypedDocumentString(`
    mutation StartCartCheckout($lines: [CartLineInput!]!, $idempotencyKey: String) {
  startCartCheckout(lines: $lines, idempotencyKey: $idempotencyKey) {
    order {
      ...OrderFields
    }
    transactionId
    checkoutUrl
    environment
    provider
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<StartCartCheckoutMutation, StartCartCheckoutMutationVariables>;
export const CartGiftCheckDocument = new TypedDocumentString(`
    query CartGiftCheck($lines: [CartLineInput!]!) {
  cartGiftCheck(lines: $lines) {
    itemId
    recipientId
    canReceive
    owned
    recipient {
      id
      displayName
      avatar
    }
  }
}
    `) as unknown as TypedDocumentString<CartGiftCheckQuery, CartGiftCheckQueryVariables>;
export const OrderDocument = new TypedDocumentString(`
    query Order($id: String!) {
  order(id: $id) {
    ...OrderFields
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<OrderQuery, OrderQueryVariables>;
export const MyOrdersDocument = new TypedDocumentString(`
    query MyOrders($page: Int, $perPage: Int) {
  myOrders(page: $page, perPage: $perPage) {
    total
    items {
      ...OrderFields
    }
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<MyOrdersQuery, MyOrdersQueryVariables>;
export const RedeemCodeDocument = new TypedDocumentString(`
    mutation RedeemCode($code: String!, $idempotencyKey: String) {
  redeemCode(code: $code, idempotencyKey: $idempotencyKey) {
    name
    badges {
      ...BadgeFields
    }
    paints {
      ...PaintFields
    }
    subscriptionDays
    subscriptionEndsAt
    checkout {
      transactionId
      checkoutUrl
      environment
      heldUntil
      renews
      provider
      plan
      freeUntil
      replaces
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}`) as unknown as TypedDocumentString<RedeemCodeMutation, RedeemCodeMutationVariables>;
export const CreateShopItemDocument = new TypedDocumentString(`
    mutation CreateShopItem($input: ShopItemInput!) {
  createShopItem(input: $input) {
    ...ShopItemFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}`) as unknown as TypedDocumentString<CreateShopItemMutation, CreateShopItemMutationVariables>;
export const UpdateShopItemDocument = new TypedDocumentString(`
    mutation UpdateShopItem($id: String!, $input: ShopItemInput!) {
  updateShopItem(id: $id, input: $input) {
    ...ShopItemFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}`) as unknown as TypedDocumentString<UpdateShopItemMutation, UpdateShopItemMutationVariables>;
export const DeleteShopItemDocument = new TypedDocumentString(`
    mutation DeleteShopItem($id: String!) {
  deleteShopItem(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteShopItemMutation, DeleteShopItemMutationVariables>;
export const ArrangeShopItemsDocument = new TypedDocumentString(`
    mutation ArrangeShopItems($ids: [String!]!) {
  arrangeShopItems(ids: $ids) {
    ...ShopItemFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment ShopItemFields on ShopItem {
  id
  name
  description
  priceCents
  currency
  polarProductId
  badges {
    ...BadgeFields
  }
  paints {
    ...PaintFields
  }
  subscriptionDays
  activeFrom
  activeTo
  stockLimit
  stockLeft
  visible
  sortOrder
  available
  owned
  deleted
}`) as unknown as TypedDocumentString<ArrangeShopItemsMutation, ArrangeShopItemsMutationVariables>;
export const AdminOrdersDocument = new TypedDocumentString(`
    query AdminOrders($status: OrderStatus, $accountId: String, $itemId: String, $page: Int, $perPage: Int) {
  orders(
    status: $status
    accountId: $accountId
    itemId: $itemId
    page: $page
    perPage: $perPage
  ) {
    total
    items {
      ...OrderFields
      provider
      providerTransactionId
      refundRejectedAt
    }
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<AdminOrdersQuery, AdminOrdersQueryVariables>;
export const RefundOrderDocument = new TypedDocumentString(`
    mutation RefundOrder($id: String!, $reason: String!) {
  refundOrder(id: $id, reason: $reason) {
    ...OrderFields
    provider
    providerTransactionId
    refundRejectedAt
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<RefundOrderMutation, RefundOrderMutationVariables>;
export const RefundOrderLineDocument = new TypedDocumentString(`
    mutation RefundOrderLine($orderId: String!, $lineId: String!, $reason: String!) {
  refundOrderLine(orderId: $orderId, lineId: $lineId, reason: $reason) {
    ...OrderFields
    provider
    providerTransactionId
    refundRejectedAt
  }
}
    fragment OrderFields on Order {
  id
  buyer {
    id
    displayName
    avatar
  }
  recipient {
    id
    displayName
    avatar
  }
  gift
  itemId
  itemName
  status
  amountCents
  currency
  paidTotalCents
  paidCurrency
  refundReason
  createdAt
  paidAt
  refundedAt
  failedAt
  cart
  soldOut
  lines {
    id
    itemId
    itemName
    amountCents
    status
    unfulfilledReason
    refundReason
    refundedAt
    gift
    recipient {
      id
      displayName
      avatar
    }
  }
}`) as unknown as TypedDocumentString<RefundOrderLineMutation, RefundOrderLineMutationVariables>;
export const CodeBatchesDocument = new TypedDocumentString(`
    query CodeBatches($page: Int, $perPage: Int) {
  codeBatches(page: $page, perPage: $perPage) {
    total
    items {
      ...CodeBatchFields
    }
  }
}
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}`) as unknown as TypedDocumentString<CodeBatchesQuery, CodeBatchesQueryVariables>;
export const CreateCodeBatchDocument = new TypedDocumentString(`
    mutation CreateCodeBatch($input: CodeBatchInput!) {
  createCodeBatch(input: $input) {
    batch {
      ...CodeBatchFields
    }
    codes
    revealable
  }
}
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}`) as unknown as TypedDocumentString<CreateCodeBatchMutation, CreateCodeBatchMutationVariables>;
export const DisableCodeBatchDocument = new TypedDocumentString(`
    mutation DisableCodeBatch($id: String!) {
  disableCodeBatch(id: $id) {
    ...CodeBatchFields
  }
}
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}`) as unknown as TypedDocumentString<DisableCodeBatchMutation, DisableCodeBatchMutationVariables>;
export const DeleteCodeBatchDocument = new TypedDocumentString(`
    mutation DeleteCodeBatch($id: String!) {
  deleteCodeBatch(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteCodeBatchMutation, DeleteCodeBatchMutationVariables>;
export const EnableCodeBatchDocument = new TypedDocumentString(`
    mutation EnableCodeBatch($id: String!) {
  enableCodeBatch(id: $id) {
    ...CodeBatchFields
  }
}
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}`) as unknown as TypedDocumentString<EnableCodeBatchMutation, EnableCodeBatchMutationVariables>;
export const CodeBatchDocument = new TypedDocumentString(`
    query CodeBatch($id: String!) {
  codeBatch(id: $id) {
    ...CodeBatchFields
  }
}
    fragment CodeBatchFields on CodeBatch {
  id
  name
  prefix
  itemId
  itemName
  badgeIds
  paintIds
  eventIds
  codeCount
  usesPerCode
  redemptions
  expiresAt
  disabledAt
  createdBy {
    id
    displayName
  }
  createdAt
  custom
  customCode
  codeLength
  maxUses
  perAccountLimit
  startsAt
  note
  subscriptionDays
  skipCheckout
  autoRenew
  pending
  disabledCodes
  status
}`) as unknown as TypedDocumentString<CodeBatchQuery, CodeBatchQueryVariables>;
export const RedeemCodesDocument = new TypedDocumentString(`
    query RedeemCodes($batchId: String!, $page: Int, $perPage: Int) {
  redeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {
    total
    items {
      id
      hint
      uses
      pending
      disabledAt
      createdAt
      revealable
    }
  }
}
    `) as unknown as TypedDocumentString<RedeemCodesQuery, RedeemCodesQueryVariables>;
export const RevealRedeemCodesDocument = new TypedDocumentString(`
    mutation RevealRedeemCodes($batchId: String!, $page: Int, $perPage: Int) {
  revealRedeemCodes(batchId: $batchId, page: $page, perPage: $perPage) {
    total
    items {
      id
      hint
      code
    }
  }
}
    `) as unknown as TypedDocumentString<RevealRedeemCodesMutation, RevealRedeemCodesMutationVariables>;
export const SetRedeemCodeDisabledDocument = new TypedDocumentString(`
    mutation SetRedeemCodeDisabled($id: String!, $disabled: Boolean!) {
  setRedeemCodeDisabled(id: $id, disabled: $disabled) {
    id
    hint
    uses
    pending
    disabledAt
    createdAt
    revealable
  }
}
    `) as unknown as TypedDocumentString<SetRedeemCodeDisabledMutation, SetRedeemCodeDisabledMutationVariables>;
export const CodeRedemptionsDocument = new TypedDocumentString(`
    query CodeRedemptions($batchId: String!, $page: Int, $perPage: Int) {
  codeRedemptions(batchId: $batchId, page: $page, perPage: $perPage) {
    total
    items {
      codeId
      codeHint
      account {
        id
        displayName
        avatar
      }
      status
      redeemedAt
      completedAt
      heldUntil
    }
  }
}
    `) as unknown as TypedDocumentString<CodeRedemptionsQuery, CodeRedemptionsQueryVariables>;
export const ShopCountsDocument = new TypedDocumentString(`
    query ShopCounts($items: Boolean!, $orders: Boolean!, $codes: Boolean!) {
  shopItems(all: true) @include(if: $items) {
    id
  }
  orders(page: 1, perPage: 1) @include(if: $orders) {
    total
  }
  codeBatches(page: 1, perPage: 1) @include(if: $codes) {
    total
  }
}
    `) as unknown as TypedDocumentString<ShopCountsQuery, ShopCountsQueryVariables>;
export const SubscriptionPortalDocument = new TypedDocumentString(`
    mutation SubscriptionPortal {
  subscriptionPortal
}
    `) as unknown as TypedDocumentString<SubscriptionPortalMutation, SubscriptionPortalMutationVariables>;
export const AccountSubscriptionBillingDocument = new TypedDocumentString(`
    query AccountSubscriptionBilling($accountId: String!) {
  accountSubscriptionBilling(accountId: $accountId) {
    ...SubscriptionFields
  }
}
    fragment SubscriptionFields on SubscriptionBilling {
  available
  state
  paidUntil
  renewsAt
  canManage
  trial
}`) as unknown as TypedDocumentString<AccountSubscriptionBillingQuery, AccountSubscriptionBillingQueryVariables>;
export const ActiveAnnouncementDocument = new TypedDocumentString(`
    query ActiveAnnouncement {
  activeAnnouncement {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<ActiveAnnouncementQuery, ActiveAnnouncementQueryVariables>;
export const ActivePopupsDocument = new TypedDocumentString(`
    query ActivePopups {
  activePopups {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<ActivePopupsQuery, ActivePopupsQueryVariables>;
export const AnnouncementsDocument = new TypedDocumentString(`
    query Announcements {
  announcements {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<AnnouncementsQuery, AnnouncementsQueryVariables>;
export const CreateAnnouncementDocument = new TypedDocumentString(`
    mutation CreateAnnouncement($input: AnnouncementInput!) {
  createAnnouncement(input: $input) {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<CreateAnnouncementMutation, CreateAnnouncementMutationVariables>;
export const UpdateAnnouncementDocument = new TypedDocumentString(`
    mutation UpdateAnnouncement($id: String!, $input: AnnouncementInput!) {
  updateAnnouncement(id: $id, input: $input) {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<UpdateAnnouncementMutation, UpdateAnnouncementMutationVariables>;
export const EndAnnouncementDocument = new TypedDocumentString(`
    mutation EndAnnouncement($id: String!) {
  endAnnouncement(id: $id) {
    ...AnnouncementFields
  }
}
    fragment AnnouncementFields on Announcement {
  id
  kind
  text
  linkUrl
  linkLabel
  badgeId
  types
  title
  details
  startsAt
  endsAt
  endedAt
  createdAt
  updatedAt
  live
  emote {
    id
    name
    host
    animated
    files {
      name
      width
      height
      isStatic
    }
  }
}`) as unknown as TypedDocumentString<EndAnnouncementMutation, EndAnnouncementMutationVariables>;
export const NotificationPrefsDocument = new TypedDocumentString(`
    query NotificationPrefs {
  myNotificationPrefs {
    kind
    notify
    toast
    required
  }
}
    `) as unknown as TypedDocumentString<NotificationPrefsQuery, NotificationPrefsQueryVariables>;
export const SetNotificationPrefsDocument = new TypedDocumentString(`
    mutation SetNotificationPrefs($prefs: [NotificationPrefInput!]!) {
  setNotificationPrefs(prefs: $prefs) {
    kind
    notify
    toast
    required
  }
}
    `) as unknown as TypedDocumentString<SetNotificationPrefsMutation, SetNotificationPrefsMutationVariables>;
export const SignInPlatformsDocument = new TypedDocumentString(`
    query SignInPlatforms {
  signInPlatforms
}
    `) as unknown as TypedDocumentString<SignInPlatformsQuery, SignInPlatformsQueryVariables>;
export const StaffMessagesDocument = new TypedDocumentString(`
    query StaffMessages($before: String, $accountId: String) {
  staffMessages(before: $before, accountId: $accountId) {
    ...SentMessageFields
  }
}
    fragment SentMessageFields on SentStaffMessage {
  id
  tone
  types
  title
  text
  showSender
  sentBy {
    id
    displayName
    avatar
  }
  createdAt
  withdrawnAt
  recipientCount
  seenCount
}`) as unknown as TypedDocumentString<StaffMessagesQuery, StaffMessagesQueryVariables>;
export const StaffMessageRecipientsDocument = new TypedDocumentString(`
    query StaffMessageRecipients($id: String!) {
  staffMessageRecipients(id: $id) {
    account {
      id
      displayName
      avatar
    }
    seenAt
  }
}
    `) as unknown as TypedDocumentString<StaffMessageRecipientsQuery, StaffMessageRecipientsQueryVariables>;
export const SendStaffMessageDocument = new TypedDocumentString(`
    mutation SendStaffMessage($input: StaffMessageInput!) {
  sendStaffMessage(input: $input) {
    ...SentMessageFields
  }
}
    fragment SentMessageFields on SentStaffMessage {
  id
  tone
  types
  title
  text
  showSender
  sentBy {
    id
    displayName
    avatar
  }
  createdAt
  withdrawnAt
  recipientCount
  seenCount
}`) as unknown as TypedDocumentString<SendStaffMessageMutation, SendStaffMessageMutationVariables>;
export const WithdrawStaffMessageDocument = new TypedDocumentString(`
    mutation WithdrawStaffMessage($id: String!) {
  withdrawStaffMessage(id: $id)
}
    `) as unknown as TypedDocumentString<WithdrawStaffMessageMutation, WithdrawStaffMessageMutationVariables>;
export const MyStaffMessagesDocument = new TypedDocumentString(`
    query MyStaffMessages {
  myStaffMessages {
    id
    tone
    title
    text
    senderName
    open
    createdAt
  }
}
    `) as unknown as TypedDocumentString<MyStaffMessagesQuery, MyStaffMessagesQueryVariables>;
export const CloseStaffMessageDocument = new TypedDocumentString(`
    mutation CloseStaffMessage($id: String!, $place: AnnouncementType!) {
  closeStaffMessage(id: $id, place: $place)
}
    `) as unknown as TypedDocumentString<CloseStaffMessageMutation, CloseStaffMessageMutationVariables>;
export const PublicRestrictionDocument = new TypedDocumentString(`
    query PublicRestriction($accountId: String!) {
  publicRestriction(accountId: $accountId) {
    wholeAccount
    temporary
  }
}
    `) as unknown as TypedDocumentString<PublicRestrictionQuery, PublicRestrictionQueryVariables>;
export const MyRestrictionsDocument = new TypedDocumentString(`
    query MyRestrictions {
  myRestrictions {
    kind
    endsAt
  }
}
    `) as unknown as TypedDocumentString<MyRestrictionsQuery, MyRestrictionsQueryVariables>;
export const StaffNotesDocument = new TypedDocumentString(`
    query StaffNotes($accountId: String!) {
  staffNotes(accountId: $accountId) {
    id
    authorId
    body
    createdAt
  }
}
    `) as unknown as TypedDocumentString<StaffNotesQuery, StaffNotesQueryVariables>;
export const AddStaffNoteDocument = new TypedDocumentString(`
    mutation AddStaffNote($accountId: String!, $body: String!) {
  addStaffNote(accountId: $accountId, body: $body) {
    id
    authorId
    body
    createdAt
  }
}
    `) as unknown as TypedDocumentString<AddStaffNoteMutation, AddStaffNoteMutationVariables>;
export const DeleteStaffNoteDocument = new TypedDocumentString(`
    mutation DeleteStaffNote($id: String!) {
  deleteStaffNote(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteStaffNoteMutation, DeleteStaffNoteMutationVariables>;
export const AccountSessionsDocument = new TypedDocumentString(`
    query AccountSessions($accountId: String!) {
  accountSessions(accountId: $accountId) {
    id
    kind
    device
    createdAt
    lastSeenAt
    expiresAt
  }
}
    `) as unknown as TypedDocumentString<AccountSessionsQuery, AccountSessionsQueryVariables>;
export const AccountSubscriptionPaymentsDocument = new TypedDocumentString(`
    query AccountSubscriptionPayments($accountId: String!) {
  accountSubscriptionPayments(accountId: $accountId) {
    ...SubscriptionPaymentFields
  }
}
    fragment SubscriptionPaymentFields on SubscriptionPayment {
  provider
  polarOrderId
  polarSubscriptionId
  amountCents
  currency
  billingReason
  granted
  status
  paidAt
  refundRequestedAt
  refundedAt
}`) as unknown as TypedDocumentString<AccountSubscriptionPaymentsQuery, AccountSubscriptionPaymentsQueryVariables>;
export const RefundSubscriptionPaymentDocument = new TypedDocumentString(`
    mutation RefundSubscriptionPayment($polarOrderId: String!, $reason: String!) {
  refundSubscriptionPayment(polarOrderId: $polarOrderId, reason: $reason) {
    ...SubscriptionPaymentFields
  }
}
    fragment SubscriptionPaymentFields on SubscriptionPayment {
  provider
  polarOrderId
  polarSubscriptionId
  amountCents
  currency
  billingReason
  granted
  status
  paidAt
  refundRequestedAt
  refundedAt
}`) as unknown as TypedDocumentString<RefundSubscriptionPaymentMutation, RefundSubscriptionPaymentMutationVariables>;
export const GrantSubscriptionDocument = new TypedDocumentString(`
    mutation GrantSubscription($accountId: String!, $days: Int!, $reason: String!) {
  grantSubscription(accountId: $accountId, days: $days, reason: $reason) {
    id
    plan
    state
    startsAt
    endsAt
    source
  }
}
    `) as unknown as TypedDocumentString<GrantSubscriptionMutation, GrantSubscriptionMutationVariables>;
export const AccountSubscriptionGiftsDocument = new TypedDocumentString(`
    query AccountSubscriptionGifts($accountId: String!) {
  accountSubscriptionGifts(accountId: $accountId) {
    ...StaffGiftFields
  }
}
    fragment StaffGiftFields on StaffGift {
  id
  provider
  kind
  anonymous
  status
  amountCents
  currency
  polarOrderId
  checkoutId
  createdAt
  paidAt
  refundRequestedAt
  refundedAt
  buyer {
    ...GiftPartyFields
  }
  recipient {
    ...GiftPartyFields
  }
}
fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}`) as unknown as TypedDocumentString<AccountSubscriptionGiftsQuery, AccountSubscriptionGiftsQueryVariables>;
export const RefundSubscriptionGiftDocument = new TypedDocumentString(`
    mutation RefundSubscriptionGift($giftId: String!, $reason: String!) {
  refundSubscriptionGift(giftId: $giftId, reason: $reason) {
    ...StaffGiftFields
  }
}
    fragment StaffGiftFields on StaffGift {
  id
  provider
  kind
  anonymous
  status
  amountCents
  currency
  polarOrderId
  checkoutId
  createdAt
  paidAt
  refundRequestedAt
  refundedAt
  buyer {
    ...GiftPartyFields
  }
  recipient {
    ...GiftPartyFields
  }
}
fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}`) as unknown as TypedDocumentString<RefundSubscriptionGiftMutation, RefundSubscriptionGiftMutationVariables>;
export const AccountSubscriptionsDocument = new TypedDocumentString(`
    query AccountSubscriptions($accountId: String!) {
  accountSubscriptions(accountId: $accountId) {
    id
    plan
    state
    startsAt
    endsAt
    source
  }
}
    `) as unknown as TypedDocumentString<AccountSubscriptionsQuery, AccountSubscriptionsQueryVariables>;
export const EntitlementGraphDocument = new TypedDocumentString(`
    query EntitlementGraph($accountId: String!) {
  entitlementGraph(accountId: $accountId) {
    ...GrantFields
  }
}
    fragment GrantFields on EntitlementGrant {
  kind
  itemId
  itemName
  accountId
  source
  reason
  grantedBy
  grantedAt
  orderId
  orderName
  orderStatus
  codeBatchId
  codeBatchName
  rewardId
  rewardMonths
  months
  revokedAt
  revokedBy
  revokeReason
  active
}`) as unknown as TypedDocumentString<EntitlementGraphQuery, EntitlementGraphQueryVariables>;
export const EntitlementHoldersDocument = new TypedDocumentString(`
    query EntitlementHolders($kind: GrantKind!, $id: String!) {
  entitlementHolders(kind: $kind, id: $id) {
    ...GrantFields
  }
}
    fragment GrantFields on EntitlementGrant {
  kind
  itemId
  itemName
  accountId
  source
  reason
  grantedBy
  grantedAt
  orderId
  orderName
  orderStatus
  codeBatchId
  codeBatchName
  rewardId
  rewardMonths
  months
  revokedAt
  revokedBy
  revokeReason
  active
}`) as unknown as TypedDocumentString<EntitlementHoldersQuery, EntitlementHoldersQueryVariables>;
export const StandingSettingsDocument = new TypedDocumentString(`
    query StandingSettings {
  standingSettings {
    threshold
    floor
    decayFloor
    deniedPenalty
    removedPenalty
    decayPoints
    decayDays
    step1Points
    step1UpTo
    step2Points
    step2UpTo
    step3Points
    seasonalMinPoints
    updatedAt
    updatedBy {
      id
      displayName
    }
  }
  standingSettingsDefaults {
    threshold
    floor
    decayFloor
    deniedPenalty
    removedPenalty
    decayPoints
    decayDays
    step1Points
    step1UpTo
    step2Points
    step2UpTo
    step3Points
    seasonalMinPoints
  }
}
    `) as unknown as TypedDocumentString<StandingSettingsQuery, StandingSettingsQueryVariables>;
export const StandingRulesDocument = new TypedDocumentString(`
    query StandingRules {
  standingSettings {
    threshold
    floor
    decayFloor
    deniedPenalty
    removedPenalty
    decayPoints
    decayDays
    step1Points
    step1UpTo
    step2Points
    step2UpTo
    step3Points
    seasonalMinPoints
  }
}
    `) as unknown as TypedDocumentString<StandingRulesQuery, StandingRulesQueryVariables>;
export const SetStandingSettingsDocument = new TypedDocumentString(`
    mutation SetStandingSettings($input: StandingSettingsInput!) {
  setStandingSettings(input: $input) {
    threshold
    floor
    decayFloor
    deniedPenalty
    removedPenalty
    decayPoints
    decayDays
    step1Points
    step1UpTo
    step2Points
    step2UpTo
    step3Points
    seasonalMinPoints
    updatedAt
    updatedBy {
      id
      displayName
    }
  }
}
    `) as unknown as TypedDocumentString<SetStandingSettingsMutation, SetStandingSettingsMutationVariables>;
export const SiteStatsDocument = new TypedDocumentString(`
    query SiteStats($days: Int) {
  siteStats(days: $days) {
    rangeDays
    from
    to
    updatedAt
    activeSince
    visitorsSince
    days {
      ...StatDayFields
    }
    previousDays {
      ...StatDayFields
    }
    topEmotes {
      channels
      sets
      emote {
        id
        name
        host
        animated
        files {
          name
          format
          scale
          width
          height
          size
          isStatic
        }
      }
    }
    mostAdded {
      channelsAdded
      channelsRemoved
      emote {
        id
        name
        host
        animated
        files {
          name
          format
          scale
          width
          height
          size
          isStatic
        }
      }
    }
  }
}
    fragment StatDayFields on StatDay {
  day
  accountsNew
  accountsTotal
  linksTwitch
  linksKick
  linksDiscord
  identitiesTwitch
  identitiesKick
  identitiesDiscord
  activeAccounts
  visitors
  emotesUploaded
  emotesImported
  emotesApproved
  emotesRejected
  emotesLive
  setAdds
  setRemoves
  slotsTotal
  channelAdds
  channelRemoves
  channelsNew
  channelsTotal
  setsNew
  setsTotal
  reportsNew
}`) as unknown as TypedDocumentString<SiteStatsQuery, SiteStatsQueryVariables>;
export const SiteMoneyStatsDocument = new TypedDocumentString(`
    query SiteMoneyStats($days: Int) {
  siteMoneyStats(days: $days) {
    rangeDays
    from
    to
    days {
      day
      orders
      subscriptionPayments
      subscribers
      subsNew
      subsRenewed
      subsEnded
      trialsStarted
      trialsConverted
      gifts
      revenue {
        currency
        cents
      }
    }
    previousDays {
      day
      orders
      subscriptionPayments
      subscribers
      subsNew
      subsRenewed
      subsEnded
      trialsStarted
      trialsConverted
      gifts
      revenue {
        currency
        cents
      }
    }
  }
}
    `) as unknown as TypedDocumentString<SiteMoneyStatsQuery, SiteMoneyStatsQueryVariables>;
export const SiteInsightsDocument = new TypedDocumentString(`
    query SiteInsights($days: Int) {
  siteInsights(days: $days) {
    rangeDays
    from
    to
    since
    returnsSince
    days {
      ...InsightDayFields
    }
    previousDays {
      ...InsightDayFields
    }
    zeroSearches {
      query
      count
    }
    badges {
      id
      name
      shown
      owned
    }
    paints {
      id
      name
      shown
      owned
    }
  }
}
    fragment InsightDayFields on InsightDay {
  day
  cohortSize
  cohortLinked
  cohortEmoted
  cohortBack7
  cohortBack30
  queuePending
  reviewMedianMinutes
  reviewP90Minutes
  uploadsFailed
  apiKeys
  apiKeysUsed
  appSignIns
  webhookDeliveries
  webhookFailures
  rateLimited
  wsPeak
  wsAverage
  requests
  serverErrors
  latencyP95Ms
  searches
  searchesEmpty
  channelsTwitch
  channelsKick
  activeChannelsTwitch
  activeChannelsKick
  channelsNewTwitch
  channelsNewKick
}`) as unknown as TypedDocumentString<SiteInsightsQuery, SiteInsightsQueryVariables>;
export const SubscriberRewardsDocument = new TypedDocumentString(`
    query SubscriberRewards {
  subscriberRewards {
    rewards {
      ...SubscriberRewardFields
    }
    subscribers
    waiting
    nextRunAt
    openRun {
      ...SubscriberRewardRunFields
    }
    runs {
      ...SubscriberRewardRunFields
    }
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}
fragment SubscriberRewardRunFields on SubscriberRewardRun {
  id
  trigger
  state
  rewardId
  requestedBy {
    id
    displayName
  }
  launched
  given
  accounts
  error
  createdAt
  startedAt
  finishedAt
}`) as unknown as TypedDocumentString<SubscriberRewardsQuery, SubscriberRewardsQueryVariables>;
export const SubscriberRewardPreviewDocument = new TypedDocumentString(`
    query SubscriberRewardPreview($minMonths: Int!, $items: [SubscriberRewardItemInput!]!) {
  subscriberRewardPreview(minMonths: $minMonths, items: $items) {
    accounts
    cosmetics
  }
}
    `) as unknown as TypedDocumentString<SubscriberRewardPreviewQuery, SubscriberRewardPreviewQueryVariables>;
export const MySubscriberProgressDocument = new TypedDocumentString(`
    query MySubscriberProgress {
  mySubscriberProgress {
    subscribed
    months
    steps
    nextStep
  }
}
    `) as unknown as TypedDocumentString<MySubscriberProgressQuery, MySubscriberProgressQueryVariables>;
export const CreateSubscriberRewardDocument = new TypedDocumentString(`
    mutation CreateSubscriberReward($input: SubscriberRewardInput!) {
  createSubscriberReward(input: $input) {
    ...SubscriberRewardFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}`) as unknown as TypedDocumentString<CreateSubscriberRewardMutation, CreateSubscriberRewardMutationVariables>;
export const UpdateSubscriberRewardDocument = new TypedDocumentString(`
    mutation UpdateSubscriberReward($id: String!, $input: SubscriberRewardInput!) {
  updateSubscriberReward(id: $id, input: $input) {
    ...SubscriberRewardFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}`) as unknown as TypedDocumentString<UpdateSubscriberRewardMutation, UpdateSubscriberRewardMutationVariables>;
export const DeleteSubscriberRewardDocument = new TypedDocumentString(`
    mutation DeleteSubscriberReward($id: String!) {
  deleteSubscriberReward(id: $id)
}
    `) as unknown as TypedDocumentString<DeleteSubscriberRewardMutation, DeleteSubscriberRewardMutationVariables>;
export const EndSubscriberRewardDocument = new TypedDocumentString(`
    mutation EndSubscriberReward($id: String!) {
  endSubscriberReward(id: $id) {
    ...SubscriberRewardFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}`) as unknown as TypedDocumentString<EndSubscriberRewardMutation, EndSubscriberRewardMutationVariables>;
export const SetSubscriberRewardItemHiddenDocument = new TypedDocumentString(`
    mutation SetSubscriberRewardItemHidden($rewardId: String!, $kind: CosmeticKind!, $cosmeticId: String!, $hidden: Boolean!) {
  setSubscriberRewardItemHidden(
    rewardId: $rewardId
    kind: $kind
    cosmeticId: $cosmeticId
    hidden: $hidden
  ) {
    ...SubscriberRewardFields
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment SubscriberRewardFields on SubscriberReward {
  id
  minMonths
  note
  state
  launchAt
  launchedAt
  endsAt
  holders
  waiting
  createdAt
  updatedAt
  items {
    kind
    id
    name
    hiddenInHub
    badge {
      ...BadgeFields
    }
    paint {
      ...PaintFields
    }
  }
}`) as unknown as TypedDocumentString<SetSubscriberRewardItemHiddenMutation, SetSubscriberRewardItemHiddenMutationVariables>;
export const PushSubscriberRewardDocument = new TypedDocumentString(`
    mutation PushSubscriberReward($id: String!) {
  pushSubscriberReward(id: $id) {
    ...SubscriberRewardRunFields
  }
}
    fragment SubscriberRewardRunFields on SubscriberRewardRun {
  id
  trigger
  state
  rewardId
  requestedBy {
    id
    displayName
  }
  launched
  given
  accounts
  error
  createdAt
  startedAt
  finishedAt
}`) as unknown as TypedDocumentString<PushSubscriberRewardMutation, PushSubscriberRewardMutationVariables>;
export const RunSubscriberRewardsDocument = new TypedDocumentString(`
    mutation RunSubscriberRewards {
  runSubscriberRewards {
    ...SubscriberRewardRunFields
  }
}
    fragment SubscriberRewardRunFields on SubscriberRewardRun {
  id
  trigger
  state
  rewardId
  requestedBy {
    id
    displayName
  }
  launched
  given
  accounts
  error
  createdAt
  startedAt
  finishedAt
}`) as unknown as TypedDocumentString<RunSubscriberRewardsMutation, RunSubscriberRewardsMutationVariables>;
export const MySubscriptionDocument = new TypedDocumentString(`
    query MySubscription {
  mySubscription {
    ...HubBillingFields
  }
}
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}`) as unknown as TypedDocumentString<MySubscriptionQuery, MySubscriptionQueryVariables>;
export const StartSubscriptionCheckoutDocument = new TypedDocumentString(`
    mutation StartSubscriptionCheckout($plan: SubscriptionPlan!) {
  startSubscriptionCheckout(plan: $plan) {
    transactionId
    checkoutUrl
    provider
    giftId
  }
}
    `) as unknown as TypedDocumentString<StartSubscriptionCheckoutMutation, StartSubscriptionCheckoutMutationVariables>;
export const MoveSubscriptionDocument = new TypedDocumentString(`
    mutation MoveSubscription {
  moveSubscription {
    transactionId
    checkoutUrl
    provider
    giftId
  }
}
    `) as unknown as TypedDocumentString<MoveSubscriptionMutation, MoveSubscriptionMutationVariables>;
export const CancelSubscriptionDocument = new TypedDocumentString(`
    mutation CancelSubscription {
  cancelSubscription {
    ...HubBillingFields
  }
}
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}`) as unknown as TypedDocumentString<CancelSubscriptionMutation, CancelSubscriptionMutationVariables>;
export const ResumeSubscriptionDocument = new TypedDocumentString(`
    mutation ResumeSubscription {
  resumeSubscription {
    ...HubBillingFields
  }
}
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}`) as unknown as TypedDocumentString<ResumeSubscriptionMutation, ResumeSubscriptionMutationVariables>;
export const ChangeSubscriptionPlanDocument = new TypedDocumentString(`
    mutation ChangeSubscriptionPlan($plan: SubscriptionPlan!) {
  changeSubscriptionPlan(plan: $plan) {
    ...HubBillingFields
  }
}
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}`) as unknown as TypedDocumentString<ChangeSubscriptionPlanMutation, ChangeSubscriptionPlanMutationVariables>;
export const KeepSubscriptionPlanDocument = new TypedDocumentString(`
    mutation KeepSubscriptionPlan {
  keepSubscriptionPlan {
    ...HubBillingFields
  }
}
    fragment HubBillingFields on SubscriptionBilling {
  available
  state
  plan
  nextPlan
  nextPlanAt
  paidUntil
  renewsAt
  chargeMovedFrom
  chargeMovingTo
  nextChargeCents
  nextChargeCurrency
  canManage
  canMove
  moved
  trial
  offers {
    plan
    priceCents
    currency
  }
  giftOffers {
    kind
    months
    days
    priceCents
    currency
  }
}`) as unknown as TypedDocumentString<KeepSubscriptionPlanMutation, KeepSubscriptionPlanMutationVariables>;
export const HubProgressDocument = new TypedDocumentString(`
    query HubProgress {
  mySubscriberProgress {
    subscribed
    months
    steps
    nextStep
    totalDays
    currentCosmetics {
      ...HubCosmeticFields
    }
    reachedStep
    reachedCosmetics {
      ...HubCosmeticFields
    }
    nextCosmetics {
      ...HubCosmeticFields
    }
    nextStepAt
    reachedPending
    nextRunAt
    changesInSeconds
  }
}
    fragment CosmeticImageFields on CosmeticImage {
  id
  kind
  host
  animated
  ready
  width
  height
  files {
    name
    width
    height
    isStatic
  }
}
fragment BadgeFields on Badge {
  id
  name
  tooltip
  requiresSubscription
  createdAt
  image {
    ...CosmeticImageFields
  }
}
fragment PaintFields on Paint {
  id
  name
  kind
  requiresSubscription
  createdAt
  angle
  repeat
  shape
  color
  stops {
    at
    color
  }
  shadows {
    x
    y
    radius
    color
  }
  image {
    ...CosmeticImageFields
  }
}
fragment HubCosmeticFields on SubscriberRewardItem {
  kind
  id
  name
  badge {
    ...BadgeFields
  }
  paint {
    ...PaintFields
  }
}`) as unknown as TypedDocumentString<HubProgressQuery, HubProgressQueryVariables>;
export const MyReceivedGiftsDocument = new TypedDocumentString(`
    query MyReceivedGifts($limit: Int) {
  myReceivedGifts(limit: $limit) {
    id
    kind
    anonymous
    startsAt
    endsAt
    state
    from {
      ...GiftPartyFields
    }
  }
}
    fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}`) as unknown as TypedDocumentString<MyReceivedGiftsQuery, MyReceivedGiftsQueryVariables>;
export const MySentGiftsDocument = new TypedDocumentString(`
    query MySentGifts($limit: Int) {
  mySentGifts(limit: $limit) {
    id
    kind
    anonymous
    status
    createdAt
    paidAt
    checkoutId
    recipient {
      ...GiftPartyFields
    }
  }
}
    fragment GiftPartyFields on GiftParty {
  id
  displayName
  login
  platform
  avatar
}`) as unknown as TypedDocumentString<MySentGiftsQuery, MySentGiftsQueryVariables>;
export const StartGiftCheckoutDocument = new TypedDocumentString(`
    mutation StartGiftCheckout($recipientId: String!, $kind: GiftKind!, $anonymous: Boolean!, $recipientPlatform: Platform, $recipientLogin: String) {
  startGiftCheckout(
    recipientId: $recipientId
    kind: $kind
    anonymous: $anonymous
    recipientPlatform: $recipientPlatform
    recipientLogin: $recipientLogin
  ) {
    transactionId
    checkoutUrl
    provider
    giftId
  }
}
    `) as unknown as TypedDocumentString<StartGiftCheckoutMutation, StartGiftCheckoutMutationVariables>;
export const ActivityTopActorsDocument = new TypedDocumentString(`
    query ActivityTopActors($accountId: String, $emoteId: String, $filter: ActivityFilter, $limit: Int) {
  activityTopActors(
    accountId: $accountId
    emoteId: $emoteId
    filter: $filter
    limit: $limit
  ) {
    ...PersonCountFields
  }
}
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}`) as unknown as TypedDocumentString<ActivityTopActorsQuery, ActivityTopActorsQueryVariables>;
export const AuditTopPeopleDocument = new TypedDocumentString(`
    query AuditTopPeople($by: AuditPersonRole, $targetKind: String, $targetId: String, $actorId: String, $action: String, $actions: [String!], $since: String, $until: String, $limit: Int) {
  auditTopPeople(
    by: $by
    targetKind: $targetKind
    targetId: $targetId
    actorId: $actorId
    action: $action
    actions: $actions
    since: $since
    until: $until
    limit: $limit
  ) {
    ...PersonCountFields
  }
}
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}`) as unknown as TypedDocumentString<AuditTopPeopleQuery, AuditTopPeopleQueryVariables>;
export const OrderTopBuyersDocument = new TypedDocumentString(`
    query OrderTopBuyers($status: OrderStatus, $itemId: String, $limit: Int) {
  orderTopBuyers(status: $status, itemId: $itemId, limit: $limit) {
    ...PersonCountFields
  }
}
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}`) as unknown as TypedDocumentString<OrderTopBuyersQuery, OrderTopBuyersQueryVariables>;
export const ReviewTopUploadersDocument = new TypedDocumentString(`
    query ReviewTopUploaders($filter: ReviewQueueFilter, $limit: Int) {
  reviewTopUploaders(filter: $filter, limit: $limit) {
    ...PersonCountFields
  }
}
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}`) as unknown as TypedDocumentString<ReviewTopUploadersQuery, ReviewTopUploadersQueryVariables>;
export const EntitlementTopHoldersDocument = new TypedDocumentString(`
    query EntitlementTopHolders($limit: Int) {
  entitlementTopHolders(limit: $limit) {
    ...PersonCountFields
  }
}
    fragment PersonCountFields on PersonCount {
  account {
    id
    displayName
    avatar
  }
  identities {
    platform
    login
    displayName
  }
  count
}`) as unknown as TypedDocumentString<EntitlementTopHoldersQuery, EntitlementTopHoldersQueryVariables>;