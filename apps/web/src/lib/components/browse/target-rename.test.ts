import { describe, expect, it } from 'vitest';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { target, type TargetSet } from './target.svelte';

const set = (id: string, name: string): TargetSet => ({
  id, name, capacity: 10, slotsUsed: 0, held: new SvelteSet(), slots: new SvelteSet(), items: new SvelteMap(), active: false,
  ownerId: 'me', ownerName: 'me', mine: true, channels: []
});

describe('target.rename', () => {
  it('gives the rail a renamed set’s new name and leaves the others alone', () => {
    target.sets = [set('a', 'Main'), set('b', 'Spare')];
    target.rename('a', 'Main 2');
    expect(target.byId('a')?.name).toBe('Main 2');
    expect(target.byId('b')?.name).toBe('Spare');
    target.rename('missing', 'X');
    expect(target.sets.map((s) => s.name)).toEqual(['Main 2', 'Spare']);
  });
});
