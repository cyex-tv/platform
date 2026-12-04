import { describe, expect, it } from 'vitest';
import { clickIntent, equipQuestion, facts, kindLine, shopItemFor } from './preview';

const plain = (s: string) => s.replace(/[⁨⁩]/g, '');

describe('clickIntent', () => {
  it('equips on your own profile, asks for another account you edit, previews for everyone else', () => {
    expect(clickIntent({ mine: true, editor: false, locked: false })).toBe('equip');
    expect(clickIntent({ mine: false, editor: true, locked: false })).toBe('confirm');
    expect(clickIntent({ mine: false, editor: false, locked: false })).toBe('preview');
  });
  it('never equips a locked one, whoever looks', () => {
    expect(clickIntent({ mine: true, editor: false, locked: true })).toBe('preview');
    expect(clickIntent({ mine: false, editor: true, locked: true })).toBe('preview');
  });
});

describe('equipQuestion', () => {
  it('names whose paint or badge changes', () => {
    expect(plain(equipQuestion('lumen_fox', 'paint', 'Aurora'))).toBe('Set lumen_fox’s paint to Aurora?');
    expect(plain(equipQuestion('lumen_fox', 'badge', null))).toBe('Remove lumen_fox’s badge?');
  });
  it('copes with a missing name and strips direction marks', () => {
    expect(equipQuestion('', 'paint', 'Aurora')).toBe('Set their paint to Aurora?');
    expect(equipQuestion('a‮b', 'badge', 'x‮y')).not.toMatch(/‮/);
  });
});

describe('facts', () => {
  const base = { kind: 'paint' as const, owner: 'lumen_fox', mine: false };
  it('says only that it is worn in the public view', () => {
    const rows = facts({ ...base, how: 'public' });
    expect(rows).toHaveLength(1);
    expect(rows[0].label).toBe('Worn');
  });
  it('never mentions rewards in the public view', () => {
    expect(facts({ ...base, how: 'public', reward: true }).map((r) => r.label)).toEqual(['Worn']);
  });
  it('shows owned, reward and locked states to whoever manages the account', () => {
    expect(facts({ ...base, how: 'owned', reward: true }).map((r) => r.label)).toEqual(['Worn', 'From']);
    const locked = facts({ ...base, how: 'owned', locked: true, mine: true });
    expect(locked.map((r) => r.label)).toEqual(['Worn', 'Locked']);
    expect(locked[1].value).toMatch(/You keep it/);
  });
});

describe('kindLine', () => {
  it('names the paint kind', () => {
    expect(kindLine('badge')).toBe('Badge');
    expect(kindLine('paint', 'RADIAL_GRADIENT')).toBe('Paint, radial gradient');
    expect(kindLine('paint')).toBe('Paint');
  });
});

describe('shopItemFor', () => {
  const item = (id: string, over = {}) => ({ id, name: id, available: true, priceCents: 499, currency: 'EUR', badges: [], paints: [], ...over });
  it('finds the first item on sale that holds the cosmetic, with its price and address', () => {
    const items = [item('gone', { available: false, paints: [{ id: 'P1' }] }), item('bundle', { paints: [{ id: 'P1' }] })];
    expect(shopItemFor(items, 'paint', 'P1')).toEqual({ id: 'bundle', name: 'bundle', price: '4,99 €', href: '/shop?item=bundle' });
  });
  it('is null when nothing sells it, or only a cosmetic of the other kind', () => {
    expect(shopItemFor([item('a', { badges: [{ id: 'P1' }] })], 'paint', 'P1')).toBeNull();
    expect(shopItemFor([], 'badge', 'B1')).toBeNull();
  });
});
