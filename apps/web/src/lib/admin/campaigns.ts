// Admin campaigns (ADR 0056, 0081), the plain parts: how a campaign reads (draft, scheduled, active, ended),
// its window in Berlin time, the form's mistakes, and the words for the API's error codes.
import { count } from '$lib/format';
import type { CampaignFieldsFragment, CampaignInput } from '$lib/gql/graphql';
import { berlinDateTime } from './subscriber-rewards';

export const NAME_MAX = 80;
export const TITLE_MAX = 80;
export const BODY_MAX = 300;
export const NOTE_MAX = 200;
export const DAYS_MIN = 1;
/** Days given at once, and a trial with a card: the payment provider takes no longer one. */
export const DAYS_MAX = 1000;
export const TRIAL_DAYS_MAX = 730;
export const DEFAULT_DAYS = 30;

/** The triggers a campaign can have. `RULES`: only the trigger rules that name it by id (ADR 0060).
 * `PROVIDER_MOVE`: active subscribers who paid at Polar and don't renew at Stripe yet (ADR 0106). */
export const TRIGGERS = [
  { value: 'EMOTE_IMPORT', label: 'Imported emotes' },
  { value: 'RULES', label: 'Trigger rules naming it' },
  { value: 'PROVIDER_MOVE', label: 'Subscribed and paid through Polar' },
] as const;
export const triggerLabel = (t: string) => TRIGGERS.find((x) => x.value === t)?.label ?? t;

/** How a campaign gives its reward (ADR 0081). */
export const REWARDS = [
  { value: 'SUBSCRIPTION_DAYS', label: 'Free days, given at once', hint: 'Added the moment someone qualifies. No card, no checkout, nothing renews.' },
  { value: 'SUBSCRIPTION_TRIAL', label: 'Trial with a card', hint: 'People add a card at checkout; nothing is charged during the trial. The payment provider’s trial rules apply.' },
] as const;
export const rewardOf = (r: string) => REWARDS.find((x) => x.value === r) ?? REWARDS[0];
/** Moving to Stripe takes its checkout, and the subscription renews after it: nothing to choose. */
export const isMove = (trigger: string) => trigger === 'PROVIDER_MOVE';
export const rewardFor = (trigger: string, reward: string) => (isMove(trigger) ? 'SUBSCRIPTION_TRIAL' : rewardOf(reward).value);
export const isTrialReward = (r: string) => r === 'SUBSCRIPTION_TRIAL';

/** The most days the form takes for what it gives. */
export const daysMax = (f: Pick<Form, 'trigger' | 'reward'>) => (isTrialReward(rewardFor(f.trigger, f.reward)) ? TRIAL_DAYS_MAX : DAYS_MAX);

/** The reward column: "30 days" and how they are given. */
export const rewardSub = (c: { reward: string; autoRenew: boolean }) =>
  !isTrialReward(c.reward) ? 'Given at once' : c.autoRenew ? 'Trial, renews' : 'Trial, no renewal';

/** How often someone can claim a campaign (ADR 0086). Only a rule campaign can repeat: an import happens once. */
export const REPEATS = [
  { value: 'ONCE', label: 'Once', hint: 'One claim per account.' },
  { value: 'PER_TRIGGER', label: 'Once per platform linked', hint: 'One claim for each platform someone links (Twitch, Kick, Discord). The platform they signed up with doesn’t count, and relinking gives nothing.' },
] as const;
/** The choices the trigger supports: per platform for trigger rules only. */
export const repeatsFor = (trigger: string) => (trigger === 'RULES' ? REPEATS : REPEATS.filter((r) => r.value === 'ONCE'));
export const repeatOf = (r: string) => REPEATS.find((x) => x.value === r) ?? REPEATS[0];
/** What is sent: a campaign that isn't a rule campaign is claimed once. */
export const repeatFor = (trigger: string, repeat: string) => (trigger === 'RULES' ? repeatOf(repeat).value : 'ONCE');

export type CampaignState = 'Active' | 'Draft' | 'Scheduled' | 'Ended';

type Timed = { enabled: boolean; startsAt: string; endsAt?: string | null };

/** Ended wins (the window is over), then off is a draft, then not yet started is scheduled. */
export function campaignState(c: Timed, now = Date.now()): CampaignState {
  if (c.endsAt && Date.parse(c.endsAt) <= now) return 'Ended';
  if (!c.enabled) return 'Draft';
  if (Date.parse(c.startsAt) > now) return 'Scheduled';
  return 'Active';
}

