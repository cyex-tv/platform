//! `emoteLifecycle`: what happened to an emote itself, newest first (owner request 2026/11/30:
//! the emote page's Activity tab shows only these; set additions are the Channels tab's).
//!
//! Built from the emote's audit rows (`cyex_tv_db::audit::EMOTE_LIFECYCLE_ACTIONS`): approved or
//! denied (listing and personal use), made public, unlisted or private, renamed, retagged,
//! transferred, deleted, restored, taken down. One row can make several lines (a review that approves the
//! listing and denies personal use). The upload itself is the oldest line, from the emote's own
//! time; a delete by the owner (not audited) is a line from the emote's deletion time.
//!
//! Who sees it: whoever may see the emote (the rule of `emote`; deleted ones only with
//! `emotes.view_deleted`). Reasons never show. The actor shows when it is the emote's owner, or
//! to readers with `audit.view` or `emotes.review`; staff stay unnamed to everyone else. A name
//! or tags the emote never passed review with show to its owner and those staff only: a rename
//! the public reads leaves that side out.

use std::collections::{HashMap, HashSet};

use cyex_tv_auth::Caller;
use cyex_tv_db::{audit, ids, reads};
use cyex_tv_shared::error::ApiResult;
use cyex_tv_shared::model::{
    AccountSummary, ApprovalState, EmoteLifecycleEntry, EmoteLifecycleKind, EmoteLifecyclePage,
    EmoteState,
};
use cyex_tv_shared::permissions;
use serde_json::Value;
use uuid::Uuid;

use crate::catalog::{db_error, has, parse_id, permissions_of};
use crate::errors::sqlx_error;
use crate::paging::Paged;
use crate::state::AppState;
use crate::views;

/// One line an audit row makes: what, and its detail and previous value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: EmoteLifecycleKind,
    pub detail: Option<String>,
    pub previous: Option<String>,
}

impl Line {
    fn of(kind: EmoteLifecycleKind) -> Self {
        Self {
            kind,
            detail: None,
            previous: None,
        }
    }
}

fn text<'a>(json: Option<&'a Value>, key: &str) -> Option<&'a str> {
    json?.get(key)?.as_str()
}

fn visibility_of(json: Option<&Value>) -> Option<String> {
    if let Some(v) = text(json, "visibility") {
        return Some(v.to_uppercase());
    }
    // `emote.updated` keeps the two flags.
    let j = json?;
    let private = j.get("private")?.as_bool()?;
    let unlisted = j.get("unlisted").and_then(Value::as_bool).unwrap_or(false);
    Some(
        if private {
            "PRIVATE"
        } else if unlisted {
            "UNLISTED"
        } else {
            "PUBLIC"
        }
        .to_owned(),
    )
}

fn tags_of(json: Option<&Value>) -> Option<Vec<String>> {
    let list = json?.get("tags")?.as_array()?;
    Some(
        list.iter()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect(),
    )
}

/// The lines one audit row makes, in the order they read best (verdicts first). Pure, so the
/// mapping is tested without a database.
pub fn lines(action: &str, before: Option<&Value>, after: Option<&Value>) -> Vec<Line> {
    use EmoteLifecycleKind as K;
    let mut out = Vec::new();
    let verdict = |key: &str, yes: K, no: K, out: &mut Vec<Line>| {
        let was = text(before, key);
        let now = text(after, key);
        if now != was {
            match now {
                Some("approved") => out.push(Line::of(yes)),
                Some("denied") => out.push(Line::of(no)),
                _ => {}
            }
        }
    };
    let visibility = |out: &mut Vec<Line>| {
        let was = visibility_of(before);
        let now = visibility_of(after);
        if now.is_some() && was.is_some() && now != was {
            out.push(Line {
                kind: K::VisibilityChanged,
                detail: now,
                previous: was,
            });
        }
    };
    match action {
        "emote.approved" | "emote.approvals_changed" => {
            verdict("public_listing", K::Approved, K::Denied, &mut out);
            verdict(
                "personal_use",
                K::PersonalApproved,
                K::PersonalDenied,
                &mut out,
            );
            // An old approval row without the two approvals: the state says it.
            if out.is_empty()
                && action == "emote.approved"
                && text(after, "public_listing").is_none()
            {
                out.push(Line::of(K::Approved));
            }
            visibility(&mut out);
        }
        "emote.rejected" => {
            out.push(Line::of(K::Denied));
            verdict(
                "personal_use",
                K::PersonalApproved,
                K::PersonalDenied,
                &mut out,
            );
        }
        "emote.flags_changed" => visibility(&mut out),
        "emote.updated" | "emote.resubmitted" => {
            let was = text(before, "name");
            let now = text(after, "name");
            if let (Some(was), Some(now)) = (was, now)
                && was != now
            {
                out.push(Line {
                    kind: K::Renamed,
                    detail: Some(now.to_owned()),
                    previous: Some(was.to_owned()),
                });
            }
            let (was, now) = (tags_of(before), tags_of(after));
            if let (Some(was), Some(now)) = (&was, &now)
                && was != now
            {
                out.push(Line {
                    kind: K::Retagged,
                    detail: Some(now.join(", ")),
                    previous: Some(was.join(", ")),
                });
            }
            if action == "emote.updated" {
                visibility(&mut out);
            }
        }
        "emote.transferred" => out.push(Line::of(K::Transferred)),
        "emote.deleted" => out.push(Line::of(K::Deleted)),
        "emote.taken_down" => out.push(Line::of(K::TakenDown)),
        "emote.restored" => out.push(Line::of(K::Restored)),
        _ => {}
    }
    out
}

