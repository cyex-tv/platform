import { describe, expect, it } from 'vitest';
import { iconOf, isRemoval, sentence, type LifecycleLine } from './lifecycle';

const line = (over: Partial<LifecycleLine>): LifecycleLine => ({ id: 'L', kind: 'UPLOADED', at: '2026-11-20T10:00:00Z', ...over });

describe('emote lifecycle lines', () => {
  it('says what happened in plain words', () => {
    expect(sentence(line({ kind: 'UPLOADED' }))).toBe('Uploaded');
    expect(sentence(line({ kind: 'APPROVED' }))).toBe('Approved for the public listing');
    expect(sentence(line({ kind: 'PERSONAL_DENIED' }))).toBe('Denied for personal use');
    expect(sentence(line({ kind: 'VISIBILITY_CHANGED', detail: 'PRIVATE' }))).toBe('Made private');
    expect(sentence(line({ kind: 'RENAMED', detail: 'b', previous: 'a' }))).toBe('Renamed from a to b');
    expect(sentence(line({ kind: 'RETAGGED', detail: 'cat, dance' }))).toBe('Tags changed to cat, dance');
    expect(sentence(line({ kind: 'RETAGGED', detail: '' }))).toBe('Tags removed');
    expect(sentence(line({ kind: 'TRANSFERRED', detail: 'nora' }))).toBe('Transferred to nora');
    expect(sentence(line({ kind: 'TAKEN_DOWN' }))).toBe('Taken down');
    expect(sentence(line({ kind: 'RESTORED' }))).toBe('Restored');
  });

  it('marks removals and picks an icon for every kind', () => {
    expect(isRemoval('DELETED')).toBe(true);
    expect(isRemoval('APPROVED')).toBe(false);
    expect(iconOf('DELETED')).toBe('trash');
    expect(iconOf('UPLOADED')).toBe('upload');
  });
});
