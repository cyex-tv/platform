import { describe, expect, it } from 'vitest';
import { canChooseName, canDisconnect, isSettingsPath, movedToProfile, readMotion, settingsSummary, settingsTabs, SETTINGS_HOME } from './settings';

const one = [{ platform: 'TWITCH' }];
const two = [{ platform: 'TWITCH' }, { platform: 'KICK' }];

describe('settings', () => {
  it('lists Overview, Appearance, Profile picture, Notifications, Hidden and Billing (Account and Editors are on the profile), the current one marked', () => {
    const rows = settingsTabs('/me/settings/hidden');
    expect(rows.map((r) => r.label)).toEqual(['Overview', 'Appearance', 'Profile picture', 'Notifications', 'Hidden', 'Billing']);
    expect(rows.filter((r) => r.current).map((r) => r.label)).toEqual(['Hidden']);
  });
  it('opens /me/settings on Overview, and no other tab matches it', () => {
    expect(SETTINGS_HOME).toBe('/me/settings');
    expect(settingsTabs('/me/settings').filter((r) => r.current).map((r) => r.label)).toEqual(['Overview']);
    expect(settingsTabs('/me/settings/billing').filter((r) => r.current).map((r) => r.label)).toEqual(['Billing']);
    expect(settingsTabs('/me/settings/billing/x').filter((r) => r.current).map((r) => r.label)).toEqual(['Billing']);
  });
  it('summarises every tab with its key values, and a dash while a value is unknown', () => {
    const none = settingsSummary('a1', { light: false, motion: 'system', prefs: null, hidden: null, orders: null, platforms: [], editors: null });
    expect(none.map((c) => c.label)).toEqual(['Appearance', 'Notifications', 'Hidden', 'Billing', 'Account', 'Editors']);
    expect(none.find((c) => c.key === 'notifications')!.values.map((v) => v.value)).toEqual(['\u2014', '\u2014']);
    const all = settingsSummary('a1', {
      light: true,
      motion: 'reduce',
      prefs: [{ notify: true, toast: false }, { notify: true, toast: true }, { notify: false, toast: false }],
      hidden: { emotes: 3, creators: 1 },
      orders: 2,
      platforms: ['Twitch', 'Kick'],
      editors: 4,
    });
    const v = (k: string) => all.find((c) => c.key === k)!.values.map((x) => `${x.label}: ${x.value}`);
    expect(v('appearance')).toEqual(['Theme: Light', 'Reduced motion: On']);
    expect(v('notifications')).toEqual(['Notify: 2 of 3 on', 'Pop up: 1 of 3 on']);
    expect(v('hidden')).toEqual(['Emotes: 3', 'Creators: 1']);
    expect(v('billing')).toEqual(['Orders: 2']);
    expect(v('account')).toEqual(['Connected: Twitch, Kick']);
    expect(v('editors')).toEqual(['Editors: 4']);
    expect(all.find((c) => c.key === 'account')!.href).toBe('/users/a1?s=account');
    expect(all.find((c) => c.key === 'billing')!.href).toBe('/me/settings/billing');
  });
  it('sends the old Account and Editors addresses to the profile tabs, the hash kept', () => {
    expect(movedToProfile('/me/settings/account', 'a1')).toBe('/users/a1?s=account');
    expect(movedToProfile('/me/account', 'a1', '#conn-h')).toBe('/users/a1?s=account#conn-h');
    expect(movedToProfile('/me/editors', 'a1')).toBe('/users/a1?s=editors');
    expect(movedToProfile('/me/editors/', 'a 1')).toBe('/users/a%201?s=editors');
    // Notifications is a profile tab too: its filter and pick come along, nothing else does.
    expect(movedToProfile('/me/notifications', 'a1')).toBe('/users/a1?s=notifications');
    expect(movedToProfile('/me/notifications', 'a1', '', '?f=editors&n=N%201&x=1')).toBe('/users/a1?s=notifications&f=editors&n=N%201');
    expect(movedToProfile('/me/settings/notifications', 'a1')).toBeNull();
    for (const p of ['/me/settings', '/me/settings/appearance', '/me/settings/billing', '/me/accounts', '/me/editorsx', '/me/sets']) expect(movedToProfile(p, 'a1')).toBeNull();
  });
  it('knows which pages are Settings', () => {
    expect(isSettingsPath('/me/account')).toBe(false);
    expect(isSettingsPath('/me/editors')).toBe(false);
    expect(isSettingsPath('/me/settings/account')).toBe(false);
    expect(isSettingsPath('/me/settings')).toBe(true);
    expect(isSettingsPath('/me/settings/billing')).toBe(true);
    expect(isSettingsPath('/me/sets')).toBe(false);
    expect(isSettingsPath('/me/settingsx')).toBe(false);
  });
  it('offers the name choice and Disconnect only with more than one connection', () => {
    expect(canChooseName(one)).toBe(false);
    expect(canDisconnect(one)).toBe(false);
    expect(canChooseName(two)).toBe(true);
    expect(canDisconnect(two)).toBe(true);
  });
  it('reads the motion setting, System for anything unknown', () => {
    expect(readMotion('reduce')).toBe('reduce');
    expect(readMotion('full')).toBe('full');
    expect(readMotion(null)).toBe('system');
    expect(readMotion('yes')).toBe('system');
  });
});
