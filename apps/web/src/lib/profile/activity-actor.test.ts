import { describe, expect, it } from 'vitest';

import { namesActor } from './activity-view';

const me = { id: 'me', displayName: 'lumen_fox' };
const nora = { id: 'nora', displayName: 'Nora' };

describe('namesActor ("by <name>" on an activity line)', () => {
  it('names whoever did it, the account itself included', () => {
    expect(namesActor({ kind: 'added', actor: me, editor: null })).toBe(true);
    expect(namesActor({ kind: 'cosmetics', actor: nora, editor: null })).toBe(true);
  });
  it('has nobody to name without an actor', () => {
    expect(namesActor({ kind: 'added', actor: null, editor: null })).toBe(false);
  });
  it('does not name an editor who removed themselves', () => {
    expect(namesActor({ kind: 'editorRemoved', actor: nora, editor: nora })).toBe(false);
    expect(namesActor({ kind: 'editorRemoved', actor: me, editor: nora })).toBe(true);
  });
});
