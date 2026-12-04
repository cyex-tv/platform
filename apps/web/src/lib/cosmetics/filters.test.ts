import { describe, expect, it } from 'vitest';
import { BADGE_OPTIONS, PAINT_OPTIONS, badgeFacts, hueOf, offered, paintFacts, paintHues, passes, toggled } from './filters';

const held = { locked: false, reward: false };
const paint = (over: Record<string, unknown> = {}) => ({ kind: 'LINEAR_GRADIENT', color: null, stops: [], shadows: [], image: null, requiresSubscription: false, ...over });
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
  it('a paint is solid, a gradient or an image, with its effects and how it is held', () => {
    expect([...paintFacts(paint({ color: '#FF0000', stops: stops('#FF0000') }), held)]).toEqual(['red', 'solid', 'usable']);
    const g = paintFacts(paint({ stops: stops('#FF0000', '#3BA7FF'), shadows: [{}], requiresSubscription: true }), { locked: true, reward: true });
    expect([...g]).toEqual(['red', 'blue', 'gradient', 'shadow', 'locked', 'subscriber', 'reward']);
    expect(paintFacts(paint({ kind: 'IMAGE', color: '#FF7A45', image: { animated: true } }), held).has('animated')).toBe(true);
    expect(paintFacts(paint({ kind: 'IMAGE', image: { animated: false } }), held).has('image')).toBe(true);
  });

  it('a badge moves or stands still', () => {
    expect([...badgeFacts({ image: { animated: true } }, held)]).toEqual(['animated', 'usable']);
    expect([...badgeFacts({ image: null }, { locked: true, reward: false })]).toEqual(['still', 'locked']);
  });
});

describe('filtering', () => {
  const red = paintFacts(paint({ stops: stops('#FF0000') }), held);
  const blue = paintFacts(paint({ stops: stops('#3BA7FF', '#7B61FF'), shadows: [{}] }), held);
  const both = paintFacts(paint({ stops: stops('#FF0000', '#3BA7FF') }), { locked: true, reward: false });
  const all = [red, blue, both];

  it('offers only what would change the list, and keeps what is picked', () => {
    expect(offered(PAINT_OPTIONS, all, new Set()).map((o) => o.id)).toEqual(['red', 'blue', 'solid', 'gradient', 'shadow', 'usable', 'locked']);
    expect(offered(PAINT_OPTIONS, [red], new Set())).toEqual([]);
    expect(offered(PAINT_OPTIONS, [red], new Set(['pink'])).map((o) => o.id)).toEqual(['pink']);
    expect(offered(BADGE_OPTIONS, [badgeFacts({}, held), badgeFacts({ image: { animated: true } }, held)], new Set()).map((o) => o.id)).toEqual(['animated', 'still']);
  });

  it('widens inside a group and narrows across groups', () => {
    const pass = (...ids: string[]) => all.map((f) => passes(PAINT_OPTIONS, f, new Set(ids)));
    expect(pass()).toEqual([true, true, true]);
    expect(pass('red')).toEqual([true, false, true]);
    expect(pass('red', 'blue')).toEqual([true, true, true]);
    expect(pass('red', 'gradient')).toEqual([false, false, true]);
    expect(pass('blue', 'shadow', 'usable')).toEqual([false, true, false]);
  });

  it('toggles a pick', () => {
    expect([...toggled(new Set(['red']), 'blue')]).toEqual(['red', 'blue']);
    expect([...toggled(new Set(['red']), 'red')]).toEqual([]);
  });
});
