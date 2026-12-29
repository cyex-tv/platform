# 0014: Account editors

- Status: accepted
- Date: 2026/11/17

## Context
Streamers hand their emotes to a team: moderators who add and rename emotes, a manager who keeps the sets in order. Per-set editors (`set_editors`, Phase 2) cover one set at a time and can't touch channel settings. 7TV, which streamers know, lets a user add editors to their whole account and pick what each one may do (its help centre lists emote set, emote and user permissions, including managing editors and the profile). We want the same idea, written here from scratch (AGENTS.md: no code from 7TV).

## Decision
- An account (the **owner** of that account) can make other accounts **account editors**. A grant covers everything the account owns: all its sets (channel and personal) and all its channels. It is not passed on: the editors of an editor get nothing from it.
- Each grant holds one or more permission flags. Names are constants (`EditorPermission` in `crates/shared`), stored as text in `account_editors.permissions`, never free text:

  | Flag | Allows, on the owner's account |
  |---|---|
  | `emotes` | add, remove, rename (alias) and change zero-width on emotes in any of the owner's sets, the active channel sets included; see the owner's pending emotes in those sets; add the owner's own private emotes to the owner's sets (their own private emotes too, as for per-set editors; nobody else's) |
  | `sets` | create, rename and delete sets, change a set's capacity up to its default (raising above it still needs `sets.edit_any`); set a channel's active set and its settings (allow personal emotes) |
  | `editors` | add, change and remove account editors, and per-set editors on the owner's sets (that also needs `emotes`, since a set editor can change emotes) |
  | `profile` | pick the badge and paint the owner shows, and read what they own (ADR 0015); never grant |

- The owner always has every flag and is never in the table (`account_id <> editor_id`).
- **No escalation:** an editor with `editors` can only grant flags they hold, and can only change or remove editors whose current flags are all flags they hold. Nobody but the owner can grant on the owner's behalf more than they have; nobody can act on the owner.
- **Leaving:** an editor can always remove themselves.
- **Limits:** 20 editors per account, checked under a lock on the owner's account row. Adding, changing and removing editors is limited to 60 an hour per caller (in memory, like the other rate limits; `429 rate_limited`).
- **Blocked and deleted accounts:** a blocked or deleted account can't be added. Existing grants of a blocked editor, and grants on a blocked or deleted owner, are ignored by every check and every read until the block is lifted.
- **Checks:** each set or channel mutation names the flag it needs. A set change is allowed for the set's owner, a per-set editor (unchanged), an account editor with the flag, or a staff permission (unchanged). The check reads the database on every request, so a removed or reduced editor loses access at once.
- **Audit:** every grant, change and removal writes `audit_log` (`account.editor_added`, `account.editor_updated`, `account.editor_removed`, target the owner's account) with before and after. Every set or channel change made through an account grant is audited too, with `"via": "account_editor"`.
- **Events:** set changes made by editors publish the same outbox events as the owner's. Editor grants are private, so they publish nothing.
- **API (additive, ADR 0008):** queries `accountEditors(accountId)` (yours by default, or an account you edit with `editors`), `editorOf`, `editorSets`, `editorChannels`; mutations `addAccountEditor`, `updateAccountEditor`, `removeAccountEditor`; an optional `ownerId` on `CreateSetInput`. Existing fields keep their meaning; `mySets` and `myChannels` are unchanged.
- No invitation step: a grant applies at once, and the editor can leave. 7TV asks the editor to accept first; see the open questions.

## Consequences
- One place (`apps/api/src/editors.rs`) answers "may this caller act on this account with this flag"; the set and channel handlers name the flag.
- Each authorization check costs one more indexed lookup.
- The website needs an Editors page and has to label things the caller manages for someone else with their owner.
- Escalation, IDOR, blocked accounts and immediate loss of access are covered by tests against Postgres in CI (`apps/api/tests/sec_account_editors.rs`).

## Amendment (owner feedback, 2026/11/19)
- **Set scope:** a grant covers every set of the owner (`account_editors.all_sets`, the default; sets made later are included) or only the sets listed in `account_editor_sets` (at most 200, each one of the owner's; deleting a set takes it off every list). Every set check (`edit_grant`, `may_view`, `editorSets`, the editable count in set views, and the active set in `updateChannelSettings`) asks for the flag *and* the scope. An editor limited to some sets can't create or copy sets for the owner (they couldn't work on the new one).
- **No widening:** a manager limited to some sets only grants lists inside their own (never "every set"), and only changes or removes editors whose scope is inside theirs, as with flags.
- **New flags** (additive; stored names in brackets):

  | Flag | Allows |
  |---|---|
  | `channels` (`channels`) | change the owner's channels' active set and settings. `sets` keeps allowing this too, so existing grants mean what they meant, and granting `sets` needs `channels` as well |
  | `emote_upload`, `emote_manage`, `emote_transfer` | stored now; checked once uploading, managing and transferring for another account exist |
  | `billing_payment`, `billing_subscription` | stored now; checked once subscriptions and billing exist |

  Grants are listed as stored: a grant of `SETS` is listed as `["SETS"]`, not with `CHANNELS` added.
- **Limit:** 50 editors per account (was 20); over it is `409 too_many_editors` with a sentence saying to remove one.
- **API (additive):** `AccountEditor.allSets`/`setIds`, `EditedAccount.allSets`/`setIds`, `AddAccountEditorInput.setIds`, `updateAccountEditor(setIds:)` (empty: every set; left out: unchanged), and `AccountProfile.editors`: who edits an account, names only, for anyone (never their flags or sets). The audit rows of grants carry `all_sets` and `set_ids` before and after.
- **Website:** the Editors page finds people by name (`searchAccounts`, no platform picker), and adding or changing an editor opens one permissions dialog (grouped flags, "Everything", and a "Sets they can edit" list defaulting to all sets). A grant applies when saved. The set page no longer manages per-set editors; it links to the Editors page. Per-set editors keep working in the API.
- Tests: `apps/api/tests/sets_editors_flow.rs`.

## Amendment (owner feedback, 2026/11/19): the emote permissions are checked
The owner asked for the emote flags to work now (billing stays stored only). They replace "stored now; checked once …" in the table above.

| Flag | Allows, on the owner's account |
|---|---|
| `emote_upload` | upload an emote the owner owns: `POST /v1/emotes` with `owner_id`. `emotes.uploaded_by` names the editor (migration `20261207000080`), and the owner's public feed shows the upload "by" them once it is approved |
| `emote_manage` | see the owner's emotes in every state (`emote`, `accountEmotes`), and change their name, tags, flags and visibility (`updateEmote`, with the owner's resubmit rule) or delete them (`deleteEmote`) |
| `emote_transfer` | give one of the owner's emotes to another account (`transferEmote`), under the receiver rule below |

- **Every set:** the three count only on a grant covering every set (`has_emote_flag`). Emotes belong to the account, not to a set, so a grant narrowed to some sets is too narrow for them; the website says so on the Editors page and in the permissions dialog.
- **Restrictions:** an uploads hold (`restricted_at`, #87) on the editor or on the owner refuses all three, as it refuses the owner's own changes.
- **Upload limit:** an editor's upload counts against them (20 an hour, their own and everyone else's together) and against the owner (20 an hour received, from anyone).
- **Transfer, the receiver's consent:** the receiver must be the caller or an account where the caller holds `emote_upload` on every set. That account already lets the caller put emotes on it, so nobody can push an emote onto an account that never trusted them, and nobody gets an emote they couldn't have uploaded. The owner follows the same rule. There is no accept step: it was the larger feature (a pending transfer, a notification with Accept, expiry), and the rule above gives the same protection for the cases editors need (moving emotes between accounts they look after). Transfers are 60 an hour per caller; the emote keeps its state, visibility, tags and set memberships (a private emote stays in the sets it was in; from then on only its new owner can add it to more). Both owners get an `emote.transferred` notification unless they did it.
- **Audit:** `emote.uploaded`, `emote.updated`, `emote.deleted` and `emote.transferred`, actor the editor, `"via": "account_editor"` in `after`, subject the owner. An owner's own transfer is audited without `via`; staff edits keep `"via": "emotes.delete_any"` and no subject.
- **API (additive):** `owner_id` on the upload form, `transferEmote(id, toAccountId)`, `accountEmotes` also for the account itself and its managers; no field changed meaning.
- Tests: `apps/api/tests/editor_emotes_flow.rs`.

## Amendment (owner decision, 2026/11/19): the owner must accept an editor's transfer
This replaces "There is no accept step" in the amendment above.
- The owner's own `transferEmote` stays immediate, under the same receiver rule.
- An editor's `transferEmote` makes a pending request (`emote_transfer_requests`, migration `20261207000081`) and returns the emote unchanged. The owner is notified (`emote.transfer_requested`, answerable from the notification) and sees it on the emote's edit page; the emote moves only on `acceptEmoteTransfer`. The owner can `declineEmoteTransfer`, the editor can `cancelEmoteTransfer`, and a request expires after 7 days (marked `expired` the next time anything reads or answers requests). One open request per emote (`409 transfer_pending`).
- Accepting checks the rules as they stand then: the request is still open, the emote still belongs to the owner (else the request is closed as cancelled), the receiver is still the editor or an account where the editor holds `emote_upload` on every set, and nobody involved (owner, editor, receiver) is held or gone.
- When the emote moves any other way (the owner's own transfer, or another request accepted), open requests for it are cancelled.
- Every step is audited with the owner as subject: `emote.transfer_requested` (actor the editor, `"via": "account_editor"`), `emote.transfer_accepted` and `emote.transferred` (actor the owner; `requested_by` in `after`), `emote.transfer_declined`, `emote.transfer_cancelled`, `emote.transfer_expired` (no actor). The other side is notified at each step.
- API (additive): `emoteTransferRequests(emoteId)` (open requests on your emotes and the ones you made), `acceptEmoteTransfer`, `declineEmoteTransfer`, `cancelEmoteTransfer`; `EmoteTransferRequest`, `TransferRequestState`. Accepting, declining and cancelling share the 60-an-hour transfer limit.

## Amendment (security review, 2026/11/20)
- Accepting a transfer request also checks that the editor who asked still holds `emote_transfer` on every set of the owner (their grant can have been narrowed or removed since). If not, the request is closed as cancelled (`emote.transfer_cancelled` with `"reason": "editor_permission"`) and the owner gets `409 not_pending`.
- `acceptEmoteTransfer`, `declineEmoteTransfer` and `cancelEmoteTransfer` answer `not_found` to anyone but the owner and the editor who asked, whatever state the request is in, so request IDs can't be probed. The two parties keep the `forbidden` answers for the step that isn't theirs.
- Accepting takes its locks in the order `transferEmote` does (the emote, then its requests), so an accept and the owner's own transfer of the same emote at once can't deadlock.
- Staff with `editors.manage_any` act only on accounts below them and never on the owners' (ADR 0010, amendment 2026/11/20).

## Amendment (owner decision, 2026/11/22): nobody can ask for someone else's emote
The owner: "users shouldnt be able to request another user to transfer ownership of an emote". This replaces the `emote_transfer` row of the emote-permissions amendment and the whole "owner must accept an editor's transfer" amendment above.
- **Only the owner gives an emote away.** `transferEmote` by anyone else, account editors included, is `forbidden` ("Only an emote's owner can give it away. Nobody can ask for someone else's emote to be transferred."); an emote the caller can't see still answers `not_found`. No request is made and nobody is notified. The owner's own transfer is unchanged (immediate, the receiver rule, holds, audit, the receiver's `emote.transferred`). There is no staff transfer today, so nothing changes for staff; one would be its own decision.
- **`emote_transfer` is retired.** It is no longer a grantable flag (`EditorPermission::ALL`, the website's permission picker), a stored one grants nothing and isn't listed (`EditorPermission::parse` drops it), and asking for it alone is `400 retired_permission`; sent with other flags it's dropped, so older clients keep working. Migration `20261214000001_retire_editor_transfer.sql` (data only, additive) takes it off grants that hold another flag; a grant holding only it keeps its row and grants nothing (removing an editor stays the owner's call). The GraphQL value `EMOTE_TRANSFER` stays, marked deprecated, so documents that name it still validate.
- **Open requests are withdrawn.** At start-up the API (`transfers::withdraw_open`) closes every pending request as `cancelled`, audited as `emote.transfer_cancelled` with no actor and `"reason": "retired"`, and notifies both the owner and the editor who asked (`emote.transfer_cancelled`, `"reason": "retired"`, `role` `owner` or `editor`). A second run finds nothing; two instances starting at once each close their own rows.
- **Retired mutations:** `acceptEmoteTransfer` always answers `forbidden` (the same for every ID, so nothing can be probed). `declineEmoteTransfer` and `cancelEmoteTransfer` keep their checks and now answer `not_pending` for old requests; `emoteTransferRequests` is empty. All four stay in the schema, deprecated (ADR 0008: no breaking changes). The table `emote_transfer_requests` stays for the history.
- **Website:** no Transfer box in the permissions picker, no Hand-over section for anyone but the owner on the emote's edit page, no Accept, Decline or Cancel request anywhere. Old `emote.transfer_requested` notifications read as what happened ("… asked to give … Transfer requests are gone: only you can give your emotes away."), with no buttons; Settings → Notifications no longer lists the request and declined kinds (nothing sends them).
- Tests: `apps/api/tests/editor_emotes_flow.rs` (editors refused, retired flag, owner transfer, withdrawal), `editors.rs` unit tests, `lib/tool/no-editor-transfer.ui.test.ts`, `lib/tool/editors.test.ts`, `lib/account/account.test.ts`, `lib/account/prefs.test.ts`.

## Amendment (owner decision, 2026/11/22): managing sets is not bound to channel settings
The owner: "creating and managing emote sets shouldnt be bound to channel settings for editor perms". This replaces "`sets` keeps allowing this too, so existing grants mean what they meant, and granting `sets` needs `channels` as well" in the 2026/11/19 amendment.

| Flag | Allows, on the owner's account |
|---|---|
| `sets` | create, rename and delete sets, change their capacity (up to the owner's `set_capacity_max` role limit, ADR 0017), and pick a channel's active set (`updateChannelSettings` with `activeSetId`) |
| `channels` | the channels' other settings (`allowPersonalEmotes`), and still picking the active set, as it always could |

- `sets` no longer brings `channels`: holding `sets` doesn't count as holding `channels` in any check, and granting `sets` needs only `sets` (an editor with `sets` and `editors` hands out `sets`, not `channels`). The no-escalation and scope rules are unchanged.
- `updateChannelSettings` by an account editor: `activeSetId` needs `sets` or `channels` (and a grant covering the set, as before); `allowPersonalEmotes` needs `channels`; either alone is enough for a change that names only its own part.
- **Migration** `20261215004101_editor_sets_without_channels.sql` (data only, additive): every grant holding `sets` without `channels` gets `channels` written down, so nobody loses what they could do. Grants of `channels` alone keep picking the active set. Running it twice changes nothing.
- **Website:** the permissions dialog ticks the two independently (no "comes with managing sets" lock), in two columns of one-line rows with the explanation as a tooltip, and a "Sets they can edit" dropdown that floats over the dialog, stays open while ticking several sets, and closes on Confirm, Esc or a click outside.
- Tests: `apps/api/tests/sets_capacity_flow.rs` (`managing_sets_and_channel_settings_are_separate_permissions`, the migration), `sets_editors_flow.rs`, `sec_account_editors.rs`, `editors.rs` unit tests, `lib/tool/editors.test.ts`, `lib/tool/editor-dialog.ui.test.ts`.

## Amendment (owner request, 2026/12/17): the billing permissions are checked
Subscriptions run through Polar (ADR 0049), so the billing flags now count. They replace "stored now; checked once subscriptions and billing exist" in the 2026/11/19 table. Every billing call takes the owner's account (`mySubscription(accountId:)`, the mutations `ownerId:`; additive), and answers `forbidden` without the flag:

| Call, on the owner's account | Needs |
|---|---|
| `mySubscription` (read where it stands) | `billing_subscription` or `billing_payment` |
| `cancelSubscription`, `resumeSubscription`, `changeSubscriptionPlan`, `keepSubscriptionPlan` | `billing_subscription` |
| `startSubscriptionCheckout` | both: Polar's checkout saves the card given as the account's payment method |
| `subscriptionPortal` (Polar's customer portal) | both: the portal changes the card and cancels or switches the subscription alike, and Polar has no portal limited to one of them |

So `billing_payment` alone only reads the subscription; it opens the portal together with `billing_subscription`. cyex.tv keeps no payment method of its own and gains no payment-method screen (that would mean building on Polar's customer API beside its portal). Each editor action is audited as `subscription.editor_action` on the owner's account (`what`: `checkout`, `cancel`, `resume`, `plan_change`, `plan_kept`, `portal`); the owner's own calls are not. Tests: `apps/api/tests/shop_flow.rs` (`polar_subscription_follows_the_editors_billing_flags`).

## Amendment (owner decision, 2026/12/22): set schedules and channel settings are separate
The owner: managing schedules and channel settings each get their own editor permission, and activating a different (for example seasonal) set by hand comes with managing sets.

| Flag | Allows, on the owner's channels |
|---|---|
| `sets` | as before, and picking the active set by hand, a scheduled or seasonal one too (`updateChannelSettings` with `activeSetId`) |
| `channels` | the channels' other settings (`allowPersonalEmotes`, `modifiers`, webhooks); still picks the active set, as it always could, so nobody loses it |
| `schedules` (new, GraphQL `SCHEDULES`) | create, change and remove set schedules (`addSetSchedule`, `removeSetSchedule`, ADR 0065); the editor's grant must still cover the scheduled set |

- Reading a channel's schedules (`channelSetSchedules`) needs `schedules`, `sets` or `channels`: whoever picks the set by hand sees what a schedule will do to it. Changing them needs `schedules` alone.
- `schedules` stands alone: `channels` doesn't bring it, and the no-escalation and scope rules are unchanged (an editor with `editors` grants it only when holding it). A grant of `schedules` lists the owner's sets (`editorSets`), as `channels` does.
- **Migration** `20270227000201_schedules_editor_permission.sql` (additive): the flag check allows `schedules` (up to 11 names), and every grant holding `channels` or `sets` (both could change schedules until now) gets `schedules` written down. Running it twice changes nothing.
- **Website:** the permissions dialog lists "Set schedules" under Channels beside "Channel settings"; `channelAccess` in `lib/tool/editors.ts` says what a holder may do on a channel (pick, settings, schedules), for the dashboard's Schedules and Channel settings buttons. The dev mock gives its `CHANNELS` editors `SCHEDULES` too.
- Tests: `apps/api/tests/sets_editors_flow.rs` (`schedules_need_their_own_permission`), `editors.rs` and `set_schedules` unit tests, `lib/tool/editors.test.ts`, `lib/tool/editor-dialog.ui.test.ts`.

## Amendment (2026/12/28): what ends with an editor's place, and who gives one
- **What rested on the place ends with it.** Removing an editor, or taking permissions or sets from one, also ends, in the same transaction, what only that place allowed: the editors they added to the owner's sets go; without `sets` and `channels`, a set of theirs comes off the owner's channels, and so does one of a third account that nobody left there manages (neither the owner nor another editor who may pick the active set), so the channel shows no set, and a set schedule doesn't go back to it; without `channels`, webhooks whose URL they set on the owner's channels turn off (ADR 0034). A place that only grows ends nothing. The owner is told what ended (`ended` in the notification) and each part is audited. The rule for sets is the SQL function `shown_set_ends`; migration `20270322000108_what_past_editors_left.sql` ends the same once for places that were taken away before.
- **Places are given on the website only.** Adding an editor, or giving one more permissions or sets, takes the website's own session (`website_only` with an app, console or staff-made token): a token ends, a place stays. Taking away works with any of them. `addSetEditor` follows the same rule.
- **The owner always hears of it.** `editor.added`, `editor.changed` and `editor.removed` can't be switched off, and the owner gets them for every change except their own on the website.
- **Editors of one set** (`addSetEditor`): at most 50 per set (`too_many_editors`), within the 60 changes an hour. Staff with `sets.edit_any` add none, since the place would outlive their permission; they can still remove one.
- Tests: `apps/api/tests/sec_account_editors.rs`, `console_token_flow.rs`, `global_perms_flow.rs`.

## Amendment (2026/12/29): the login that was shown, and an erased editor
- `addAccountEditor` with an ID and also a platform and login gives the place only while that login still belongs to that account; otherwise `not_found`, and the person is picked again. The website sends all three. An ID alone works as before.
- An editor whose account is erased (ADR 0019) loses the place with everything that rests on it, as when they are removed: per-set grants, their sets on the owner's channels and the webhooks they made there. The audit rows have no actor. The owner is told when a channel shows no set any more or a webhook is off.
- The limits on these writes count a person's apps and tokens together, apart from the person's own use of the website.
