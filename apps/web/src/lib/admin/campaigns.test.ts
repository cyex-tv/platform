import { describe, expect, it } from 'vitest';
import { campaignMessage, campaignState, canDelete, isTrialReward, rewardFor, parseDays, problems, repeatFor, repeatsFor, rewardOf, rewardSub, trialText, windowParts, type Form } from './campaigns';

const NOW = Date.parse('2026-12-06T12:00:00Z');
const at = (days: number) => new Date(NOW + days * 86_400_000).toISOString();

describe('campaignState', () => {
  it('is active inside the window when on', () => {
    expect(campaignState({ enabled: true, startsAt: at(-1), endsAt: at(1) }, NOW)).toBe('Active');
    expect(campaignState({ enabled: true, startsAt: at(-1), endsAt: null }, NOW)).toBe('Active');
  });
  it('is a draft when off, scheduled before the start, ended after the end', () => {
    expect(campaignState({ enabled: false, startsAt: at(-1) }, NOW)).toBe('Draft');
    expect(campaignState({ enabled: true, startsAt: at(2) }, NOW)).toBe('Scheduled');
    expect(campaignState({ enabled: true, startsAt: at(-5), endsAt: at(-1) }, NOW)).toBe('Ended');
    expect(campaignState({ enabled: false, startsAt: at(-5), endsAt: at(-1) }, NOW)).toBe('Ended');
  });
});

describe('words', () => {
  it('shows the window in Berlin time, start and end apart', () => {
    expect(windowParts({ startsAt: '2026-12-01T09:00:00Z', endsAt: '2026-12-31T22:30:00Z' })).toEqual(['2026/12/01 10:00', '→ 2026/12/31 23:30']);
    expect(windowParts({ startsAt: '2026-12-01T09:00:00Z', endsAt: null })).toEqual(['2026/12/01 10:00', '→ no end']);
  });
  it('counts trial days', () => {
    expect(trialText(1)).toBe('1 day');
    expect(trialText(30)).toBe('30 days');
    expect(trialText(1000)).toBe('1.000 days');
  });
  it('lets only an unstarted campaign be removed', () => {
    expect(canDelete({ started: 0 })).toBe(true);
    expect(canDelete({ started: 3 })).toBe(false);
  });
  it('says what the server answered', () => {
    const e = Object.assign(new Error('raw'), { code: 'campaign_in_use' });
    expect(campaignMessage(e)).toMatch(/turn it off/i);
    expect(campaignMessage(Object.assign(new Error('Server words.'), { code: 'other' }))).toBe('Server words.');
    expect(campaignMessage('boom')).toMatch(/Nothing was changed/);
  });
});

describe('the form', () => {
  const ok: Form = { name: 'Import trial', title: 'Your first month is on us', body: '', trigger: 'EMOTE_IMPORT', reward: 'SUBSCRIPTION_DAYS', days: '30', autoRenew: false, repeat: 'ONCE', enabled: false, starts: '2026-12-06T12:00', ends: '', note: '' };
  it('has no mistakes when filled in', () => {
    expect(problems(ok)).toEqual({});
  });
  it('checks the lengths', () => {
    expect(Object.keys(problems({ ...ok, name: ' ', title: '' }))).toEqual(['name', 'title']);
    expect(problems({ ...ok, name: 'x'.repeat(81) }).name).toBeDefined();
    expect(problems({ ...ok, body: 'x'.repeat(300) }).body).toBeUndefined();
    expect(problems({ ...ok, body: 'x'.repeat(301) }).body).toBeDefined();
    expect(problems({ ...ok, note: 'x'.repeat(201) }).note).toBeDefined();
  });
  it('takes 1 to 1.000 trial days', () => {
    for (const d of ['0', '1001', '', 'abc', '1,5']) expect(problems({ ...ok, days: d }).days, d).toBeDefined();
    for (const d of ['1', '1000', '1.000']) expect(problems({ ...ok, days: d }).days, d).toBeUndefined();
    expect(parseDays('1.000')).toBe(1000);
    expect(parseDays('')).toBeNull();
  });
  it('takes 1 to 730 days for a trial with a card, and keeps an older longer one', () => {
    const trial = { ...ok, reward: 'SUBSCRIPTION_TRIAL' };
    expect(problems({ ...trial, days: '730' }).days).toBeUndefined();
    expect(problems({ ...trial, days: '731' }).days).toBe('Enter 1 to 730 days.');
    // Moving to Stripe is always a trial, whatever the reward field says.
    expect(problems({ ...ok, trigger: 'PROVIDER_MOVE', days: '731' }).days).toBeDefined();
    const saved = { reward: 'SUBSCRIPTION_TRIAL', trialDays: 900 };
    expect(problems({ ...trial, days: '900' }, saved).days).toBeUndefined();
    expect(problems({ ...trial, days: '901' }, saved).days).toBeDefined();
    expect(problems({ ...trial, days: '900' }, { ...saved, reward: 'SUBSCRIPTION_DAYS' }).days).toBeDefined();
  });
  it('wants the end after the start', () => {
    expect(problems({ ...ok, ends: '2026-12-06T12:00' }).ends).toBeDefined();
    expect(problems({ ...ok, ends: '2026-12-07T12:00' }).ends).toBeUndefined();
    expect(problems({ ...ok, starts: '', ends: '2026-12-07T12:00' }).ends).toBeUndefined();
  });
});

describe('the reward (ADR 0081)', () => {
  it('days by default; a Polar trial says whether it renews', () => {
    expect(rewardOf('SUBSCRIPTION_DAYS').label).toBe('Free days, given at once');
    expect(rewardOf('anything else').value).toBe('SUBSCRIPTION_DAYS');
    expect(isTrialReward('SUBSCRIPTION_TRIAL')).toBe(true);
    expect(isTrialReward('SUBSCRIPTION_DAYS')).toBe(false);
    expect(rewardSub({ reward: 'SUBSCRIPTION_DAYS', autoRenew: true })).toBe('Given at once');
    expect(rewardSub({ reward: 'SUBSCRIPTION_TRIAL', autoRenew: true })).toBe('Trial, renews');
    expect(rewardSub({ reward: 'SUBSCRIPTION_TRIAL', autoRenew: false })).toBe('Trial, no renewal');
  });
});

describe('how often a campaign can be claimed (ADR 0086)', () => {
  it('the move campaign is always a trial with a card', () => {
    expect(rewardFor('PROVIDER_MOVE', 'SUBSCRIPTION_DAYS')).toBe('SUBSCRIPTION_TRIAL');
    expect(rewardFor('EMOTE_IMPORT', 'SUBSCRIPTION_DAYS')).toBe('SUBSCRIPTION_DAYS');
    expect(repeatsFor('PROVIDER_MOVE')).toHaveLength(1);
  });

  it('per platform linked only for trigger rules; an import is once', () => {
    expect(repeatsFor('RULES').map((r) => r.value)).toEqual(['ONCE', 'PER_TRIGGER']);
    expect(repeatsFor('EMOTE_IMPORT').map((r) => r.value)).toEqual(['ONCE']);
    expect(repeatFor('RULES', 'PER_TRIGGER')).toBe('PER_TRIGGER');
    expect(repeatFor('EMOTE_IMPORT', 'PER_TRIGGER')).toBe('ONCE');
    expect(repeatFor('RULES', 'nonsense')).toBe('ONCE');
    expect(campaignMessage(Object.assign(new Error('x'), { code: 'bad_repeat' }))).toMatch(/once per platform linked/);
  });
});
