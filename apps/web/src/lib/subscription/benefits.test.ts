// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { count } from '$lib/format';
import { SLOTS_STEP } from '$lib/sets/capacity';
import { BENEFITS } from './benefits';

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
    expect(emotes.text).toContain(`${count(SLOTS_STEP)} more emote slots`);
    expect(BENEFITS.some((b) => /larger personal/i.test(b.title))).toBe(false);
  });
});
