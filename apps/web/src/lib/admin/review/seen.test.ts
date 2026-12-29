import { expect, it } from 'vitest';
import { seenArgs, seenInput, seenOf } from './seen';

it('keeps the name and the tags as they were when the reviewer decided', () => {
  const upload = { id: '1', name: 'pupHmm', tags: ['dog'], state: 'PENDING' };
  const seen = seenOf(upload);
  // The upload read again in its place must not change what was seen.
  upload.name = 'pupHmm2';
  upload.tags.push('late');
  expect(seen).toEqual({ id: '1', name: 'pupHmm', tags: ['dog'] });
  expect(seenInput(seen)).toEqual({ id: '1', name: 'pupHmm', tags: ['dog'] });
  expect(seenArgs(seen)).toEqual({ seenName: 'pupHmm', seenTags: ['dog'] });
  // Not known isn't the same as none: left out, only the name counts.
  expect(seenInput(seenOf({ id: '2', name: 'longBoi' }))).toEqual({ id: '2', name: 'longBoi' });
  expect(seenArgs(seenOf({ id: '2', name: 'longBoi' }))).toEqual({ seenName: 'longBoi' });
  expect(seenInput(seenOf({ id: '2', name: 'longBoi', tags: [] }))).toEqual({ id: '2', name: 'longBoi', tags: [] });
});