/// Whether the emote passed review with the name and tags of an audit row's snapshot: approved,
/// its listing decided, and not private. A change by its owner sends it back to review, so a
/// snapshot says how it was reviewed; one that doesn't say (older rows) didn't pass.
fn reviewed(json: Option<&Value>) -> bool {
    let private = json
        .and_then(|j| j.get("private"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    text(json, "state") == Some("approved")
        && text(json, "public_listing") != Some("pending")
        && !private
}

/// The name and the tags the public reads on the emote now, once they passed review.
struct Shown<'a> {
    name: &'a str,
    tags: String,
}

/// `line` as someone reads it who may only see names and tags that passed review: a side that
/// didn't, and isn't what the emote shows `now`, is left out.
fn for_public(
    line: Line,
    before: Option<&Value>,
    after: Option<&Value>,
    now: Option<&Shown<'_>>,
) -> Line {
    let current = match line.kind {
        EmoteLifecycleKind::Renamed => now.map(|n| n.name),
        EmoteLifecycleKind::Retagged => now.map(|n| n.tags.as_str()),
        _ => return line,
    };
    let keep = |side: Option<String>, json: Option<&Value>| {
        side.filter(|text| reviewed(json) || Some(text.as_str()) == current)
    };
    Line {
        kind: line.kind,
        detail: keep(line.detail, after),
        previous: keep(line.previous, before),
    }
}

/// The account a transfer went to (`owner_id` after it).
fn transferred_to(after: Option<&Value>) -> Option<Uuid> {
    text(after, "owner_id").and_then(ids::from_text)
}

/// `emoteLifecycle`: a page of the emote's history, newest first. `before` is a `next` from an
/// earlier page. Empty when the caller may not see the emote, or it was merged into another.
pub async fn emote_lifecycle(
    state: &AppState,
    caller: Option<&Caller>,
    emote_id: &str,
    before: Option<&str>,
    limit: Option<u32>,
) -> ApiResult<EmoteLifecyclePage> {
    let before_id = before
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(parse_id)
        .transpose()?;
    let limit = Paged::Activity.params().size(limit) as usize;
    let Some(emote) = crate::moderation::emote(state, caller, emote_id).await? else {
        return Ok(EmoteLifecyclePage::default());
    };
    if emote.merged_into.is_some() {
        return Ok(EmoteLifecyclePage::default());
    }
    let Some(id) = ids::from_text(&emote.id) else {
        return Ok(EmoteLifecyclePage::default());
    };
    let owner = emote.owner.as_ref().and_then(|o| ids::from_text(&o.id));
    let now = (emote.state == EmoteState::Approved
        && emote.approvals.public_listing != ApprovalState::Pending
        && !emote.flags.private)
        .then(|| Shown {
            name: &emote.name,
            tags: emote.tags.join(", "),
        });
    let mut conn = state.db.acquire().await.map_err(sqlx_error)?;
    let staff = match caller {
        Some(c) => {
            let held = permissions_of(&mut conn, c).await?;
            has(&held, permissions::AUDIT_VIEW) || has(&held, permissions::EMOTES_REVIEW)
        }
        None => false,
    };
    let sees_all = staff || caller.is_some_and(|c| Some(c.account_id) == owner);
    // One more row than asked tells whether the history goes on. Lines per row vary, so a page
    // holds `limit` rows' worth of lines, never a row cut in two.
    let rows =
        audit::emote_lifecycle_rows(&mut conn, &ids::to_text(id), before_id, limit as i64 + 1)
            .await
            .map_err(db_error)?;
    let more = rows.len() > limit;
    let rows = &rows[..rows.len().min(limit)];

    // Every account a line may name, looked up once.
    let mut wanted: HashSet<Uuid> = HashSet::new();
    wanted.extend(owner);
    for r in rows {
        wanted.extend(r.actor_account_id);
        if r.action == "emote.transferred" {
            wanted.extend(transferred_to(r.after_json.as_ref()));
        }
    }
    let wanted: Vec<Uuid> = wanted.into_iter().collect();
    let summaries = reads::summaries(&mut conn, &wanted)
        .await
        .map_err(db_error)?;
    let named = |who: Option<Uuid>| -> Option<AccountSummary> {
        who.and_then(|w| summaries.get(&w))
            .map(AccountSummary::from)
    };
    let shown = |actor: Option<Uuid>, by_owner_rule: Option<Uuid>| -> Option<AccountSummary> {
        let actor = actor?;
        if staff || Some(actor) == by_owner_rule {
            named(Some(actor))
        } else {
            None
        }
    };

    let mut entries: Vec<EmoteLifecycleEntry> = Vec::new();
    // A delete by the owner leaves no audit row: the emote's own deletion time says it.
    let audited_delete = rows.iter().any(|r| r.action == "emote.deleted");
    if before_id.is_none()
        && !audited_delete
        && let Some(d) = &emote.deleted
    {
        let audited_anywhere = !reads::deleted_by(&mut conn, &[ids::to_text(id)])
            .await
            .map_err(db_error)?
            .is_empty();
        if !audited_anywhere {
            entries.push(EmoteLifecycleEntry {
                id: format!("{}-deleted", ids::to_text(id)),
                kind: EmoteLifecycleKind::Deleted,
                at: d.at.clone(),
                actor: named(owner),
                detail: None,
                previous: None,
            });
        }
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    for r in rows {
        let (before, after) = (r.before_json.as_ref(), r.after_json.as_ref());
        for line in lines(&r.action, before, after) {
            let line = if sees_all {
                line
            } else {
                for_public(line, before, after, now.as_ref())
            };
            let base = ids::to_text(r.id);
            let n = seen.entry(base.clone()).or_insert(0);
            let entry_id = if *n == 0 { base } else { format!("{base}-{n}") };
            *n += 1;
            let detail = if line.kind == EmoteLifecycleKind::Transferred {
                named(transferred_to(r.after_json.as_ref())).map(|a| a.display_name)
            } else {
                line.detail
            };
            entries.push(EmoteLifecycleEntry {
                id: entry_id,
                kind: line.kind,
                at: views::time(r.created_at),
                actor: shown(r.actor_account_id, owner),
                detail,
                previous: line.previous,
            });
        }
    }
    // The upload starts the history.
    if !more {
        entries.push(EmoteLifecycleEntry {
            id: format!("{}-uploaded", ids::to_text(id)),
            kind: EmoteLifecycleKind::Uploaded,
            at: emote.created_at.clone(),
            actor: named(owner),
            detail: None,
            previous: None,
        });
    }
    Ok(EmoteLifecyclePage {
        entries,
        next: if more {
            rows.last().map(|r| ids::to_text(r.id))
        } else {
            None
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use EmoteLifecycleKind as K;

    fn kinds(action: &str, before: Value, after: Value) -> Vec<EmoteLifecycleKind> {
        lines(action, Some(&before), Some(&after))
            .into_iter()
            .map(|l| l.kind)
            .collect()
    }

    #[test]
    fn a_review_makes_a_line_per_verdict() {
        let before = json!({ "state": "pending", "visibility": "public", "public_listing": "pending", "personal_use": "pending" });
        let after = json!({ "state": "approved", "visibility": "public", "public_listing": "approved", "personal_use": "denied", "reason": "too wide" });
        assert_eq!(
            kinds("emote.approved", before, after),
            [K::Approved, K::PersonalDenied]
        );
    }

    #[test]
    fn a_later_change_of_approvals_names_only_what_moved() {
        let before = json!({ "public_listing": "approved", "personal_use": "pending", "visibility": "public" });
        let after = json!({ "public_listing": "approved", "personal_use": "approved", "visibility": "unlisted" });
        let got = lines("emote.approvals_changed", Some(&before), Some(&after));
        assert_eq!(got[0].kind, K::PersonalApproved);
        assert_eq!(got[1].kind, K::VisibilityChanged);
        assert_eq!(got[1].detail.as_deref(), Some("UNLISTED"));
        assert_eq!(got[1].previous.as_deref(), Some("PUBLIC"));
    }

    #[test]
    fn a_rejection_is_a_denial_and_its_reason_never_shows() {
        let got = lines(
            "emote.rejected",
            Some(&json!({ "state": "pending" })),
            Some(&json!({ "state": "rejected", "reason": "spam" })),
        );
        assert_eq!(got, [Line::of(K::Denied)]);
    }

    #[test]
    fn an_edit_splits_into_rename_retag_and_visibility() {
        let before =
            json!({ "name": "catJam", "tags": ["cat"], "private": false, "unlisted": false });
        let after = json!({ "name": "catJAM", "tags": ["cat", "dance"], "private": true, "unlisted": false });
        let got = lines("emote.updated", Some(&before), Some(&after));
        assert_eq!(
            got.iter().map(|l| l.kind).collect::<Vec<_>>(),
            [K::Renamed, K::Retagged, K::VisibilityChanged]
        );
        assert_eq!(got[0].detail.as_deref(), Some("catJAM"));
        assert_eq!(got[0].previous.as_deref(), Some("catJam"));
        assert_eq!(got[1].detail.as_deref(), Some("cat, dance"));
        assert_eq!(got[2].detail.as_deref(), Some("PRIVATE"));
    }

    #[test]
    fn the_public_reads_only_names_and_tags_that_passed_review() {
        let approved = |name: &str, tag: &str| {
            json!({ "name": name, "tags": [tag], "private": false, "unlisted": false,
                    "state": "approved", "public_listing": "approved" })
        };
        let mut waiting = approved("slur", "bad");
        waiting["state"] = json!("pending");
        waiting["public_listing"] = json!("pending");
        let public = |before: &Value, after: &Value, now: Option<&Shown<'_>>| -> Vec<Line> {
            lines("emote.updated", Some(before), Some(after))
                .into_iter()
                .map(|l| for_public(l, Some(before), Some(after), now))
                .collect()
        };
        // Sent back to review by the change: the new name and tags stay out.
        let got = public(&approved("catJam", "cat"), &waiting, None);
        assert_eq!(got[0].previous.as_deref(), Some("catJam"));
        assert_eq!(got[0].detail, None);
        assert_eq!(got[1].previous.as_deref(), Some("cat"));
        assert_eq!(got[1].detail, None);
        // Approved with the next one: only that shows, as it reads on the emote now.
        let now = Shown {
            name: "catJAM",
            tags: "cat".to_owned(),
        };
        let mut next = waiting.clone();
        next["name"] = json!("catJAM");
        next["tags"] = json!(["cat"]);
        let got = public(&waiting, &next, Some(&now));
        assert_eq!(
            (&got[0].previous, got[0].detail.as_deref()),
            (&None, Some("catJAM"))
        );
        assert_eq!(
            (&got[1].previous, got[1].detail.as_deref()),
            (&None, Some("cat"))
        );
        // Staff renaming an approved emote: both names were fine.
        let got = public(&approved("a", "x"), &approved("b", "x"), None);
        assert_eq!(got[0].previous.as_deref(), Some("a"));
        assert_eq!(got[0].detail.as_deref(), Some("b"));
    }

    #[test]
    fn an_edit_that_changes_nothing_shown_makes_no_line() {
        let same = json!({ "name": "a", "tags": [], "private": false, "unlisted": false, "zero_width": false });
        let mut zw = same.clone();
        zw["zero_width"] = json!(true);
        assert!(kinds("emote.updated", same, zw).is_empty());
    }

    #[test]
    fn lifecycle_rows_make_one_line_each() {
        for (action, kind) in [
            ("emote.transferred", K::Transferred),
            ("emote.deleted", K::Deleted),
            ("emote.taken_down", K::TakenDown),
            ("emote.restored", K::Restored),
        ] {
            assert_eq!(kinds(action, json!({}), json!({})), [kind]);
        }
        assert!(kinds("set.emote_added", json!({}), json!({})).is_empty());
    }

    #[test]
    fn flag_changes_name_the_new_visibility() {
        let got = lines(
            "emote.flags_changed",
            Some(&json!({ "visibility": "public", "zero_width": false })),
            Some(&json!({ "visibility": "unlisted", "zero_width": false })),
        );
        assert_eq!(got[0].kind, K::VisibilityChanged);
        assert_eq!(got[0].detail.as_deref(), Some("UNLISTED"));
        let same = lines(
            "emote.flags_changed",
            Some(&json!({ "visibility": "public", "zero_width": false })),
            Some(&json!({ "visibility": "public", "zero_width": true })),
        );
        assert!(same.is_empty());
    }
}
