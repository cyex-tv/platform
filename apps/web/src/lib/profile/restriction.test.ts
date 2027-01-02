// The countdown's words and pace, and the sign-in page's `?restricted=`, which anyone can write.
import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import { countdownText, endTime, nextChange, signInRestriction } from './restriction';
import RestrictionNotice from './RestrictionNotice.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));

const S = 1000;
const M = 60 * S;
const H = 60 * M;
const D = 24 * H;
const NOW = Date.parse('2027-01-02T12:00:00Z');
const read = (query: string) => signInRestriction(new URLSearchParams(query), NOW);

describe('countdown words', () => {
  it('days and hours, hours and minutes, minutes, then seconds', () => {
    expect(countdownText(2 * D + 5 * H + 59 * M)).toBe('2 days, 5 hours left');
    expect(countdownText(D)).toBe('1 day left');
    expect(countdownText(H + M)).toBe('1 hour, 1 minute left');
    expect(countdownText(59 * M + 59 * S)).toBe('59 minutes left');
    expect(countdownText(59 * S + 999)).toBe('59 seconds left');
    expect(countdownText(1)).toBe('1 second left');
  });
  it('ticks only when the words change, and never past the end', () => {
    expect(nextChange(2 * D + 30 * M)).toBe(30 * M + 1);
    expect(nextChange(5 * M + 20 * S)).toBe(20 * S + 1);
    expect(nextChange(30 * S + 400)).toBe(401);
    expect(nextChange(1)).toBe(1);
  });
});

describe('?restricted=', () => {
  it('takes what the API sends', () => {
    expect(read('restricted=2027-01-03T18:05:00Z')).toEqual({ kind: 'until', at: Date.parse('2027-01-03T18:05:00Z') });
    expect(read('restricted=indefinite')).toEqual({ kind: 'indefinite' });
    expect(read('restricted=2027-01-01T00:00:00Z')).toEqual({ kind: 'ended' });
  });
  it.each([
    '',
    'restricted=',
    'restricted',
    'restricted=<script>alert(1)</script>',
    'restricted=Indefinite',
    'restricted=indefinite%20',
    'restricted=9999-12-31T23:59:59Z',
    'restricted=2040-01-01T00:00:00Z',
    'restricted=1970-01-01T00:00:00Z',
    'restricted=2027-02-30T00:00:00Z',
    'restricted=2027-13-01T00:00:00Z',
    'restricted=2027-01-03',
    'restricted=2027-01-03T18:05:00Z%0A',
    'restricted=2027-01-03T18:05:00Z<b>',
    'restricted=Your account was hacked, call this number',
    'restricted=indefinite&restricted=indefinite',
    'restricted=2027-01-03T18:05:00Z&restricted=indefinite',
  ])('shows nothing for %s', (query) => {
    expect(read(query)).toBeNull();
  });
});

describe('the sign-in notice from the server', () => {
  it('already has the sentence and the countdown’s line, so nothing moves in the browser', () => {
    const at = Date.parse('2030-01-03T18:05:00Z');
    const text = render(RestrictionNotice, { props: { restriction: { kind: 'until', at } } }).body.replace(/<!--[\s\S]*?-->/g, '');
    expect(text).toContain(endTime(at));
    expect(text).toMatch(/<span class="left[^"]*">\u00a0<\/span>/);
  });
});
