import { describe, expect, it } from 'vitest';
import { canChooseName, canDisconnect, isSettingsPath, movedToProfile, readMotion, settingsAlias, settingsTabs } from './settings';

const one = [{ platform: 'TWITCH' }];
const two = [{ platform: 'TWITCH' }, { platform: 'KICK' }];

describe('settings', () => {
  it('has Account as a Settings tab, current on its own address', () => {
    expect(settingsTabs('/me/settings/account').filter((r) => r.current).map((r) => r.label)).toEqual(['Account']);
    expect(settingsTabs('').find((r) => r.label === 'Account')?.href).toBe('/me/settings/account');
  });
  it('lists Dashboard, Appearance, Profile picture, Account, Notifications, Hidden and Billing (Editors is on the profile), the current one marked', () => {
    const rows = settingsTabs('/me/settings/hidden');
    expect(rows.map((r) => r.label)).toEqual(['Dashboard', 'Appearance', 'Profile', 'Account', 'Editors', 'Notifications', 'Hidden', 'Billing']);
    expect(rows.filter((r) => r.current).map((r) => r.label)).toEqual(['Hidden']);
  });
  it('marks a tab current for itself and its sub-pages, and none for /me/settings (it redirects)', () => {
    expect(settingsTabs('/me/settings').filter((r) => r.current)).toEqual([]);
    expect(settingsTabs('/me/settings/billing').filter((r) => r.current).map((r) => r.label)).toEqual(['Billing']);
    expect(settingsTabs('/me/settings/billing/x').filter((r) => r.current).map((r) => r.label)).toEqual(['Billing']);
  });
  it('sends the old Notifications address to the profile tab; Editors is a Settings page again', () => {
    expect(movedToProfile('/me/settings/account', 'a1')).toBeNull();
    expect(movedToProfile('/me/account', 'a1', '#conn-h')).toBeNull();
    expect(movedToProfile('/me/editors', 'a1')).toBeNull();
    expect(settingsTabs('/me/settings/editors').filter((r) => r.current).map((r) => r.label)).toEqual(['Editors']);
    // Notifications is a profile tab too: its filter and pick come along, nothing else does.
    expect(movedToProfile('/me/notifications', 'a1')).toBe('/users/a1/notifications');
    expect(movedToProfile('/me/notifications', 'a1', '', '?f=editors&n=N%201&x=1')).toBe('/users/a1/notifications?f=editors&n=N%201');
    expect(movedToProfile('/me/settings/notifications', 'a1')).toBeNull();
    for (const p of ['/me/settings', '/me/settings/appearance', '/me/settings/billing', '/me/accounts', '/me/editorsx', '/me/cosmetics']) expect(movedToProfile(p, 'a1')).toBeNull();
  });
  it('opens the short /settings addresses', () => {
    expect(settingsAlias('')).toBe('/me/settings');
    expect(settingsAlias('editors')).toBe('/me/settings/editors');
    expect(settingsAlias('editors/')).toBe('/me/settings/editors');
    expect(settingsAlias('account/x')).toBe('/me/settings/account/x');
  });
  it('knows which pages are Settings', () => {
    expect(isSettingsPath('/me/account')).toBe(false);
    expect(isSettingsPath('/me/editors')).toBe(false);
    expect(isSettingsPath('/me/settings/account')).toBe(true);
    expect(isSettingsPath('/me/settings')).toBe(true);
    expect(isSettingsPath('/me/settings/billing')).toBe(true);
    expect(isSettingsPath('/me/cosmetics')).toBe(false);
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