/** The window as its start and its end, in Berlin time: "2026/12/01 10:00" and "→ 2026/12/31 10:00" ("→ no end" without one). */
export function windowParts(c: Pick<Timed, 'startsAt' | 'endsAt'>): [string, string] {
  return [berlinDateTime(c.startsAt), `→ ${c.endsAt ? berlinDateTime(c.endsAt) : 'no end'}`];
}

/** "1 day", "30 days". */
export const trialText = (days: number) => `${count(days)} ${days === 1 ? 'day' : 'days'}`;

/** A campaign that gave days or had checkouts started can only be turned off. */
export const canDelete = (c: { started: number }) => c.started === 0;

export type Form = {
  name: string;
  title: string;
  body: string;
  trigger: string;
  reward: string;
  days: string;
  autoRenew: boolean;
  /** `ONCE` or `PER_TRIGGER` (ADR 0086). */
  repeat: string;
  enabled: boolean;
  starts: string;
  ends: string;
  note: string;
};

/**
 * A campaign as `updateCampaign` takes it. The API replaces every field, so whatever isn't being
 * changed is sent as it stands (times to the second, which the form's minutes would round).
 */
export const asInput = (c: CampaignFieldsFragment) =>
  ({ name: c.name, title: c.title, body: c.body, trigger: c.trigger, reward: c.reward, trialDays: c.trialDays, autoRenew: c.autoRenew, repeat: c.repeat, enabled: c.enabled, startsAt: c.startsAt, endsAt: c.endsAt, note: c.note }) satisfies CampaignInput;

/** "30" or "1.000" as a whole number; NaN for anything else, null when empty. */
export function parseDays(s: string): number | null {
  const t = s.trim().replace(/\./g, '');
  if (!t) return null;
  return /^\d+$/.test(t) ? Number(t) : Number.NaN;
}

export type Problems = Partial<Record<'name' | 'title' | 'body' | 'days' | 'starts' | 'ends' | 'note', string>>;

const LOCAL = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/;

/** The form's mistakes by field (empty when it can be sent). `starts` and `ends` are Berlin `datetime-local` values.
 * `saved` is the campaign being edited: a trial from before the limit may keep the days it has. */
export function problems(f: Form, saved?: { reward: string; trialDays: number } | null): Problems {
  const p: Problems = {};
  const len = (s: string) => s.trim().length;
  if (len(f.name) < 1 || len(f.name) > NAME_MAX) p.name = `Enter a name (1 to ${NAME_MAX} characters). Visible to staff only.`;
  if (len(f.title) < 1 || len(f.title) > TITLE_MAX) p.title = `Enter a headline (1 to ${TITLE_MAX} characters).`;
  if (len(f.body) > BODY_MAX) p.body = `Keep the text to ${BODY_MAX} characters.`;
  const d = parseDays(f.days);
  const max = daysMax(f);
  const kept = max === TRIAL_DAYS_MAX && !!saved && isTrialReward(saved.reward) && saved.trialDays === d;
  if (d === null || Number.isNaN(d) || d < DAYS_MIN || (d > max && !kept)) p.days = `Enter 1 to ${count(max)} days.`;
  if (len(f.note) > NOTE_MAX) p.note = `Keep the note to ${NOTE_MAX} characters.`;
  if (f.starts && !LOCAL.test(f.starts)) p.starts = 'Enter a start time, or leave it empty to start now.';
  if (f.ends) {
    if (!LOCAL.test(f.ends)) p.ends = 'Enter an end time, or leave it empty for no end.';
    else if (f.starts && f.ends <= f.starts) p.ends = 'Choose an end time after the start.';
  }
  return p;
}

const MESSAGES: Record<string, string> = {
  campaign_in_use: 'People have started claiming this campaign. Turn it off instead.',
  bad_name: `The name takes 1 to ${NAME_MAX} characters.`,
  bad_title: `The headline takes 1 to ${TITLE_MAX} characters.`,
  bad_body: `The text takes up to ${BODY_MAX} characters.`,
  bad_note: `The note takes up to ${NOTE_MAX} characters.`,
  bad_days: 'A campaign gives 1 to 1.000 days, a trial with a card 1 to 730.',
  bad_end_time: 'Choose an end time after the start.',
  bad_repeat: 'Only a campaign opened by trigger rules can be claimed once per platform linked.',
  not_found: 'That campaign is gone. Reload the page to see what is there now.',
};

/** What went wrong, in words: the codes of the campaign operations, then the server's own message. */
export function campaignMessage(err: unknown): string {
  const code = (err as { code?: unknown } | null)?.code;
  if (!(err instanceof Error)) return 'Something went wrong. Nothing was changed.';
  return (typeof code === 'string' && MESSAGES[code]) || err.message || 'Something went wrong. Nothing was changed.';
}
