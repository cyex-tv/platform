// Seasonal versions (ADR 0063) as the public pages show them: the emote page's Seasonal tab, the
// "Christmas version of X" line, the suggest dialog and the upload form's "Seasonal version"
// option. Pure, so it is tested.
import { ApiError, gql } from '$lib/api';
import { date } from '$lib/format';
import type { EmoteSeasonalQuery, SeasonFieldsFragment, SeasonalPermitQuery } from '$lib/gql/graphql';
import { gqlRead } from '$lib/gql-read';
import { EMOTE_SEASONAL, REPORT_SEASONAL_LINK } from '$lib/queries';
import type { ReportTarget } from './report-target';

export type EmoteSeasonal = EmoteSeasonalQuery['emoteSeasonal'];
export type SeasonalSide = EmoteSeasonal['versions'][number];
export type Season = SeasonFieldsFragment;
export type SeasonalPermit = SeasonalPermitQuery['seasonalPermit'];

/** The seasonal versions on an emote's page, both directions; null when it didn't load (the tab asks again). */
export async function seasonalOf(e: { id: string; state: string; flags: { private: boolean }; deleted?: unknown }, fetcher: typeof fetch = fetch): Promise<EmoteSeasonal | null> {
  if (e.state !== 'APPROVED' || e.flags.private || e.deleted) return { versions: [], versionOf: [] };
  try {
    return (await gqlRead(EMOTE_SEASONAL, { id: e.id }, fetcher)).emoteSeasonal;
  } catch {
    return null;
  }
}

/** "12/01 to 12/26" for a fixed season; the year's dates for a moving one when known; '' otherwise. */
export function seasonDates(s: Season, today = new Date()): string {
  const md = (v: string) => v.replace('-', '/');
  if (!s.moving && s.defaultStart && s.defaultEnd) return `${md(s.defaultStart)} to ${md(s.defaultEnd)}`;
  const y = today.getFullYear();
  const year = s.years.find((x) => x.year === y) ?? s.years.find((x) => x.year === y + 1);
  return year ? `${year.startsOn.replaceAll('-', '/')} to ${year.endsOn.replaceAll('-', '/')}` : '';
}

/**
 * The versions grouped by season, in the seasons' order (the API lists them by default start).
 * Every season that takes links gets a group, empty or not; a version of a season missing from the
 * list (it was retired) still shows, after the others.
 */
export function seasonGroups(seasons: readonly Season[], versions: readonly SeasonalSide[]): { season: Season; versions: SeasonalSide[] }[] {
  const out = seasons.filter((s) => !s.retired).map((season) => ({ season, versions: versions.filter((v) => v.season.id === season.id) }));
  for (const v of versions) {
    if (out.some((g) => g.season.id === v.season.id)) continue;
    out.push({ season: v.season, versions: versions.filter((x) => x.season.id === v.season.id) });
  }
  return out;
}

/** Why the account may not suggest a seasonal version, in one or two sentences; null when it may. */
export function permitReason(p: SeasonalPermit | null): string | null {
  if (!p || p.allowed) return null;
  const from = p.code === 'account_too_new' && p.allowedFrom ? date(p.allowedFrom) : '';
  const base = p.message?.trim() || 'Your account can’t suggest seasonal versions right now.';
  return from ? `${base} You can from ${from}.` : base;
}

/** A refusal of a suggestion or a seasonal upload in words: the API's own message, which names the rule. */
export function seasonalProblem(e: unknown): string {
  if (e instanceof ApiError) return e.message || 'Couldn’t send the seasonal version. Try again.';
  return 'Couldn’t send the seasonal version. Try again.';
}

/** "Emote in review": the version's own listing isn't approved yet, so the link waits for it (plan, risks 7). */
export function inReview(e: { state: string; visibility?: string | null; approvals?: { publicListing: string } | null }): boolean {
  return e.state !== 'APPROVED' || e.visibility === 'PRIVATE' || (!!e.approvals && e.approvals.publicListing !== 'APPROVED');
}

/** Reporting one seasonal version (`reportSeasonalLink`), for the report form; it is hidden at once. */
export class LinkReport implements ReportTarget {
  reported = $state(false);
  already = $state(false);
  constructor(
    readonly linkId: string,
    readonly who: ReportTarget['who'],
  ) {}

  async report(reason: string) {
    try {
      await gql(REPORT_SEASONAL_LINK, { id: this.linkId, reason });
    } catch (e) {
      if (!(e instanceof ApiError && e.code === 'already_reported')) throw e;
      this.already = true;
    }
    this.reported = true;
  }
}
