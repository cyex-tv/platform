// Reporting an account's profile picture from its profile (ADR 0054): what the report form needs
// (who is looking, whether it was sent). The report is of the picture the account shows now.
import { ApiError, gql } from '$lib/api';
import type { ReportTarget } from '$lib/components/emote/report-target';
import { REPORT_PICTURE } from '$lib/queries';
import { session } from '$lib/tool/session.svelte';

export class PictureReporter implements ReportTarget {
  reported = $state(false);
  already = $state(false);

  constructor(readonly accountId: string) {}

  /** Signed in, signed out, or not known yet: the session answers once the page is in the browser. */
  get who(): ReportTarget['who'] {
    if (!session.known) return 'loading';
    if (session.failed) return 'none';
    return session.me ? 'in' : 'out';
  }

  async report(reason: string) {
    try {
      await gql(REPORT_PICTURE, { accountId: this.accountId, reason });
    } catch (e) {
      // An open report of yours is with the moderators already: say so, don't call it a failure.
      if (!(e instanceof ApiError && e.code === 'already_reported')) throw e;
      this.already = true;
    }
    this.reported = true;
  }
}
