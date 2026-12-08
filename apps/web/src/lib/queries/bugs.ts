// GraphQL operations: bug reports (ADR 0062). Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

export const BUG_REPORT_FIELDS = graphql(`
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
`);

// Signed in; one per account every 10 minutes (bug_report_too_soon), none while held (bug_reports_blocked).
export const REPORT_BUG = graphql(`
  mutation ReportBug($input: BugReportInput!) {
    reportBug(input: $input) {
      id
    }
  }
`);

// Staff (bugs.view or bugs.manage): the queue, newest first.
export const BUG_REPORTS = graphql(`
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
`);

export const BUG_REPORT = graphql(`
  query BugReport($id: String!) {
    bugReport(id: $id) {
      ...BugReportFields
    }
  }
`);

export const BUG_REPORT_COUNTS = graphql(`
  query BugReportCounts {
    bugReportCounts {
      open
      inProgress
      done
      closed
      mine
    }
  }
`);

// bugs.manage: the accounts a report can be assigned to.
export const BUG_ASSIGNEES = graphql(`
  query BugAssignees {
    bugAssignees {
      id
      displayName
      avatar
    }
  }
`);

export const UPDATE_BUG_REPORT = graphql(`
  mutation UpdateBugReport($id: String!, $input: BugReportUpdate!) {
    updateBugReport(id: $id, input: $input) {
      ...BugReportFields
    }
  }
`);
