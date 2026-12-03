import { describe, expect, it } from 'vitest';
import { pictureFor, wanted } from './note-pictures';
import { describe as say, pictureOf } from './notifications';

const p = (o: object) => JSON.stringify(o);
const pic = { host: 'https://cdn.example/emotes/x', animated: false, files: [{ name: '1x.webp', width: 28, height: 28, isStatic: true }] };

describe('what a notification shows', () => {
  it('the emote for emote notifications', () => {
    expect(pictureOf('emote.approved', p({ emote_id: '123', name: 'Kappa' }))).toEqual({ kind: 'emote', id: '123' });
    expect(say('emote.rejected', p({ emote_id: '123' })).pic).toEqual({ kind: 'emote', id: '123' });
  });
  it('the other person for editor notifications', () => {
    expect(pictureOf('editor.added', p({ role: 'editor', owner_id: '7', editor_id: '8' }))).toEqual({ kind: 'person', id: '7' });
    expect(pictureOf('editor.changed', p({ role: 'owner', owner_id: '8', editor_id: '7' }))).toEqual({ kind: 'person', id: '7' });
  });
  it('the type icon otherwise, or when the payload has no usable id', () => {
    expect(pictureOf('cosmetic.granted', p({ name: 'x' }))).toBeUndefined();
    expect(pictureOf('emote.import_finished', p({ emote_id: '1' }))).toBeUndefined();
    expect(pictureOf('emote.approved', p({ emote_id: '../x' }))).toBeUndefined();
    expect(pictureOf('emote.approved', 'not json')).toBeUndefined();
    expect(say('account.instant_approval', p({ enabled: true })).pic).toBeUndefined();
  });
});

describe('what is looked up', () => {
  const notes = [
    { kind: 'emote.approved', payload: p({ emote_id: '1' }) },
    { kind: 'emote.rejected', payload: p({ emote_id: '1' }) },
    { kind: 'emote.failed', payload: p({ emote_id: '2' }) },
    { kind: 'editor.added', payload: p({ role: 'editor', owner_id: '9' }) },
    { kind: 'editor.removed', payload: p({ role: 'editor', owner_id: '10' }) },
    { kind: 'cosmetic.granted', payload: '{}' },
  ];
  it('each emote and person once', () => {
    expect(wanted(notes)).toEqual({ emotes: ['1', '2'], people: ['9', '10'] });
  });
  it('caps the people looked up', () => {
    expect(wanted(notes, 1).people).toEqual(['9']);
  });
  it('picks the picture, or none while it is not there', () => {
    const have = { emotes: { '1': pic }, people: { '9': 'https://a/x.png' } };
    expect(pictureFor({ kind: 'emote', id: '1' }, have)).toEqual({ kind: 'emote', emote: pic });
    expect(pictureFor({ kind: 'person', id: '9' }, have)).toEqual({ kind: 'person', avatar: 'https://a/x.png' });
    expect(pictureFor({ kind: 'emote', id: '2' }, have)).toBeNull();
    expect(pictureFor(undefined, have)).toBeNull();
  });
});
