// Campaign trigger rules (ADR 0060), the plain parts: how a rule reads in the list, a template for
// an event with a campaign filled in, and the words for the API's error codes.
import { count } from '$lib/format';

/** What a template puts where a campaign's id goes (the API's own placeholder). */
export const CAMPAIGN_PLACEHOLDER = 'PASTE_CAMPAIGN_ID';

type Gives = { givesCampaignId?: string | null; givesTrigger?: string | null };
type Named = { id: string; name: string };

/** "Opens Import trial, December", "Opens campaigns with trigger Imported emotes", or the bare id of a campaign that is gone. */
export function givesText(r: Gives, campaigns: readonly Named[], triggerLabel: (t: string) => string): string {
  if (r.givesCampaignId) {
    const c = campaigns.find((x) => x.id === r.givesCampaignId);
    return c ? `Opens ${c.name}` : `Opens campaign ${r.givesCampaignId} (not found)`;
  }
  if (r.givesTrigger) return `Opens every “${triggerLabel(r.givesTrigger)}” campaign`;
  return 'Opens nothing';
}

/** "Fired for 12 accounts", "Never fired". */
export function firedText(n: number): string {
  if (n <= 0) return 'Never fired';
  return `Fired for ${count(n)} ${n === 1 ? 'account' : 'accounts'}`;
}

/** A template with `campaignId` put where the placeholder is (left as it is without one). */
export function fillTemplate(template: string, campaignId: string | null | undefined): string {
  return campaignId ? template.split(CAMPAIGN_PLACEHOLDER).join(campaignId) : template;
}

/** The JSON as typed, pretty-printed when it reads; unchanged when it doesn't. */
export function tidy(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

/** The rule's id from its JSON, when it has one (whether Save makes or replaces a rule). */
export function idOf(text: string): string | null {
  try {
    const id = (JSON.parse(text) as { id?: unknown } | null)?.id;
    return typeof id === 'string' && id ? id : null;
  } catch {
    return null;
  }
}

const MESSAGES: Record<string, string> = {
  not_found: 'That trigger is gone. Reload the page to see what is there now.',
  forbidden: 'You don’t have permission to make this change.',
  rate_limited: 'Too many changes at once. Wait a moment and try again.',
};

/** What went wrong, in words: `bad_rule` keeps the server's `path: reason` lines. */
export function ruleMessage(err: unknown): string {
  const code = (err as { code?: unknown } | null)?.code;
  if (!(err instanceof Error)) return 'Something went wrong. Nothing was changed.';
  return (typeof code === 'string' && MESSAGES[code]) || err.message || 'Something went wrong. Nothing was changed.';
}
