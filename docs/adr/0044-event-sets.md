# 0044: Earned event sets

- Status: accepted (owner decisions of 2026/11/30)
- Date: 2026/11/30
- Builds on: 0005 (live updates), 0010 (permissions), 0015 (cosmetics and entitlements), 0016 (redeem codes), 0017 (sets), 0035 (lookups), 0038 (personal set slots), 0039 (approvals)
- See also: 0045 (switchable global sets)

Everything here is additive (ADR 0008): a new set kind, new tables, one nullable column on each entitlement table, new types, fields and operations. Nothing existing changes shape.

## Context
7TV runs events where people earn emote sets and cosmetics. An earned set works like a personal set (its emotes show wherever the holder chats), but it is fixed: everyone who earned it gets the same set, and holders can't change it.

Before this, cyex.tv had the set kinds `channel`, `personal` (one per account, ADR 0038) and `global` (no owner). Chat clients read personal sets in batches (`POST /v1/personal-sets/lookup`, GraphQL `personalSets`), one `{ platform_user_id, set }` per chatter. Entitlements for badges and paints already had the unused source `event`.

## Decision

### What an event and an event set are
- **An event** is a staff campaign: title (1 to 64), slug (1 to 48 lowercase letters, digits and dashes; the page is `/events/<slug>`), description (up to 1.000), an optional banner (a cosmetic image: staff upload one or pick a picture already used by a badge or paint), an optional claim window (set to the minute; the admin form shows it in the viewer's time zone and stores UTC) with an optional role condition, and what it gives: **one event set** and optionally badges and paints. It is `draft` (staff only), `live` or `ended`. A published event never goes back to draft.
- **An event set** is a set of the new kind `event` with **no owner**. It is neither a personal set nor a global set: it shows only for the accounts that hold it. It is always listed.
- **Only staff edit it**, with the new permission `events.manage`, through the normal set mutations (`addSetEmote`, `updateSetEmote`, `removeSetEmote`, `updateSet` for name and capacity). Holders, editors and account editors can't (`forbidden`). It has no editors, can't be made private, and can't be deleted on its own (`set_protected`: delete the event). Every staff change is audited. Staff may edit a set people hold, which needs the separate permission `events.edit_held` as well; the admin editor warns with the holder count first.
- **Emotes must be approved for personal use** (ADR 0039), the same check as a personal set, in the same add step (`409 personal_use_not_approved`). Pending emotes never go in, nor private ones (`emote_private`).
- **Capacity**: default 20, staff pick 1 to 100 (it shows for every holder in chat).

### How users earn it
Every way writes one row in `event_set_holders` (`account`, `set`, `source`, a reference, `reason`, `granted_by`, `granted_at`), and gives the event's badges and paints in the same step as entitlements with source `event` and the event's ID (`badge_entitlements.event_id`, `paint_entitlements.event_id`):
- **Staff grant** to one account (`grantEventSet`, permission `events.grant`), with a reason.
- **List grant**: up to 1.000 Twitch or Kick logins or numeric IDs per call (`grantEventSetList`). One transaction; the answer lists who got it, who had it and who has no account; one audit row per new holder. Running it again is safe (everyone shows as `already`), so it needs no idempotency key.
- **Redeem codes**: a code batch can also give event sets (`CodeBatchInput.eventIds`, table `code_batch_events`); redeeming gives the set with source `code` and the batch as reference. `RedeemResult.events` names what was newly earned.
- **Claim** (`claimEvent`) while the event is live and inside its claim window (an event with neither end set has no claim). With a claim role, only accounts holding that role may claim (`claim_role_required`); this covers "subscribed during the event" since a subscriber is a role (ADR 0038): a running subscription counts as holding the role named "Subscriber" (ADR 0047). Without one, anyone signed in. Deleting the role closes the claim (`events.claim_needs_role` remembers the condition) until staff pick another role or drop the condition. Claims count against the redeem limit.
- An automatic grant on subscribing waits for a real subscription product.
- New holders get the notification `event_set.earned` and a live update; whoever staff take a set back from gets `event_set.revoked`, with the reason. Both can be turned off.
- **Taking back** (owner decision of 2026/11/30): staff take back the set alone (`revokeEventSet`, its own permission `events.revoke`), each of the event's badges and paints alone (the existing `revokeCosmetic`, `cosmetics.grant`), or everything the event gave one holder in one action (`revokeEventEverything`: the set needs `events.revoke`, and when the holder still has the event's cosmetics `cosmetics.grant` too). Only cosmetics given by this event (entitlements carrying its ID) go; the same badge held through a grant, purchase or code stays, and one also bought, redeemed or earned elsewhere is kept under that source (ADR 0016). Each part is audited (`event_set.revoked`, `cosmetic.revoked`) and the holder told. A set staff took back stays taken back: the holder row is kept with `revoked_at`, so a claim is refused and a code skips it, until staff grant it again. `eventHolders` lists per holder the event's `badgeIds` and `paintIds` they still hold. Sets are kept forever otherwise; ending an event doesn't take them back. An event can only be deleted while nobody holds its set (`event_has_holders`).

