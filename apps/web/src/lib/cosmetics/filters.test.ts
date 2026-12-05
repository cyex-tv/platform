import { describe, expect, it } from 'vitest';
import { NO_FILTER, badgeFacts, countOf, hueOf, huesOf, monthLabel, monthsOf, paintFacts, paintHues, passes, toggled, type Filter } from './filters';

// Noon, so the day is the same in every time zone the tests run in.
const at = (day: string) => `${day}T12:00:00.000Z`;
const paint = (over: Record<string, unknown> = {}) => ({ kind: 'LINEAR_GRADIENT', color: null, stops: [], image: null, createdAt: at('2026-11-17'), ...over });
const stops = (...c: string[]) => c.map((color) => ({ color }));

describe('colour families', () => {
  it.each([
    ['#FF0000', 'red'], ['#FF7A45', 'orange'], ['#FFB020', 'orange'], ['#F5D90A', 'yellow'], ['#3DDC97', 'green'], ['#12A594', 'teal'],
    ['#3BA7FF', 'blue'], ['#7B61FF', 'blue'], ['#8F5BFF', 'purple'], ['#FF3D7F', 'pink'], ['#FFFFFF', 'white'], ['#000', 'black'], ['#808080', 'grey'],
  ])('%s is %s', (hex, hue) => expect(hueOf(hex)).toBe(hue));

  it('ignores what is not a colour, and a colour you cannot see', () => {
    expect(hueOf('red')).toBeNull();
    expect(hueOf(null)).toBeNull();
    expect(hueOf('#FF000008')).toBeNull();
    expect(hueOf('#FF000099')).toBe('red');
  });

  it('a gradient has the families of its stops, an image paint its one colour', () => {
    expect(paintHues(paint({ stops: stops('#FF7A45', '#FF3D7F', '#8F5BFF') }))).toEqual(['orange', 'purple', 'pink']);
    expect(paintHues(paint({ kind: 'IMAGE', color: '#3BA7FF', stops: stops('#FF0000') }))).toEqual(['blue']);
    expect(paintHues(paint())).toEqual([]);
  });
});

describe('what a cosmetic is', () => {
  it('a paint has its colours, its release day and whether its picture moves', () => {
    expect(paintFacts(paint({ stops: stops('#FF0000', '#3BA7FF'), createdAt: at('2026-10-03') }))).toEqual({ hues: ['red', 'blue'], day: '2026-10-03', animated: false });
    expect(paintFacts(paint({ kind: 'IMAGE', color: '#FF7A45', image: { animated: true } })).animated).toBe(true);
    // Only a picture paint moves: a gradient with a leftover picture doesn't.
    expect(paintFacts(paint({ image: { animated: true } })).animated).toBe(false);
  });

  it('a badge has no colours', () => {
    expect(badgeFacts({ image: { animated: true }, createdAt: at('2026-09-02') })).toEqual({ hues: [], day: '2026-09-02', animated: true });
    expect(badgeFacts({ image: null, createdAt: 'not a date' })).toEqual({ hues: [], day: '', animated: false });
  });
});

describe('filtering', () => {
  const red = paintFacts(paint({ stops: stops('#FF0000'), createdAt: at('2026-11-17') }));
  const blue = paintFacts(paint({ stops: stops('#3BA7FF', '#7B61FF'), createdAt: at('2026-10-03') }));
  const moving = paintFacts(paint({ kind: 'IMAGE', color: '#FF0000', image: { animated: true }, createdAt: at('2026-09-20') }));
  const all = [red, blue, moving];
  const pass = (f: Partial<Filter>) => all.map((x) => passes(x, { ...NO_FILTER, ...f }));

  it('offers the colours and months the list has', () => {
    expect(huesOf(all)).toEqual(['red', 'blue']);
    expect(monthsOf(all)).toEqual(['2026-11', '2026-10', '2026-09']);
    expect(monthLabel('2026-11')).toBe('2026/11');
  });

  it('widens with more colours and narrows with the other filters', () => {
    expect(pass({})).toEqual([true, true, true]);
    expect(pass({ hues: new Set(['red']) })).toEqual([true, false, true]);
    expect(pass({ hues: new Set(['red', 'blue']) })).toEqual([true, true, true]);
    expect(pass({ hues: new Set(['red']), animated: true })).toEqual([false, false, true]);
    expect(pass({ animated: true, month: '2026-11' })).toEqual([false, false, false]);
  });

  it('takes one month, or the timeframe once that is on', () => {
    expect(pass({ month: '2026-10' })).toEqual([false, true, false]);
    const range = { from: '2026-09-20', to: '2026-10-03' };
    // Off: the range rests. On: the month rests, and both ends count.
    expect(pass({ range })).toEqual([true, true, true]);
    expect(pass({ timeframe: true, month: '2026-11', range })).toEqual([false, true, true]);
    expect(pass({ timeframe: true, range: { from: '2026-10-04', to: null } })).toEqual([true, false, false]);
    expect(pass({ timeframe: true, range: { from: null, to: '2026-09-30' } })).toEqual([false, false, true]);
    expect(pass({ timeframe: true })).toEqual([true, true, true]);
  });

  it('counts the filters that are set', () => {
    expect(countOf(NO_FILTER)).toBe(0);
    expect(countOf({ ...NO_FILTER, timeframe: true })).toBe(0);
    expect(countOf({ ...NO_FILTER, hues: new Set(['red', 'blue']), month: '2026-11', animated: true })).toBe(3);
    expect(countOf({ ...NO_FILTER, timeframe: true, month: '2026-11' })).toBe(0);
  });

  it('toggles a colour', () => {
    expect([...toggled(new Set(['red']), 'blue')]).toEqual(['red', 'blue']);
    expect([...toggled(new Set(['red']), 'red')]).toEqual([]);
  });
});
