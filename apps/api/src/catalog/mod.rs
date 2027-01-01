//! Channels, sets, set members and editors: the rules, shared by GraphQL and the REST reads.
//!
//! Who may change a set:
//! - a global set (any of them, ADR 0045): holders of `global_set.edit`;
//! - an event set (ADR 0044): holders of `events.manage`, audited; holders of the set can't;
//! - any other set: its owner, its editors, and the owner's account editors holding the flag the
//!   change needs whose grant covers the set (every set, or a list naming it; ADR 0014); anyone
//!   else needs `sets.edit_any`;
//! - deleting a set and managing its editors: its owner, account editors with `sets` (delete) or
//!   `editors` and `emotes` (set editors), or `sets.edit_any`.
//!
//! Every set is public (ADR 0017, amendment 2026/11/22): only staff with `sets.edit_any` can make
//! one `UNLISTED` or `PRIVATE` (moderation), so the rules below are for those.
//!
//! Who may open a set (`set`, `GET /v1/sets/{id}`): anyone, unless it is `PRIVATE`; then its
//! owner, its editors, the owner's account editors and `sets.edit_any`, or anyone while a channel
//! shows it (chat shows it to everyone then). The sets of a blocked account are for staff only,
//! unless someone else's channel shows them.
//!
//! Every write runs in one transaction with its outbox event (ADR 0005) and, when it grants
//! something or relies on a permission instead of ownership, its audit row.

use std::collections::{HashMap, HashSet};

use cyex_tv_auth::{Caller, rbac};
use cyex_tv_db::sets::{self, NewMember, Set};
use cyex_tv_db::{DbError, accounts, channels, emotes, ids, outbox, reads, roles};
use cyex_tv_shared::error::{ApiError, ApiResult};
use cyex_tv_shared::model::{
    AccountSummary, AddSetEmote, Channel, CreateSet, EditorPermission, EmotePage, EmoteSet,
    EventHolderEntry, EventType, Platform, SetChanges, SetEmote, SetEmotePage, SetKind, SetSummary,
    SetVisibility, UpdateChannelSettings, UpdateSet, UpdateSetEmote,
};
use cyex_tv_shared::permissions;
use cyex_tv_shared::text;
use serde_json::json;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::editors::{has_flag, has_flag_on_all_sets, has_flag_on_set};
use crate::errors::{Audit, record_audit};
use crate::errors::{bad, conflict, limited_as, rate_limited_in, sqlx_error};
use crate::limits::AccountLimit;
use crate::paging::Paged;

use crate::state::AppState;
use crate::views::{self, Viewer};

/// The most chatters one personal-set lookup takes.
pub const LOOKUP_LIMIT: usize = 100;

// Errors

pub(crate) use crate::errors::conn;
pub use crate::errors::{db_error, forbidden, not_found, parse_id};

mod access;
mod channel_settings;
mod helpers;
pub(crate) mod history;
mod lookups;
mod member_writes;
mod name_clashes;
mod set_reads;
mod set_writes;
pub mod themes;
mod user_lookup;
mod whole_sets;

