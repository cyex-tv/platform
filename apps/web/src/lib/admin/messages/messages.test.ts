import { describe, expect, it } from 'vitest';
import { RECIPIENTS_MAX, addRecipients, appendOlder, fromLine, length, placesOf } from './messages';

const r = (id: string) => ({ id, name: id, avatar: null });

describe('messages to users', () => {
  it('counts trimmed code points, as the API does', () => {
    expect(length('  ab  ')).toBe(2);
    expect(length('👍👍')).toBe(2);
    expect(length('   ')).toBe(0);
  });

  it('adds each account once and refuses the 101st', () => {
    const full = Array.from({ length: RECIPIENTS_MAX }, (_, i) => r(`a${i}`));
    expect(addRecipients([r('a')], [r('a'), r('b'), r('b')]).list.map((x) => x.id)).toEqual(['a', 'b']);
    const over = addRecipients(full, [r('a0'), r('z')]);
    expect(over.list).toHaveLength(100);
    expect(over.refused).toBe(1);
  });

  it('appends an older page without repeating a row', () => {
    expect(appendOlder([{ id: '3' }, { id: '2' }], [{ id: '2' }, { id: '1' }]).map((m) => m.id)).toEqual(['3', '2', '1']);
  });

  it('names places in one order and the writer for staff', () => {
    expect(placesOf(['POPUP', 'INBOX'])).toBe('Inbox, Pop-up');
    const by = { id: '1', displayName: '\u202Eoak', avatar: null };
    expect(fromLine({ showSender: true, sentBy: by })).toBe('oak');
    expect(fromLine({ showSender: false, sentBy: by })).toBe('cyex.tv, by oak');
    expect(fromLine({ showSender: false, sentBy: null })).toBe('cyex.tv, by a deleted account');
  });
});
