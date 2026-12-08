# 0062: Bug reports

- Status: accepted (owner request, 2026/12/08)
- Date: 2026/12/08
- Builds on: 0010 (roles and permissions), the restrictions on accounts (uploads, tickets, account)

## Context
The owner wants people to be able to report a bug from any page: a small button in the header, a short form, and the report lands in the admin pages under its own section. Staff with access can assign a report, set its priority and mark it done. An account can be stopped from filing bug reports the same way it can be stopped from uploading or reporting. One bug report per account every 10 minutes.

## Decision

### What a bug report holds
Table `bug_reports`:

| Column | Type | Notes |
|---|---|---|
| `id` | uuid | primary key; shown as its string form |
| `reporter_id` | uuid | `accounts(id)`, ON DELETE SET NULL, nullable |
| `summary` | text | 3 to 120 characters after trimming |
| `details` | text | 0 to 4.000 characters after trimming |
| `page` | text | the site-relative path and query the person was on, at most 500, must start with `/` (else stored as `/`) |
| `client` | text | one line the site builds (browser, window size, theme, input), at most 300 |
| `status` | text | `open`, `in_progress`, `done`, `closed` (closed: not a bug, won't fix, duplicate) |
| `priority` | text, nullable | `low`, `medium`, `high`, `critical`; empty until someone sets it |
| `assignee_id` | uuid, nullable | `accounts(id)`, ON DELETE SET NULL |
| `created_at`, `updated_at` | timestamptz | |
| `done_at` | timestamptz, nullable | set when the status becomes `done` or `closed`, cleared when it goes back |

Indexes: `(reporter_id, created_at DESC)` for the rate limit and the account page, `(status, created_at DESC)` for the queue.

No screenshots or attachments in this first version (a later ADR if wanted).

### Filing
- Signed in only. Signed out, the header button opens the sign-in pop-up.
- `reportBug(input: BugReportInput!): BugReport!`. Errors (GraphQL `extensions.code`):
  - `bug_reports_blocked` (403): the account's bug-report hold is on; the message says until when, like `tickets_blocked`.
  - `bug_report_too_soon` (429): the account filed one less than 10 minutes ago. The message names the minutes left ("You can send another bug report in 7 minutes."). Checked in the database (the reporter's newest `created_at`), so it holds across API instances.
  - `invalid_input` (400): summary too short or too long, details too long.
- A blocked account (whole account) can't call anything anyway.

### Restricting
- New hold **`BUG_REPORTS`** in `RestrictionKind`, with columns `accounts.bug_reports_blocked_at` and `accounts.bug_reports_blocked_until`, placed and lifted with the existing `placeRestriction` / `liftRestriction`, recorded in the restriction history and audited exactly like `TICKETS`.
- New permission **`users.restrict_bug_reports`**, part of `users.restrict` (like `users.restrict_uploads` and `users.restrict_tickets`).
- `AccountStatus` and `AdminAccount` gain `bugReportsBlocked: Boolean!` and `bugReportsBlockedUntil: String`.
- `Me` gains `bugReportsBlocked: Boolean!` so the site can say so before the person writes anything.

### Staff
- New permissions: **`bugs.view`** (see the queue and every report) and **`bugs.manage`** (also assign, set status and priority; implies view). No role gets them by migration; the owners add them. The admin pages list them under a new group "Bug reports".
- Assignable accounts: any account that holds `bugs.view` or `bugs.manage` (`bugAssignees` lists them). Unassign with `assigneeId: null`.
- Every change is audited: `bug_report.updated` with the fields that changed (old and new status, priority, assignee).
- The admin rail's Tickets group gets **Bug reports** (`/admin/bugs`) with the count of open reports (`open` + `in_progress`), opened by either permission.

### GraphQL (additive)
```graphql
enum BugReportStatus { OPEN IN_PROGRESS DONE CLOSED }
enum BugReportPriority { LOW MEDIUM HIGH CRITICAL }

input BugReportInput {
  summary: String!
  details: String!
  page: String!
  client: String!
}

type BugReport {
  id: String!
  summary: String!
  details: String!
  page: String!
  client: String!
  status: BugReportStatus!
  priority: BugReportPriority
  reporter: AccountSummary
  assignee: AccountSummary
  createdAt: String!
  updatedAt: String!
  doneAt: String
}

input BugReportFilter {
  # Empty: OPEN and IN_PROGRESS.
  statuses: [BugReportStatus!]
  priority: BugReportPriority
  # "me" or an account ID; "none" for unassigned.
  assignee: String
}

type BugReportPage { items: [BugReport!]! total: Int! page: Int! perPage: Int! }

type BugReportCounts { open: Int! inProgress: Int! done: Int! closed: Int! mine: Int! }

input BugReportUpdate {
  status: BugReportStatus
  priority: BugReportPriority
  clearPriority: Boolean
  assigneeId: String
  unassign: Boolean
}

extend type Query {
  # bugs.view or bugs.manage. Newest first; perPage 1 to 100.
  bugReports(page: Int! = 1, perPage: Int! = 30, filter: BugReportFilter): BugReportPage!
  bugReport(id: String!): BugReport
  bugReportCounts: BugReportCounts!
  # bugs.manage: who can be assigned.
  bugAssignees: [AccountSummary!]!
}

extend type Mutation {
  # Signed in, not held, one per 10 minutes.
  reportBug(input: BugReportInput!): BugReport!
  # bugs.manage.
  updateBugReport(id: String!, input: BugReportUpdate!): BugReport!
}
```

### Site
- The header (every page, desktop and phone) gets a small icon button, "Report a bug", next to the theme toggle; on phones it also sits in the menu sheet. It opens a dialog: Summary (one line), What happened (optional, longer), and a line saying the page and browser details are sent with it. Send is disabled while the summary is under 3 characters. After sending: "Thanks, we got it." Held accounts see why instead of the form; the 10 minute limit shows its message.
- `/admin/bugs`: the list (status tabs Open, In progress, Done, Closed; filter by priority and assignee, "Assigned to me"), newest first. A row opens the report beside the list with status, priority and assignee controls (for `bugs.manage`), the reporter linking to their admin page, the page as a link, and the client line.

## Consequences
- One table, two columns on `accounts`, three permissions. All additive; nothing existing changes shape.
- No notifications to the reporter yet; a later change can add "your bug report was marked done".
