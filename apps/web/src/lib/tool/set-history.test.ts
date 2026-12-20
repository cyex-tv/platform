import { expect, it } from 'vitest';
import { bundle } from './set-history';

const edit = (min: number, action = 'added', actorId: string | null = 'A') =>
  ({ at: new Date(min * 60000).toISOString(), actorId, action });

it('keeps independent windows per actor and verb, including the tenth minute', () => {
  const items = [edit(20), edit(19, 'removed'), edit(18, 'added', 'B'), edit(17, 'renamed'),
    edit(16, 'removed'), edit(14, 'renamed'), edit(10), edit(9)];
  expect(bundle(items).map((g) => g.map((x) => items.indexOf(x)))).toEqual([[0,6],[1,4],[2],[3,5],[7]]);
});
it('caps individual edits before grouping and never combines unknown users or restores', () => {
  expect(bundle(Array.from({length: 110}, () => edit(1)))[0]).toHaveLength(100);
  expect(bundle([edit(2,'added',null),edit(1,'added',null),edit(1,'restored'),edit(0,'restored')])).toHaveLength(4);
});