pub(crate) use access::sees_blocked;
use access::{
    CAPACITY_SETS, DELETE_SETS, Grant, HIDDEN_SETS, OWNER_SETS, PERSONAL_SETS, audit_if_permission,
    delete_grant, edit_grant, edit_grant_as, edit_grant_entries, may_exceed, owner_grant,
    staff_may, staff_reach, via_account_editor,
};
pub use access::{has, holds, holds_any, permissions_of, require_any, viewer};
pub(crate) use channel_settings::switch_active_set;
use channel_settings::tell_active_set;
pub use channel_settings::{
    ACTIVATABLE_EDITED_ACCOUNTS_MAX, CHANNEL_EDITABLE_SETS_MAX, channel_activatable_sets,
    channel_edit_access, channel_editable_sets, update_channel_settings,
};
pub use helpers::{PERSONAL_OVERRIDE_MAX, STAFF_CAPACITY_MAX, set_capacity_range};
pub(crate) use helpers::{
    count_set_edit, dotted, member_name, publish_emote_left, publish_member_event, set_full,
    user_capacity_max,
};
use helpers::{publish_set_created, room_for_a_set, set_name, set_topics};
pub use lookups::{
    CHANNELS_LOOKUP_LIMIT, EMOTE_CHANNELS_OFFSET_MAX, EMOTES_LOOKUP_LIMIT, SETS_LOOKUP_LIMIT,
    account, channel, channel_by_login, channels_by_ids, emote_channel_uses, emote_channels,
    open_set, sets_by_ids,
};
pub(crate) use lookups::{distinct_ids, public_emote, too_many_ids, visible_sets};
pub use member_writes::{
    add_set_editor, add_set_emote, remove_set_editor, remove_set_emote, update_set_emote,
};
pub(crate) use name_clashes::set_name_clashes;
pub use name_clashes::{NameClash, NameClashReport, NameClashSource};
pub use set_reads::{
    ACCOUNT_SETS_MAX, ChatterSets, SET_CHANGES_MAX, account_channels, account_profile,
    account_sets, chatter_emote_sets, global_set, my_channels, my_emotes, my_sets,
    own_and_edited_sets, personal_sets, set_editors, set_emotes,
};
pub(crate) use set_reads::{held_sets, lookup_ids, may_view, owner_emotes, set_changes};
pub(crate) use set_writes::load_set;
pub use set_writes::{Copied, clone_set, create_set, delete_set, update_set};
pub use user_lookup::{
    USERS_LOOKUP_LIMIT, account_by_connection, lookup_pairs, personal_set_id, public_connections,
    user_by_connection, user_sets,
};
pub use whole_sets::{ANSWER_EMOTES_MAX, AnswerSets, WHOLE_SET_ANSWERS};
pub(crate) use whole_sets::{Places, Reader, set_body, whole_set, whole_sets};

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use super::access::needs;
    use super::helpers::default_capacity;
    use super::*;

    #[test]
    fn names_are_checked() {
        assert_eq!(set_name("  My set ").unwrap(), "My set");
        assert!(set_name("   ").is_err());
        assert!(set_name(&"a".repeat(101)).is_err());
        assert!(set_name("a\u{0}b").is_err());
        let none: Vec<String> = Vec::new();
        assert_eq!(member_name("KEKW", &none).unwrap(), "KEKW");
        assert!(member_name("two words", &none).is_err());
        assert!(member_name("", &none).is_err());
        assert!(member_name(&"é".repeat(100), &none).is_ok());
        assert!(member_name(&"é".repeat(101), &none).is_err());
        assert!(member_name("Kappa😀", &none).is_err());
        let off = vec!["latin".to_owned()];
        assert_eq!(
            member_name("KEKW", &off).unwrap_err().code,
            "name_script_off"
        );
    }

    #[test]
    fn default_capacities_match_the_plan() {
        assert_eq!(default_capacity(SetKind::Channel), 1000);
        assert_eq!(default_capacity(SetKind::Personal), 3);
    }

    #[test]
    fn a_missing_permission_is_a_403_naming_what_is_needed() {
        let one = forbidden(&needs(&[permissions::EMOTES_REVIEW]));
        assert_eq!(one.status, StatusCode::FORBIDDEN);
        assert_eq!(one.code, "forbidden");
        assert_eq!(one.message, "Requires emotes.review.");
        let two = forbidden(&needs(&[
            permissions::EMOTES_REVIEW,
            permissions::REVIEW_SETTINGS,
        ]));
        assert_eq!(two.message, "Requires emotes.review or review.settings.");
        let three = needs(&[
            permissions::EMOTES_REVIEW,
            permissions::EMOTES_TAKEDOWN,
            permissions::REPORTS_MANAGE,
        ]);
        assert_eq!(
            three,
            "Requires emotes.review, emotes.takedown or reports.manage."
        );
        let held = vec!["emotes.review".to_owned()];
        assert!(has(&held, "emotes.review"));
        assert!(!has(&held, "emotes.takedown"));
    }

    #[test]
    fn rule_errors_keep_their_codes() {
        for (err, code, status) in [
            (DbError::SetFull, "set_full", StatusCode::CONFLICT),
            (DbError::NotApproved, "not_approved", StatusCode::CONFLICT),
            (
                DbError::PersonalUseNotApproved(cyex_tv_shared::model::ApprovalState::Pending),
                "personal_use_not_approved",
                StatusCode::CONFLICT,
            ),
            (DbError::NotFound, "not_found", StatusCode::NOT_FOUND),
            (DbError::LastIdentity, "last_identity", StatusCode::CONFLICT),
            (
                DbError::InvalidSetKind,
                "invalid_set_kind",
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let api = db_error(err);
            assert_eq!(api.code, code);
            assert_eq!(api.status, status);
        }
    }
}
