import { describe, expect, it } from 'vitest';
import { recipientLogin, shownLogin } from './shown-login';

describe('the login shown for a person', () => {
  it('is sent with its platform', () => {
    expect(shownLogin({ platform: 'KICK', login: 'ann' })).toEqual({ platform: 'KICK', login: 'ann' });
    expect(recipientLogin({ platform: 'TWITCH', login: ' ann ' })).toEqual({ recipientPlatform: 'TWITCH', recipientLogin: 'ann' });
  });

  it('is left out when there is none that can be checked', () => {
    for (const p of [null, undefined, {}, { platform: 'TWITCH', login: '' }, { platform: '', login: 'ann' }, { platform: 'DISCORD', login: 'ann' }, { login: 'ann' }]) {
      expect(shownLogin(p)).toBeNull();
      expect(recipientLogin(p)).toEqual({});
    }
  });
});
