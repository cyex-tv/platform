// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { DEFAULT_SLOTS } from '$lib/sets/slots';
import { benefits } from './benefits';

const BENEFITS = benefits(DEFAULT_SLOTS);

describe('what a subscription gives', () => {
  it('is four benefits, each named once', () => {
    expect(BENEFITS.map((b) => b.key)).toEqual(['emotes', 'picture', 'badge', 'paint']);
    expect(new Set(BENEFITS.map((b) => b.title)).size).toBe(4);
  });

  it('bundles the bigger personal set and the monthly emote slots into one benefit', () => {
    const emotes = BENEFITS.find((b) => b.key === 'emotes')!;
    expect(emotes.title).toBe('More room for emotes');
    expect(emotes.text).toContain('personal set');
    // The step is the one the API unlocks every subscribed month (ADR 0057).
    expect(emotes.text).toContain(`50 more emote slots`);
    // Staff can change the step (ADR 0103): the words follow.
    const other = benefits({ base: 1500, step: 100, max: 3000 })[0];
    expect([other.text.includes('100 more emote slots'), other.short]).toEqual([true, '100 more slots every month']);
    expect(BENEFITS.some((b) => /larger personal/i.test(b.title))).toBe(false);
  });
});
