// What the report form needs from whoever is looking: the emote page's Viewer and the profile's
// PictureReporter both fit.
export type ReportTarget = {
  who: 'loading' | 'out' | 'in' | 'none';
  reported: boolean;
  /** The report that went through is an earlier one (the API said `already_reported`). */
  already?: boolean;
  /** Sends the report; throws with a message to show when it fails. */
  report(reason: string): Promise<void>;
};