### Earned sets in chat (owner's change to the proposal)
- **All earned event sets are always active** for the holder, in addition to their personal set and the channel's sets. There is no shown limit, no on/off switch and no reordering.
- **Order for name conflicts**, per chatter: the personal set wins, then the event sets **newest earned first**; within those the first name wins. Against channel and global emotes the client applies today's personal-emote rule unchanged.
- A channel with **"allow personal emotes" off hides event sets too**: it is one promise about emotes that follow a person around.
- Event sets don't count against personal set slots and never touch the personal set.
- Events in draft don't show in chat, and empty sets aren't sent.

### The chat lookup (additive)
- `POST /v1/personal-sets/lookup` keeps `sets` exactly as before and gains:
  - `event_holders`: `[{ platform_user_id, set_ids }]`, each asked chatter that holds event sets, their IDs newest earned first;
  - `event_sets`: every set named in `event_holders`, **once**, as a full `EmoteSet` (with `version`).
- GraphQL `personalSets` is unchanged; the new query `chatterEmoteSets(platform, userIds)` answers `{ sets, eventHolders, eventSets }`.
- Chatters with event sets but no personal set appear in `event_holders` only.
- **Caching**: event sets are keyed by set ID and carry `version` (ADR 0035), so clients keep them and refresh with `POST /v1/sets/lookup` (ETag) or `GET /v1/sets/{id}?since=` on `set.*` events of the set's `set:` topic. The holder part is short-lived like the personal lookup.
- **Live updates**: granting, claiming, redeeming and revoking publish `personal.updated` on the holder's `user:` topics with `event_set_ids` (what they hold now); staff edits of an event set publish the usual `set.*` events on its `set:` topic.
- Old extension and deck builds keep working; they just don't show event emotes until they read the new fields.

### Reads
- `event(slug)` (public; by slug or ID; drafts only for staff) and `GET /v1/events/{slug}` (public, cached like a set): title, banner, description, window, role, emotes, badges and paints, `holderCount` (never names), `held` for the signed-in caller, `claimOpen`.
- `accountEventSets(accountId)` (public: the sets show in chat anyway), newest earned first.
- Staff: `events(state)` (newest first, at most 200), `eventHolders(eventId, search, page, perPage)`.
- The entitlement graph gains the kind `EVENT_SET` (`itemId` the set, `itemName` the event's title).

### Website
- Profile, Emote sets tab: earned event sets as cards with a **yellow** outline and name (`--yellow`, both themes) and the **sparkles** icon, after the pink personal set, opening the event page. Visitors see them too.
- Event page `/events/<slug>`: banner, title, description, window, emotes, badges and paints, holder count, and Claim or "You have this".
- Admin `/admin/events`: list (draft, live, ended, holder counts), create and edit (details, window, role, cosmetics, publish, end), the set editor in staff mode with the holder-count warning, Grant (one account, a pasted list, a link to make a code batch) and Holders (paged, searchable, revoke).

### Permissions and data
- Every staff ability is its own permission, toggled per role in the role editor (owner clarification): `events.manage` (make, change, publish, end, delete events; edit their sets while nobody holds them), `events.edit_held` (edit a set people hold; with `events.manage`), `events.grant` (grant, list grant, see holders), `events.revoke` (take a set back; also sees holders). All are in `permissions::ALL` and the website's permission catalog. The migration gives `events.manage` and `events.edit_held` to every role that allows `cosmetics.manage`, and `events.grant` and `events.revoke` to every role that allows `cosmetics.grant`.
- Migration `20270103000101_event_sets.sql`: `emote_sets.kind` gains `event`; the owner check becomes `(kind IN ('global', 'event')) = (owner_account_id IS NULL)`; event sets must be listed. Tables `events`, `event_cosmetics`, `event_set_holders`, `code_batch_events`; `event_id` on both entitlement tables.
- Audit: `event.created`, `event.updated`, `event.published`, `event.ended`, `event.deleted`, `event_set.granted`, `event_set.revoked`, `event_set.claimed` (the last three target the account).
- Errors: `bad_slug`, `slug_taken`, `bad_role`, `bad_events`, `bad_event_state`, `event_has_holders`, `claim_closed`, `claim_role_required`, `already_held`.

### Privacy and erase
- Erasing an account deletes its holder rows (the account row stays, so no cascade fires: `privacy::erase_account` does it). During the undo window the lookup already skips deleted accounts.
- Who holds an event set shows on that person's own profile and to staff; the event page shows a count only.
- `events.created_by` and `event_set_holders.granted_by` are kept: they record what staff did.

## Consequences
- One more set kind touches every place that read "no owner" as "global". `sets::delete` refuses event sets, `ensure_global` reads the active global set by ID (ADR 0045) rather than "the set without owner", `create_with` refuses both kinds, `edit_grant` routes event sets to `events.manage`, and `owned_ids` and the owner lists only ever match an owner. `event_sets_flow.rs` checks that an event set is never the global set and never in anyone's own lists.
- The chat answer grows by the event set IDs per chatter plus each distinct event set once; many chatters share the same few sets.
- The extension and the deck need a follow-up to merge `event_holders` / `event_sets` after each chatter's personal set.

## Amendment 2026/12/29: not to oneself

As with single cosmetics, nobody but the owner gives an event set to themselves. `grantEventSet` answers `own_account`; `grantEventSetList` leaves the caller's own account out and names it in `refused`.
