import { expect, it } from 'vitest';
import { totals, type Book } from './usage';

it('separates UTC days and keeps two different emotes with the same alias apart', () => {
  const book: Book = { enabled:true, last:0, days: [
    { day:0, hits:[{ id:'1', name:'Old', count:100 }] },
    { day:1, hits:[{ id:'1', name:'One', count:3 }] },
    { day:24, hits:[{ id:'1', name:'Alias', count:2 }] },
    { day:30, hits:[{ id:'1', name:'New', count:5 },{ id:'2', name:'New', count:1 }] },
  ] };
  const week = totals(book, 7, 30 * 86400000);
  expect(week.total).toBe(8);
  expect(week.ranked).toEqual([{id:'1',name:'New',count:7},{id:'2',name:'New',count:1}]);
  expect(week.daily.map((d) => d.count)).toEqual([2,0,0,0,0,0,6]);
  expect(totals(book, 30, 30 * 86400000).total).toBe(11);
});
