// The bug report dialog (BugReportDialog in the root layout), open from anywhere: the header's
// "Report a bug" button and the phone menu's row. One dialog for the whole site, built on first use.
import { openSignIn } from './signin.svelte';

export const bugReport = $state({ open: false });

export function openBugReport() {
  bugReport.open = true;
}

export function closeBugReport() {
  bugReport.open = false;
}

/** What "Report a bug" does: the dialog when signed in, the sign-in pop-up (back to this page) when not. */
export function reportABug(signedIn: boolean, back: string) {
  if (signedIn) openBugReport();
  else openSignIn(back);
}
