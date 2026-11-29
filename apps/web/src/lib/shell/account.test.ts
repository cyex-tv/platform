// The account menu's places (2026/11/22): Account (with Editors) is a tab on your profile; the
// Settings row covers only /me/settings.
import { describe, expect, it } from 'vitest';
import { SETTINGS, activeEmotesHref, menuLinks } from './account';

describe('account menu links', () => {
  it('lists Cosmetics, Active emotes and Account', () => {
    const links = menuLinks('a1');
    expect(links.map((l) => l.label)).toEqual(['Cosmetics', 'Active emotes', 'Account']);
    const account = links.find((l) => l.label === 'Account')!;
    expect(account.href).toBe('/users/a1?s=account');
    expect(account.match('/users/a1', new URLSearchParams('s=account'))).toBe(true);
    expect(account.match('/users/a1', new URLSearchParams('s=editors'))).toBe(true);
    expect(account.match('/users/a1', new URLSearchParams('s=sets'))).toBe(false);
  });

  it('sends Active emotes to the one active set, else to the Emote sets tab', () => {
    expect(activeEmotesHref('a1', ['s1'])).toBe('/sets/s1');
    // Twitch and Kick showing the same set, and channels with none, still count as one.
    expect(activeEmotesHref('a1', ['s1', 's1', null])).toBe('/sets/s1');
    expect(activeEmotesHref('a1', ['s 1'])).toBe('/sets/s%201');
    // Different sets per platform, none, or not loaded yet: the sets tab.
    expect(activeEmotesHref('a1', ['s1', 's2'])).toBe('/users/a1?s=sets');
    expect(activeEmotesHref('a1', [null])).toBe('/users/a1?s=sets');
    expect(activeEmotesHref('a1', [])).toBe('/users/a1?s=sets');
    expect(activeEmotesHref('a1')).toBe('/users/a1?s=sets');
    expect(activeEmotesHref('a1', null)).toBe('/users/a1?s=sets');
  });

  it('marks Active emotes on its set page or the sets tab', () => {
    const one = menuLinks('a1', ['s1']).find((l) => l.label === 'Active emotes')!;
    expect(one.match('/sets/s1')).toBe(true);
    expect(one.match('/sets/s2')).toBe(false);
    const none = menuLinks('a1').find((l) => l.label === 'Active emotes')!;
    expect(none.match('/users/a1', new URLSearchParams('s=sets'))).toBe(true);
  });

  it('marks Settings on /me/settings pages only', () => {
    expect(SETTINGS.href).toBe('/me/settings');
    expect(SETTINGS.match('/me/settings/appearance')).toBe(true);
    expect(SETTINGS.match('/me/editors')).toBe(false);
    expect(SETTINGS.match('/me/account')).toBe(false);
  });
});
