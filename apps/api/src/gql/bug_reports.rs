//! GraphQL: bug reports (ADR 0062).

use async_graphql::{Context, InputObject, MaybeUndefined, Object, Result};
use cyex_tv_db::ids;
use cyex_tv_shared::bug_reports::{
    BugReport, BugReportCounts, BugReportFilter, BugReportInput, BugReportPage, BugReportPriority,
    BugReportStatus,
};
use cyex_tv_shared::model::AccountSummary;

use cyex_tv_shared::error::ApiResult;

use super::{api_error, caller, state};
use crate::bug_reports::{self, Update};
use crate::errors::bad;

/// A change to a bug report. Fields left out stay as they are.
#[derive(InputObject, Default)]
pub struct BugReportUpdate {
    pub status: Option<BugReportStatus>,
    pub priority: Option<BugReportPriority>,
    /// True: the priority goes back to empty. Not with `priority`.
    pub clear_priority: Option<bool>,
    /// The account to assign: one holding `bugs.view` or `bugs.manage` (`invalid_assignee`
    /// otherwise). `null` unassigns, as `unassign` does.
    pub assignee_id: MaybeUndefined<String>,
    /// True: nobody is assigned. Not with `assigneeId`.
    pub unassign: Option<bool>,
}

impl BugReportUpdate {
    /// The change as the logic reads it; `invalid_input` when two fields contradict each other.
    fn read(self) -> ApiResult<Update> {
        let clear = self.clear_priority == Some(true);
        if clear && self.priority.is_some() {
            return Err(bad(
                "invalid_input",
                "Set a priority or clear it, not both.",
            ));
        }
        let unassign = self.unassign == Some(true);
        let assignee = match self.assignee_id {
            MaybeUndefined::Value(_) if unassign => {
                return Err(bad(
                    "invalid_input",
                    "Assign someone or unassign, not both.",
                ));
            }
            MaybeUndefined::Value(raw) => {
                Some(Some(ids::from_text(raw.trim()).ok_or_else(|| {
                    bad("invalid_assignee", "No account has that ID.")
                })?))
            }
            MaybeUndefined::Null => Some(None),
            MaybeUndefined::Undefined => unassign.then_some(None),
        };
        Ok(Update {
            status: self.status,
            priority: if clear {
                Some(None)
            } else {
                self.priority.map(Some)
            },
            assignee,
        })
    }
}

#[derive(Default)]
pub struct BugReportQuery;

#[Object]
impl BugReportQuery {
    /// Bug reports, newest first; without `filter.statuses`, the open and in progress ones.
    /// Needs `bugs.view` or `bugs.manage`. `perPage` is 1 to 100, default 30.
    async fn bug_reports(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 1)] page: u32,
        #[graphql(default = 30)] per_page: u32,
        filter: Option<BugReportFilter>,
    ) -> Result<BugReportPage> {
        let caller = caller(ctx)?;
        bug_reports::list(state(ctx), caller, page, per_page, filter.as_ref())
            .await
            .map_err(api_error)
    }

    /// One bug report; null when there is none with that ID. Needs `bugs.view` or `bugs.manage`.
    async fn bug_report(&self, ctx: &Context<'_>, id: String) -> Result<Option<BugReport>> {
        let caller = caller(ctx)?;
        bug_reports::get(state(ctx), caller, &id)
            .await
            .map_err(api_error)
    }

    /// How many bug reports each status has, and `mine`: open and in progress ones assigned to
    /// you. Needs `bugs.view` or `bugs.manage`.
    async fn bug_report_counts(&self, ctx: &Context<'_>) -> Result<BugReportCounts> {
        let caller = caller(ctx)?;
        bug_reports::counts(state(ctx), caller)
            .await
            .map_err(api_error)
    }

    /// Who can be assigned bug reports: every account holding `bugs.view` or `bugs.manage`
    /// through its roles, by name. Needs `bugs.manage`.
    async fn bug_assignees(&self, ctx: &Context<'_>) -> Result<Vec<AccountSummary>> {
        let caller = caller(ctx)?;
        bug_reports::assignees(state(ctx), caller)
            .await
            .map_err(api_error)
    }
}

#[derive(Default)]
pub struct BugReportMutation;

#[Object]
impl BugReportMutation {
    /// Report a bug from the page you are on. Signed in; one every 10 minutes
    /// (`bug_report_too_soon`, saying how long is left), and not while your account is stopped
    /// from sending bug reports (`bug_reports_blocked`). Five an hour per account and per IP
    /// (`rate_limited`). `invalid_input` for a summary under 3 or
    /// over 120 characters, or details over 4.000.
    async fn report_bug(&self, ctx: &Context<'_>, input: BugReportInput) -> Result<BugReport> {
        let caller = caller(ctx)?;
        bug_reports::report(state(ctx), caller, super::client_ip(ctx), &input)
            .await
            .map_err(api_error)
    }

    /// Change a bug report's status, priority or assignee. Done and closed set `doneAt`; going
    /// back clears it. Needs `bugs.manage`. Audited.
    async fn update_bug_report(
        &self,
        ctx: &Context<'_>,
        id: String,
        input: BugReportUpdate,
    ) -> Result<BugReport> {
        let caller = caller(ctx)?;
        bug_reports::update(state(ctx), caller, &id, || input.read())
            .await
            .map_err(api_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contradicting_fields_are_refused() {
        let both = BugReportUpdate {
            priority: Some(BugReportPriority::High),
            clear_priority: Some(true),
            ..Default::default()
        };
        assert!(both.read().is_err());
        let both = BugReportUpdate {
            assignee_id: MaybeUndefined::Value(ids::to_text(ids::new_id())),
            unassign: Some(true),
            ..Default::default()
        };
        assert!(both.read().is_err());
    }

    #[test]
    fn null_and_unassign_both_unassign() {
        let null = BugReportUpdate {
            assignee_id: MaybeUndefined::Null,
            ..Default::default()
        };
        assert_eq!(null.read().unwrap().assignee, Some(None));
        let flag = BugReportUpdate {
            unassign: Some(true),
            ..Default::default()
        };
        assert_eq!(flag.read().unwrap().assignee, Some(None));
        let nothing = BugReportUpdate::default().read().unwrap();
        assert_eq!(nothing, Update::default());
        let clear = BugReportUpdate {
            clear_priority: Some(true),
            ..Default::default()
        };
        assert_eq!(clear.read().unwrap().priority, Some(None));
    }
}
