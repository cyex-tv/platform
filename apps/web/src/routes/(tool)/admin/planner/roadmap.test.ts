import { expect, it } from 'vitest';
import { lines, publication, limit } from './roadmap';

it('exports only selected titles and statuses, stripping internal data', () => {
  const task = {title:' Test ',status:'doing',id:'secret',notes:'private',deadline:'2028-01-01',milestone:'internal',assigneeName:'Alex'};
  expect(publication([task])).toEqual([{title:'Test',status:'doing'}]);
  expect(publication(Array(limit+1).fill(task))).toEqual([]);
  expect(publication([{title:' ',status:'done'}, {...task,status:'secret'}])).toEqual([]);
});
it('wraps long labels without losing words or splitting surrogate pairs', () => {
  expect(lines('abc defghijk 🙂', s => s.length <= 4)).toEqual(['abc','defg','hijk','🙂']);
});
