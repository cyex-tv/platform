//! The stable error codes of the HTTP and GraphQL API, in one place (ADR 0008).
//!
//! Every error answer is `{ "error": "<code>", "message": "<text>" }`, and GraphQL errors carry
//! the same code in `extensions.code`. Clients match on the code; the message is for people.
//! A code is never renamed or reused for another meaning, and new ones are only added.
//!
//! This list is the contract: the OpenAPI document (`components.schemas.ErrorCode`) and the
//! developer docs table are made from it, and `apps/api/tests/error_codes.rs` fails when the
//! source uses a code that is missing here. Adding a code means adding a row here.

/// One error code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErrorCode {
    /// What clients match on.
    pub code: &'static str,
    /// The area it belongs to, for grouping in the docs.
    pub group: &'static str,
    /// What it says.
    pub meaning: &'static str,
    /// When the API answers with it.
    pub when: &'static str,
}

const fn e(
    group: &'static str,
    code: &'static str,
    meaning: &'static str,
    when: &'static str,
) -> ErrorCode {
    ErrorCode {
        code,
        group,
        meaning,
        when,
    }
}

/// The groups, in the order the docs show them.
pub const GROUPS: [&str; 14] = [
    "General",
    "Auth",
    "Emotes",
    "Sets",
    "Editors",
    "Transfers",
    "Cosmetics",
    "Shop",
    "Codes",
    "Admin",
    "Site",
    "Reports",
    "Developers",
    "GraphQL",
];

/// Every code the API can answer with.
pub const ERROR_CODES: &[ErrorCode] = &[
    e(
        "General",
        "internal",
        "Something went wrong on our end.",
        "Unexpected server or database failure. Safe to try again later; report it if it persists.",
    ),
    e(
        "General",
        "unavailable",
        "The service or a dependency isn't available right now.",
        "Platform sign-in isn't configured, uploads or storage are unavailable, or the database can't be reached (503).",
    ),
    e(
        "General",
        "busy",
        "Too many uploads are being processed right now.",
        "The upload timed out waiting for a free processing slot (503, with Retry-After). Nothing was stored; try uploading again.",
    ),
    e(
        "General",
        "not_implemented",
        "This endpoint isn't implemented yet.",
        "Calling a route that returns 501.",
    ),
    e(
        "General",
        "not_found",
        "Resource not found, or you don't have access to it.",
        "Reading or modifying a resource that doesn't exist. Private resources return the same error to avoid leaking existence.",
    ),
    e(
        "General",
        "forbidden",
        "Your roles don't allow this action.",
        "The signed-in account lacks the permission for the action (403).",
    ),
    e(
        "General",
        "signed_out",
        "You must sign in first.",
        "A call that needs an account came without a valid session or token (401).",
    ),
    e(
        "General",
        "insufficient_scope",
        "This app token doesn't have permission for this action.",
        "A token made for an app (not the website) calls something the app scope does not cover.",
    ),
    e(
        "General",
        "website_only",
        "Use cyex.tv for this.",
        "Calling account deletion or other website-only actions with an app or console token.",
    ),
    e(
        "General",
        "restricted",
        "The account is restricted.",
        "A restricted account tries an action its restrictions block, like uploading or deleting itself.",
    ),
    e(
        "General",
        "own_account",
        "You can't do this to your own account.",
        "Attempting to change restrictions on your own account or perform a self-targeted action that isn't allowed.",
    ),
    e(
        "General",
        "owner_protected",
        "The owner's account is protected.",
        "Attempting to restrict, block, or delete an owner account.",
    ),
    e(
        "General",
        "owner_only",
        "Only an owner can do this.",
        "Granting staff permissions to the User role, or performing other owner-only actions.",
    ),
    e(
        "General",
        "bad_request",
        "Couldn't read the request.",
        "A `GET /v1/gql` whose `variables` or `extensions` parameter isn't valid JSON (400).",
    ),
    e(
        "General",
        "rate_limited",
        "Too many requests.",
        "Rate limit or per-account limit exceeded. Wait for the seconds specified in the Retry-After header before retrying.",
    ),
    e(
        "General",
        "locked_out",
        "Too many invalid codes; temporarily locked out.",
        "Multiple invalid code attempts in a row. Check the Retry-After header for the wait duration.",
    ),
    e(
        "General",
        "too_many",
        "Too many items in a single request.",
        "A batch call (look up users, emotes, channels or sets, mark notifications, and so on) goes \n         over its cap, usually 100 (25 for sets).",
    ),
    e(
        "General",
        "too_many_fields",
        "The GraphQL query exceeds the complexity limit.",
        "A single query aliases or repeats fields past the cost limit. Split it into smaller queries.",
    ),
    e(
        "General",
        "bad_origin",
        "Requests with the session cookie must come from cyex.tv.",
        "A cookie-signed POST from another origin (403).",
    ),
    e(
        "General",
        "bad_idempotency_key",
        "The Idempotency-Key must be a UUID.",
        "A write sends the header in another format.",
    ),
    e(
        "General",
        "idempotency_key_reused",
        "The idempotency key was used for a different request.",
        "Reusing the same key with a different request body or operation.",
    ),
    e(
        "General",
        "idempotency_in_progress",
        "The original request with this key is still in progress.",
        "A retry with the same key arrives before the first finished (409). Try again shortly.",
    ),
    e(
        "General",
        "bad_form",
        "The upload form is malformed.",
        "A multipart upload misses its file, repeats a field or sends a field that is too long.",
    ),
    e(
        "General",
        "bad_name",
        "A name is empty, too long or has characters that are not allowed.",
        "An emote, set, role, badge, paint, or tag name violates length or character rules.",
    ),
    e(
        "General",
        "bad_text",
        "Text is outside the allowed length.",
        "An announcement or similar text is empty or too long.",
    ),
    e(
        "General",
        "bad_description",
        "A description is too long.",
        "Descriptions can be up to 500 characters.",
    ),
    e(
        "General",
        "bad_reason",
        "A reason is empty or too long.",
        "Reports and takedowns require a reason of 1 to 500 characters; review rejections and denials take an optional one of up to 500.",
    ),
    e(
        "General",
        "bad_country",
        "A country filter isn't a two-letter country code.",
        "Use an ISO 3166-1 alpha-2 code such as DE, in any case.",
    ),
    e(
        "General",
        "bad_note",
        "A note is empty or too long.",
        "Staff notes must be 1 to 2.000 characters.",
    ),
    e(
        "General",
        "bad_time",
        "A time is not in the expected format.",
        "A time field is not an RFC 3339 time like 2026-11-17T00:00:00Z.",
    ),
    e(
        "General",
        "bad_scope",
        "Conflicting scope arguments.",
        "Passing both or neither of accountId and emoteId to an activity query.",
    ),
    e(
        "General",
        "bad_search",
        "Search query is too long.",
        "Search queries can be up to 100 characters.",
    ),
    e(
        "General",
        "bad_cursor",
        "A paging cursor is not one this list gave out.",
        "`after` was cut, edited or made up, comes from another list, or the list's filters or \
         order changed since. Start again from the first page.",
    ),
    e(
        "General",
        "bad_batch",
        "Batch size is out of range.",
        "A moderation batch has fewer than 1 or more than 100 items.",
    ),
    e(
        "General",
        "bad_kind",
        "Invalid kind value.",
        "A cosmetics upload or list names a kind other than badge or paint.",
    ),
    e(
        "General",
        "unknown_kind",
        "Unknown notification kind.",
        "Passing an unknown notification kind in notification preferences.",
    ),
    e(
        "Auth",
        "unknown_platform",
        "Platform must be twitch or kick.",
        "Specifying an unsupported platform for sign-in or linking.",
    ),
    e(
        "Auth",
        "bad_return_to",
        "return_to must be a cyex.tv URL.",
        "Starting sign-in with a return URL outside cyex.tv.",
    ),
    e(
        "Auth",
        "bad_state",
        "The sign-in session expired or was already used.",
        "The OAuth state is missing, invalid, or already used. Start sign-in again.",
    ),
    e(
        "Auth",
        "declined",
        "Sign-in was canceled on the platform.",
        "The user declined authorization on Twitch or Kick.",
    ),
    e(
        "Auth",
        "platform_error",
        "Unexpected response from the platform.",
        "Twitch or Kick failed during sign-in (502). Try again.",
    ),
    e(
        "Auth",
        "identity_taken",
        "That platform account is linked to another cyex.tv account.",
        "Linking a Twitch or Kick account that's already linked to another cyex.tv account.",
    ),
    e(
        "Auth",
        "platform_already_linked",
        "This platform is already linked to your account.",
        "Linking a platform that's already connected to your account.",
    ),
    e(
        "Auth",
        "last_identity",
        "You can't remove your last linked account.",
        "Unlinking the only connected platform on an account.",
    ),
    e(
        "Auth",
        "account_deleted",
        "This account has been deleted.",
        "Signing in to an account whose deletion grace period has ended.",
    ),
    e(
        "Auth",
        "account_blocked",
        "This account is blocked.",
        "Signing in or acting as a blocked account.",
    ),
    e(
        "Auth",
        "unknown_client",
        "Unrecognized request source.",
        "Redeeming codes without a known source, or starting app sign-in from an unregistered client.",
    ),
    e(
        "Auth",
        "confirm_mismatch",
        "Confirmation doesn't match.",
        "Deleting an account without entering one of your own linked logins.",
    ),
    e(
        "Auth",
        "nothing_to_restore",
        "There's no deleted account to restore.",
        "restoreAccount without an account in its undo window.",
    ),
    e(
        "Emotes",
        "bad_visibility",
        "That visibility isn't allowed.",
        "Making a set private, or unlisting an emote without the emotes.flags permission.",
    ),
    e(
        "Emotes",
        "keep_unlisted_not_allowed",
        "Only accounts with instant approval can keep an upload unlisted.",
        "Uploading with keep_unlisted when the owner doesn't have instant approval (ADR 0041).",
    ),
    e(
        "Emotes",
        "listing_not_requestable",
        "This emote's public listing can't be asked for.",
        "requestEmoteListing on an emote that wasn't kept unlisted, or was decided since.",
    ),
    e(
        "Emotes",
        "nsfw_not_allowed",
        "NSFW emotes are not allowed on cyex.tv.",
        "Requesting an NSFW flag on upload; NSFW emotes aren't supported.",
    ),
    e(
        "Emotes",
        "bad_tag",
        "A tag is not valid.",
        "Tags must be 1 to 32 characters using letters, digits, -, or _.",
    ),
    e(
        "Emotes",
        "too_many_tags",
        "Too many tags.",
        "More than 10 tags on an emote.",
    ),
    e(
        "Emotes",
        "too_many_pending",
        "You've reached the limit for emotes pending review.",
        "Uploading after reaching the pending review limit (409). See uploadQuota.",
    ),
    e(
        "Emotes",
        "unsupported_format",
        "Unsupported image format.",
        "Uploading a format other than PNG, APNG, GIF, WebP, or JPEG (415).",
    ),
    e(
        "Emotes",
        "invalid_image",
        "The file isn't a valid image.",
        "The file is corrupted or couldn't be decoded (422).",
    ),
    e(
        "Emotes",
        "too_large",
        "The file or image exceeds size limits.",
        "An emote exceeds the fixed limits (8 MB, 1.000 px per side, or 1.000 frames), or a badge or paint exceeds its limits (413).",
    ),
    e(
        "Emotes",
        "blocked",
        "This image can't be uploaded.",
        "The image matches one that was permanently taken down (422).",
    ),
    e(
        "Emotes",
        "bad_sha256",
        "A sha256 is not 64 hex digits.",
        "A review call names an image by a malformed hash.",
    ),
    e(
        "Emotes",
        "emote_unavailable",
        "This emote can't be used.",
        "Adding an emote that is blocked, deleted, or taken down.",
    ),
    e(
        "Emotes",
        "emote_private",
        "Only the owner of a private emote can add it to sets.",
        "Adding a private emote to someone else's set.",
    ),
    e(
        "Emotes",
        "not_approved",
        "This emote isn't approved yet.",
        "Until approved, an emote can only be added to its owner's channel sets.",
    ),
    e(
        "Emotes",
        "import_no_account",
        "No account at that provider for your linked accounts.",
        "Previewing or starting an import from 7TV, BTTV or FFZ when none of the Twitch or Kick accounts you signed in with has an account there (404, ADR 0043).",
    ),
    e(
        "Emotes",
        "import_not_linked",
        "The provider needs a platform you haven't linked.",
        "Previewing or starting an import from BTTV or FFZ without a linked Twitch account (409, ADR 0043).",
    ),
    e(
        "Emotes",
        "import_unavailable",
        "The provider can't be reached right now.",
        "Previewing or starting an import while 7TV, BTTV or FFZ doesn't answer. Try again after Retry-After (503, ADR 0043).",
    ),
    e(
        "Emotes",
        "import_running",
        "An import of yours is still running.",
        "Starting an import while another one of yours runs (409, ADR 0043).",
    ),
    e(
        "Emotes",
        "personal_use_not_approved",
        "This emote isn't approved for personal use.",
        "Adding an emote to a personal set before its personal use is approved, or after it was denied (409, ADR 0039).",
    ),
    e(
        "Emotes",
        "bad_approvals",
        "A review submission includes no decision, or a denial has no reason.",
        "reviewApprovals without publicListing or personalUse, or with a DENY and no reason (ADR 0039).",
    ),
    e(
        "Emotes",
        "personal_too_wide",
        "Personal emotes can't be wider than 3:1.",
        "reviewApprovals approving personal use of an emote wider than 3:1 (422, ADR 0043). In a batch the emote is in `failed`; with the listing decided in the same call, the listing goes through and personal use is denied with this reason instead.",
    ),
    e(
        "Emotes",
        "already_taken_down",
        "This emote has already been taken down.",
        "Taking down an emote that was already taken down.",
    ),
    e(
        "Emotes",
        "not_pending",
        "This action only applies to pending items.",
        "Requeueing a non-pending emote, or responding to a non-pending transfer.",
    ),
    e(
        "Emotes",
        "bad_emote",
        "That emote doesn't exist.",
        "A site setting or list names an emote ID that does not exist.",
    ),
    e(
        "Emotes",
        "too_many_reasons",
        "Too many preset reasons.",
        "A review reason list has more than 12.",
    ),
    e(
        "Emotes",
        "bad_logins",
        "Login list size is out of range.",
        "Provide 1 to 100 logins at a time.",
    ),
    e(
        "Sets",
        "set_full",
        "The set is full.",
        "Adding an emote to a set with no remaining slots (409).",
    ),
    e(
        "Sets",
        "capacity_too_low",
        "The set already contains more emotes than that.",
        "Lowering a set's capacity below its current emote count.",
    ),
    e(
        "Sets",
        "capacity_over_limit",
        "Requested capacity exceeds your limit.",
        "Setting capacity above your limit (1.000 by default).",
    ),
    e(
        "Sets",
        "bad_capacity",
        "Capacity isn't a valid number.",
        "Capacity must be a whole number from 1 to 1.000.000.",
    ),
    e(
        "Sets",
        "name_taken",
        "That name is already in use.",
        "Duplicate emote name within a set, or duplicate badge or paint name.",
    ),
    e(
        "Sets",
        "already_in_set",
        "The emote is already in the set.",
        "Adding an emote that's already in the set.",
    ),
    e(
        "Sets",
        "set_in_use",
        "A channel shows this set, or it is the active or a scheduled global set.",
        "Deleting a channel's active set, or the active or a scheduled global set (ADR 0045). Switch to another set first.",
    ),
    e(
        "Sets",
        "bad_slug",
        "That event address isn't valid.",
        "An event's slug isn't 1 to 48 lowercase letters, digits and dashes (ADR 0044).",
    ),
    e(
        "Sets",
        "slug_taken",
        "Another event uses that address.",
        "Making or renaming an event with a slug another event has (409, ADR 0044).",
    ),
    e(
        "Sets",
        "bad_role",
        "That role doesn't exist.",
        "An event's claim role names no role (ADR 0044).",
    ),
    e(
        "Sets",
        "bad_events",
        "One of the events doesn't exist.",
        "A code batch names an unknown event (ADR 0044).",
    ),
    e(
        "Sets",
        "bad_event_state",
        "The event can't go to that state.",
        "Setting a published event back to draft (409, ADR 0044).",
    ),
    e(
        "Sets",
        "event_has_holders",
        "People hold this event's set.",
        "Deleting an event someone holds; end it instead (409, ADR 0044).",
    ),
    e(
        "Sets",
        "claim_closed",
        "The event can't be claimed now.",
        "Claiming outside the event's claim window, or an event that isn't live (409, ADR 0044).",
    ),
    e(
        "Sets",
        "claim_role_required",
        "Claiming this event needs a role.",
        "Claiming an event with a role condition without that role (403, ADR 0044).",
    ),
    e(
        "Sets",
        "already_held",
        "You hold this event set already.",
        "Claiming an event set you hold (409, ADR 0044).",
    ),
    e(
        "Sets",
        "set_protected",
        "This set can't be deleted.",
        "Deleting an account's default set or its personal set (remove its emotes instead), or an event set (delete its event).",
    ),
    e(
        "Sets",
        "invalid_set_kind",
        "Sets of this kind can't be created or edited this way.",
        "Editing a global or personal set through an unsupported operation.",
    ),
    e(
        "Sets",
        "invalid_active_set",
        "The active set isn't one you may pick for this channel.",
        "Setting a channel's active set to a set that isn't a channel set, or to a set of an account whose sets you don't manage.",
    ),
    e(
        "Sets",
        "personal_set_exists",
        "You already have a personal set.",
        "Creating a second personal set.",
    ),
    e(
        "Sets",
        "bad_channel",
        "Invalid channel identifier.",
        "Provide either the channel ID or login (up to 64 characters).",
    ),
    e(
        "Sets",
        "bad_set",
        "Invalid set selection.",
        "Editor permissions reference sets that don't belong to the account.",
    ),
    e(
        "Sets",
        "limit_reached",
        "A personal list limit is reached.",
        "Hidden lists are full.",
    ),
    e(
        "Editors",
        "already_editor",
        "That account is already an editor.",
        "Adding an account that's already an editor. Update their permissions instead.",
    ),
    e(
        "Editors",
        "already_owner",
        "The owner already has edit access.",
        "Adding the set's owner as an editor.",
    ),
    e(
        "Editors",
        "too_many_editors",
        "Editor limit reached for this account.",
        "Exceeding the limit of 50 editors per account.",
    ),
    e(
        "Editors",
        "too_many_sets",
        "Too many sets selected.",
        "Restricting an editor to more than 200 specific sets.",
    ),
    e(
        "Editors",
        "no_permissions",
        "No permissions selected.",
        "Editors require at least one permission. To revoke all permissions, remove the editor.",
    ),
    e(
        "Editors",
        "retired_permission",
        "That permission is no longer available for editors.",
        "Granting the retired transfer permission to an editor.",
    ),
    e(
        "Editors",
        "bad_editor",
        "Invalid editor identifier.",
        "Provide the editor's account ID, or a platform and login.",
    ),
    e(
        "Emotes",
        "merge_into_self",
        "An emote can't be merged into itself.",
        "mergeEmote or emoteMergePreview where the target is the source, or was merged into it (400, ADR 0040).",
    ),
    e(
        "Emotes",
        "merge_target_unavailable",
        "This emote can't be the merge target because it is deleted, pending review, rejected, or taken down.",
        "mergeEmote or emoteMergePreview into an emote that isn't approved (409, ADR 0040).",
    ),
    e(
        "Emotes",
        "already_merged",
        "This emote has already been merged into another emote.",
        "mergeEmote or emoteMergePreview on an emote that was merged (409, ADR 0040); its ID answers the target. Also restoreEmote on a merged emote, which can't be restored.",
    ),
    e(
        "Emotes",
        "not_deleted",
        "This emote isn't deleted, so there is nothing to restore.",
        "restoreEmote on a live emote (409).",
    ),
    e(
        "Emotes",
        "restore_window_passed",
        "This emote was deleted more than 7 days ago and can no longer be restored.",
        "restoreEmote more than 7 days after the emote was deleted (409).",
    ),
    e(
        "Transfers",
        "transfer_staff_only",
        "Only staff with emotes.transfer can transfer emote ownership.",
        "transferEmote without the emotes.transfer permission, the emote's owner included (403, ADR 0039).",
    ),
    e(
        "Transfers",
        "transfer_requests_retired",
        "Transfer requests have been retired; ownership can't be requested.",
        "acceptEmoteTransfer, declineEmoteTransfer or cancelEmoteTransfer (410, ADR 0039).",
    ),
    e(
        "Transfers",
        "same_owner",
        "That account already owns this emote.",
        "Transferring an emote to its current owner.",
    ),
    e(
        "Transfers",
        "expired",
        "The request has expired.",
        "Accepting a transfer request after it has expired.",
    ),
    e(
        "Transfers",
        "recipient_not_found",
        "No account found with that login.",
        "Transferring an emote or sending a gift to an unknown login.",
    ),
    e(
        "Cosmetics",
        "bad_color",
        "A color is not valid.",
        "Use #RRGGBB or #RRGGBBAA.",
    ),
    e(
        "Cosmetics",
        "bad_angle",
        "Invalid angle.",
        "Gradient angles must be between 0 and 360 degrees.",
    ),
    e(
        "Cosmetics",
        "bad_stops",
        "Invalid gradient stops.",
        "Gradients must have 2 to 10 stops.",
    ),
    e(
        "Cosmetics",
        "bad_shadows",
        "Too many shadows.",
        "A paint can have up to 4 shadows.",
    ),
    e(
        "Cosmetics",
        "bad_tooltip",
        "Invalid tooltip.",
        "Tooltips must be 1 to 64 characters.",
    ),
    e(
        "Cosmetics",
        "bad_image",
        "Image isn't compatible with this paint type.",
        "Only image paints accept an image.",
    ),
    e(
        "Cosmetics",
        "direct_upload_off",
        "Direct uploads aren't enabled on this server.",
        "Requesting a direct upload URL when storage has no public upload endpoint (501). Upload to POST /v1/cosmetics/images instead.",
    ),
    e(
        "Cosmetics",
        "too_many_uploads",
        "Open direct upload limit reached.",
        "Requesting another direct upload URL while at the maximum number of open uploads (409, with details).",
    ),
    e(
        "Cosmetics",
        "upload_missing",
        "Nothing has been uploaded to this direct upload yet.",
        "Finalizing before the PUT request to the upload URL completes (409). Upload the file, then finalize again.",
    ),
    e(
        "Cosmetics",
        "upload_expired",
        "The direct upload has expired.",
        "Finalizing an expired upload (410). Request a new upload URL.",
    ),
    e(
        "Cosmetics",
        "size_mismatch",
        "Uploaded file size doesn't match the declared size.",
        "Finalizing an upload whose stored size doesn't match the declared size (422). The upload is discarded.",
    ),
    e(
        "Cosmetics",
        "already_finalized",
        "This direct upload has already been finalized.",
        "Finalizing the same upload twice (409). The picture from the first finalize stands.",
    ),
    e(
        "Cosmetics",
        "bad_dimensions",
        "Invalid picture dimensions.",
        "A badge or paint picture outside the allowed dimensions or aspect ratio, or an emote wider than 4:1 or taller than 1:3 (422).",
    ),
    e(
        "Cosmetics",
        "image_not_ready",
        "This picture is still processing.",
        "Using a picture before processing finishes. Try again shortly.",
    ),
    e(
        "Cosmetics",
        "original_missing",
        "The original file for this picture is missing from storage.",
        "Reprocessing a picture whose original file is missing. Upload it again.",
    ),
    e(
        "Cosmetics",
        "not_owned",
        "You don't own that cosmetic.",
        "Selecting a badge or paint the account doesn't own.",
    ),
    e(
        "Cosmetics",
        "bad_badge",
        "That badge doesn't exist.",
        "A site setting names an unknown badge ID.",
    ),
    e(
        "Cosmetics",
        "bad_cosmetics",
        "A badge or paint does not exist.",
        "A grant or a shop item names an unknown cosmetic.",
    ),
    e(
        "Shop",
        "checkout_unavailable",
        "Purchases aren't available.",
        "Checkout is disabled or not configured (503).",
    ),
    e(
        "Shop",
        "checkout_failed",
        "Couldn't start checkout.",
        "The payment provider couldn't start checkout. Nothing was charged (503).",
    ),
    e(
        "Shop",
        "checkout_busy",
        "A checkout for this is starting already.",
        "A second checkout for the same item at the same moment.",
    ),
    e(
        "Shop",
        "payment_provider_error",
        "Unexpected response from the payment provider.",
        "Paddle returned an error or unexpected response (502).",
    ),
    e(
        "Shop",
        "bad_payload",
        "Invalid payment webhook payload.",
        "The webhook payload couldn't be parsed.",
    ),
    e(
        "Shop",
        "bad_item",
        "No shop item found with that ID.",
        "Checkout or code redemption references an unknown item.",
    ),
    e(
        "Shop",
        "item_unavailable",
        "This item isn't available for purchase.",
        "Purchasing an item that isn't currently available.",
    ),
    e(
        "Shop",
        "sold_out",
        "The item is sold out.",
        "Purchasing an item with no remaining stock.",
    ),
    e(
        "Shop",
        "already_owned",
        "You already own everything in this item or code.",
        "Purchasing or redeeming cosmetics you already own.",
    ),
    e(
        "Shop",
        "bad_price",
        "Invalid price.",
        "Price must be between 0 and 100.000 cents.",
    ),
    e(
        "Shop",
        "bad_price_id",
        "Invalid Paddle price ID.",
        "Paddle price IDs must be lowercase, like pri_01h...",
    ),
    e(
        "Shop",
        "bad_polar_product_id",
        "Invalid Polar product ID.",
        "Polar product IDs are lowercase UUIDs, like 3f2b8e1c-5a47-4d0e-9c1b-7a6d2e4f8b90.",
    ),
    e(
        "Shop",
        "subscription_unavailable",
        "Subscribing isn't available.",
        "The subscription product or Polar isn't set up (503).",
    ),
    e(
        "Shop",
        "plan_unavailable",
        "That plan isn't available.",
        "Starting a subscription checkout for a plan whose Polar product isn't set up (503).",
    ),
    e(
        "Shop",
        "checkout_open",
        "You have a checkout for the other plan open.",
        "Starting a subscription checkout while one for the other plan can still be paid (409). Finish that one, or wait until it runs out.",
    ),
    e(
        "Shop",
        "gift_unavailable",
        "Gifting isn't available.",
        "Starting a gift checkout while Polar or that gift's product isn't set up (503).",
    ),
    e(
        "Shop",
        "self_gift",
        "You can't gift yourself.",
        "Starting a gift checkout for your own account (400).",
    ),
    e(
        "Shop",
        "gift_limit_reached",
        "They have as much subscription time queued as a gift can add.",
        "A gift would take the recipient's queued subscription time past ten years from now (409).",
    ),
    e(
        "Shop",
        "too_many_open_gifts",
        "You have too many gift checkouts open.",
        "Starting a fourth gift checkout while three of yours can still be paid (409).",
    ),
    e(
        "Shop",
        "no_gift",
        "There is no paid gift to refund.",
        "Refunding a gift that doesn't exist or was never paid (404).",
    ),
    e(
        "Shop",
        "no_subscription",
        "There is no subscription to change.",
        "Cancelling, resuming or opening the portal without a live subscription (404).",
    ),
    e(
        "Shop",
        "bad_currency",
        "Invalid currency.",
        "Currency must be a 3-letter code, such as EUR.",
    ),
    e(
        "Shop",
        "bad_stock",
        "Invalid stock limit.",
        "Stock must be 1 to 1.000.000, or empty for unlimited.",
    ),
    e(
        "Shop",
        "order_not_ready",
        "This order isn't paid yet.",
        "Adjusting an order before payment (503). Try again later.",
    ),
    e(
        "Shop",
        "not_refundable",
        "Only paid orders can be refunded.",
        "Refunding an unpaid order.",
    ),
    e(
        "Shop",
        "already_refunded",
        "This payment has already been refunded.",
        "Refunding an order that has already been refunded.",
    ),
    e(
        "Shop",
        "refund_in_progress",
        "A refund of this order is under way.",
        "A second refund while one is pending.",
    ),
    e(
        "Shop",
        "refund_failed",
        "The payment provider rejected the refund.",
        "Paddle rejected the refund. Nothing was changed (502).",
    ),
    e(
        "Shop",
        "refund_unavailable",
        "Refunds aren't available right now.",
        "Paddle is unreachable or disabled (503).",
    ),
    e(
        "Codes",
        "bad_code",
        "That code isn't valid.",
        "A redeem code is unknown or wrongly typed.",
    ),
    e(
        "Codes",
        "already_redeemed",
        "You've already redeemed that code.",
        "Redeeming the same code twice.",
    ),
    e(
        "Codes",
        "code_disabled",
        "That code has been disabled.",
        "Redeeming a disabled code.",
    ),
    e(
        "Codes",
        "code_expired",
        "That code has expired.",
        "Redeeming a code after its expiration date.",
    ),
    e(
        "Codes",
        "code_used_up",
        "That code has reached its redemption limit.",
        "Redeeming a code with no remaining uses.",
    ),
    e(
        "Codes",
        "bad_count",
        "Number of codes is out of range.",
        "A batch has 1 to 1000 codes.",
    ),
    e(
        "Codes",
        "bad_prefix",
        "Invalid prefix.",
        "Prefixes must be 1 to 12 letters or digits.",
    ),
    e(
        "Codes",
        "bad_uses",
        "Number of uses is out of range.",
        "A code can be used 1 to 1000000 times.",
    ),
    e(
        "Codes",
        "code_not_started",
        "That code doesn't work yet.",
        "Redeeming a code before its batch's start (`startsAt`).",
    ),
    e(
        "Codes",
        "code_limit_reached",
        "You've redeemed as many codes of this kind as you can.",
        "Redeeming more codes of one batch than its per-account limit allows.",
    ),
    e(
        "Codes",
        "already_subscribed",
        "You already have a subscription.",
        "Redeeming a checkout code that gives subscription days while a subscription runs, or starting a subscription checkout while one renews or is past due (409).",
    ),
    e(
        "Codes",
        "code_taken",
        "That code exists already.",
        "Making a custom code that is already in use (as typed, or the same once normalized).",
    ),
    e(
        "Codes",
        "bad_custom_code",
        "Invalid custom code.",
        "A custom code must be 4 to 32 letters, digits or dashes, and needs a count of 1.",
    ),
    e(
        "Codes",
        "bad_length",
        "Code length is out of range.",
        "Generated codes have 8 to 32 random characters.",
    ),
    e(
        "Codes",
        "bad_max_uses",
        "Total uses are out of range.",
        "A batch's total uses are 1 to 1000000.",
    ),
    e(
        "Codes",
        "bad_account_limit",
        "Per-account limit is out of range.",
        "One account may redeem 1 to 1000 codes of a batch.",
    ),
    e(
        "Codes",
        "bad_days",
        "Subscription days are out of range.",
        "A code gives 1 to 3650 days of subscription.",
    ),
    e(
        "Codes",
        "bad_window",
        "Invalid validity window.",
        "The start is more than a minute in the past, or the expiry isn't after the start.",
    ),
    e(
        "Codes",
        "bad_checkout",
        "Checkout codes need a Paddle price.",
        "`requiresCheckout` without a valid `checkoutPriceId` (`pri_…`).",
    ),
    e(
        "Cosmetics",
        "subscription_required",
        "Only subscribers can show that cosmetic.",
        "Picking a subscriber-only badge or paint without a running subscription (403). You keep owning it.",
    ),
    e(
        "Cosmetics",
        "bad_months",
        "Invalid number of months.",
        "A subscriber reward's `minMonths` is above 1200.",
    ),
    e(
        "Cosmetics",
        "months_taken",
        "There is a subscriber reward for that many months already.",
        "Creating or moving a reward to a month step another reward has (409). Add the cosmetics to that one.",
    ),
    e(
        "Cosmetics",
        "cosmetic_in_reward",
        "That cosmetic is in another subscriber reward.",
        "A badge or paint can be in one reward only (409).",
    ),
    e(
        "Sets",
        "bad_goal",
        "Invalid gift goal.",
        "Gifts needed outside 1 to 1000, or a window that doesn't end after it starts (400).",
    ),
    e(
        "Sets",
        "goal_taken",
        "The event has a gift goal for that many gifts already.",
        "Creating or moving a gift goal to a number another goal of the event has (409).",
    ),
    e(
        "Sets",
        "cosmetic_in_goal",
        "That cosmetic is in another gift goal.",
        "A badge or paint can be in one gift goal only (409).",
    ),
    e(
        "Cosmetics",
        "reward_launched",
        "That subscriber reward is launched already.",
        "Putting a launched reward back to draft or to a launch time (409). It has given cosmetics.",
    ),
    e(
        "Cosmetics",
        "reward_run_busy",
        "A subscriber reward run is queued or running.",
        "\"Run now\" or \"Push now\" while a run hasn't finished (409). Try again when it has.",
    ),
    e(
        "Admin",
        "bad_permissions",
        "Conflicting permissions in the list.",
        "A role allows and denies the same permission.",
    ),
    e(
        "Admin",
        "unknown_permission",
        "That permission doesn't exist.",
        "A role names an unknown permission.",
    ),
    e(
        "Admin",
        "role_name_taken",
        "A role with that name exists.",
        "Creating or renaming a role to a name that's already taken.",
    ),
    e(
        "Admin",
        "built_in_role",
        "A built-in role cannot change this way.",
        "Editing locked fields on the built-in User role.",
    ),
    e(
        "Admin",
        "implicit_role",
        "This built-in role can't be assigned manually.",
        "Assigning or removing a built-in role (such as User or the owner role).",
    ),
    e(
        "Admin",
        "avif_backfill_running",
        "The AVIF backfill is already queued or running.",
        "Starting the AVIF backfill while an earlier one is still working through its batches (409).",
    ),
    e(
        "Admin",
        "bad_position",
        "Invalid role position.",
        "Moving a role to an out-of-range position.",
    ),
    e(
        "Admin",
        "bad_limit",
        "A limit value is not valid.",
        "Role limits must be 1 to 1.000.000 (up to each file limit's ceiling) with no duplicates. Emote limits are global and can't be overridden per role.",
    ),
    e(
        "Admin",
        "unknown_limit",
        "Unknown limit key.",
        "A role limit key does not exist or is not per role.",
    ),
    e(
        "Site",
        "bad_label",
        "A link label is too long.",
        "Link labels can be up to 40 characters.",
    ),
    e(
        "Site",
        "bad_link",
        "A link is not valid.",
        "Links start with https:// or are a path on cyex.tv, like /shop.",
    ),
    e(
        "Site",
        "ended",
        "The announcement has ended.",
        "Editing an ended announcement. Create a new one instead.",
    ),
    e(
        "Site",
        "required_kind",
        "This notification kind is required.",
        "Disabling a required notification kind.",
    ),
    e(
        "Reports",
        "already_reported",
        "You've already reported this emote.",
        "Filing a second report on the same emote.",
    ),
    e(
        "Reports",
        "not_open",
        "This report has already been resolved.",
        "Resolving an already-resolved report.",
    ),
    e(
        "Reports",
        "tickets_blocked",
        "You can't file reports.",
        "The account is restricted from filing reports.",
    ),
    e(
        "Developers",
        "api_key_invalid",
        "Invalid API key.",
        "A request sends `Authorization: Bearer cyex_live_...` with a key that was revoked, never existed, or whose account is deleted or blocked (401).",
    ),
    e(
        "Developers",
        "api_key_read_only",
        "API keys read public data only.",
        "A request with an API key tries a mutation, an upload, sign-in or anything else that is not a public read (403).",
    ),
    e(
        "Developers",
        "too_many_api_keys",
        "API key limit reached.",
        "Creating an API key past the limit of 10 per account. Revoke one first.",
    ),
    e(
        "Developers",
        "bad_webhook_url",
        "Invalid webhook URL.",
        "The URL isn't HTTPS, includes a username or password, is too long, or points to a private, local, or reserved address.",
    ),
    e(
        "Developers",
        "bad_webhook_events",
        "Invalid webhook event types.",
        "No event types specified, or an event type webhooks can't subscribe to.",
    ),
    e(
        "Developers",
        "too_many_webhooks",
        "Webhook limit reached for this channel.",
        "Adding a webhook past the limit of 5 per channel. Delete one first.",
    ),
    e(
        "GraphQL",
        "invalid_topic",
        "Unknown subscription topic.",
        "A subscription topic is malformed.",
    ),
    e(
        "GraphQL",
        "too_many_topics",
        "Too many topics.",
        "A subscription lists more than 500 topics.",
    ),
    e(
        "GraphQL",
        "too_many_subscriptions",
        "Too many subscriptions on a single connection.",
        "Exceeding the limit of 8 subscriptions per WebSocket connection.",
    ),
    e(
        "GraphQL",
        "subscriptions_only",
        "WebSocket connections only support subscriptions.",
        "A query or mutation sent over /v1/gql/ws. Use POST /v1/gql.",
    ),
    e(
        "GraphQL",
        "post_required",
        "Only GraphQL queries are allowed over GET.",
        "A mutation or subscription sent with GET /v1/gql (405, `Allow: POST`). Send it with          POST.",
    ),
    e(
        "GraphQL",
        "persisted_query_not_found",
        "Persisted query hash not found.",
        "`extensions.persistedQuery` without the query text, for a hash this server hasn't          stored (the message is `PersistedQueryNotFound`). Send the text with the hash once.",
    ),
    e(
        "GraphQL",
        "persisted_query_mismatch",
        "Hash doesn't match the query's SHA-256.",
        "`extensions.persistedQuery.sha256Hash` differs from the SHA-256 of the query text sent          with it.",
    ),
    e(
        "GraphQL",
        "bad_persisted_query",
        "The persisted query extension is malformed.",
        "`extensions.persistedQuery` needs `version: 1` and a `sha256Hash` of 64 lowercase hex          digits.",
    ),
];

/// Whether `code` is a listed error code.
pub fn is_known(code: &str) -> bool {
    ERROR_CODES.iter().any(|e| e.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for e in ERROR_CODES {
            assert!(seen.insert(e.code), "{} is listed twice", e.code);
            assert!(
                !e.code.is_empty()
                    && e.code
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{:?} is not snake_case",
                e.code
            );
            assert!(
                GROUPS.contains(&e.group),
                "{} has group {:?}",
                e.code,
                e.group
            );
            assert!(!e.meaning.is_empty() && !e.when.is_empty(), "{}", e.code);
        }
        assert!(is_known("rate_limited") && !is_known("nope"));
    }
}
