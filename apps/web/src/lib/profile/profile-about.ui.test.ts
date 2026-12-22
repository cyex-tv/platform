// The profile's About panel (the Inspector profile, redesign 2026/11/21): public facts, the same
// for every viewer. Connections and Editors start collapsed and open on purpose; editors show ten
// at a time; blocks with nothing in them are left out.
import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import ProfileAbout from './ProfileAbout.svelte';
import type { PublicProfile } from './data.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(() => new Promise(() => {})), onSignedOut: () => () => {} }));

const editors = Array.from({ length: 23 }, (_, i) => ({ id: `ED${i}`, displayName: `editor_${i}`, avatar: null }));
const profile = {
  account: { id: 'A1', displayName: 'quietoak', avatar: null },
  identities: [{ platform: 'TWITCH', login: 'quietoak', displayName: 'quietoak' }],
  roles: [],
  activeSets: [
    { platform: 'TWITCH', login: 'quietoak', setId: 'S1', setName: 'Main' },
    { platform: 'KICK', login: 'oak_kick', setId: 'S2', setName: 'Kick set' },
  ],
  editors,
  createdAt: '2026-11-08T10:00:00.000Z',
} as unknown as PublicProfile;

describe('profile About panel', () => {
  it('starts with connections and editors collapsed, with their counts', () => {
    render(ProfileAbout, { accountId: 'A1', profile, });
    const conn = screen.getByRole('button', { name: /Connections/ });
    const eds = screen.getByRole('button', { name: /Editors/ });
    expect(conn.getAttribute('aria-expanded')).toBe('false');
    expect(eds.getAttribute('aria-expanded')).toBe('false');
    expect(conn.textContent).toMatch(/2/); // the Twitch login, and the Kick channel showing a set
    expect(eds.textContent).toMatch(/23/);
    expect(screen.queryByRole('list', { name: 'Editors' })).toBeNull();
  });

  it('opens connections as links to each channel, with no "Shows" line', async () => {
    const user = userEvent.setup();
    render(ProfileAbout, { accountId: 'A1', profile });
    await user.click(screen.getByRole('button', { name: /Connections/ }));
    const list = screen.getByRole('list', { name: 'Connections' });
    expect(list.querySelectorAll('li')).toHaveLength(2);
    expect(list.textContent).not.toMatch(/Shows/);
    expect(list.textContent).toMatch(/oak_kick/);
  });

  it('lists every linked connection in Twitch, Kick, Discord order; Discord is no link and shows its ID', async () => {
    const user = userEvent.setup();
    const all = {
      ...profile,
      identities: [
        { platform: 'DISCORD', login: 'quiet.oak', displayName: 'Quiet Oak', platformUserId: '80351110224678912' },
        { platform: 'KICK', login: 'oak_kick', displayName: 'OakKick', platformUserId: null },
        { platform: 'TWITCH', login: 'quietoak', displayName: 'quietoak', platformUserId: null },
      ],
      activeSets: [],
    } as unknown as PublicProfile;
    render(ProfileAbout, { accountId: 'A1', profile: all });
    const conn = screen.getByRole('button', { name: /Connections/ });
    expect(conn.textContent).toMatch(/3/);
    await user.click(conn);
    const list = screen.getByRole('list', { name: 'Connections' });
    expect(list.querySelectorAll('li')).toHaveLength(3);
    const discord = [...list.querySelectorAll('li')].find((li) => /Discord/.test(li.textContent ?? ''))!;
    expect(discord.textContent).toMatch(/quiet\.oak/);
    expect(discord.querySelector('a')).toBeNull();
    expect(discord.textContent).toMatch(/80351110224678912/);
    expect([...list.querySelectorAll('li')].map((li) => li.textContent?.match(/Twitch|Kick|Discord/)?.[0])).toEqual(['Twitch', 'Kick', 'Discord']);
    const twitch = screen.getByRole('link', { name: 'quietoak on Twitch, opens in a new tab' });
    expect(twitch.getAttribute('href')).toBe('https://www.twitch.tv/quietoak');
    expect(twitch.getAttribute('target')).toBe('_blank');
    expect(twitch.getAttribute('rel')).toBe('noopener noreferrer');
    expect(screen.getByRole('link', { name: 'oak_kick on Kick, opens in a new tab' }).getAttribute('href')).toBe('https://kick.com/oak_kick');
  });

  it('copies the Discord ID on a click and says so', async () => {
    const user = userEvent.setup();
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const withDiscord = { ...profile, identities: [{ platform: 'DISCORD', login: 'quiet.oak', displayName: 'Quiet Oak', platformUserId: '80351110224678912' }], activeSets: [] } as unknown as PublicProfile;
    render(ProfileAbout, { accountId: 'A1', profile: withDiscord });
    await user.click(screen.getByRole('button', { name: /Connections/ }));
    await user.click(screen.getByRole('button', { name: 'Copy Discord ID 80351110224678912' }));
    expect(writeText).toHaveBeenCalledWith('80351110224678912');
    expect(screen.getByRole('button', { name: /Copy Discord ID/ }).textContent).toMatch(/Copied/);
  });

  it('on your own profile lists the platforms not linked yet, in place, and not in the count', async () => {
    const user = userEvent.setup();
    const own = {
      ...profile,
      identities: [
        { platform: 'TWITCH', login: 'quietoak', displayName: 'quietoak', platformUserId: null },
        { platform: 'DISCORD', login: 'quiet.oak', displayName: 'Quiet Oak', platformUserId: '80351110224678912' },
      ],
      activeSets: [],
    } as unknown as PublicProfile;
    render(ProfileAbout, { accountId: 'A1', profile: own, mine: true });
    const conn = screen.getByRole('button', { name: /Connections/ });
    expect(conn.textContent).toMatch(/2/);
    await user.click(conn);
    const list = screen.getByRole('list', { name: 'Connections' });
    const rows = [...list.querySelectorAll('li')];
    expect(rows).toHaveLength(3);
    const link = screen.getByRole('link', { name: /Link Kick/ });
    expect(link.getAttribute('href')).toMatch(/\/v1\/auth\/kick\/login\?return_to=.*&link=true$/);
    expect(link.getAttribute('target')).toBeNull();
    expect(rows.map((r) => r.textContent?.match(/Link Kick|quietoak|quiet\.oak/)?.[0])).toEqual(['quietoak', 'Link Kick', 'quiet.oak']);
    expect(screen.queryByRole('link', { name: /Link Twitch|Link Discord/ })).toBeNull();
  });

  it('hides the link rows on someone else\'s profile', async () => {
    const user = userEvent.setup();
    render(ProfileAbout, { accountId: 'A1', profile, mine: false });
    await user.click(screen.getByRole('button', { name: /Connections/ }));
    expect(screen.queryByRole('link', { name: /^Link / })).toBeNull();
  });

  it('shows the link rows alone on your own profile when nothing is linked', async () => {
    const user = userEvent.setup();
    render(ProfileAbout, { accountId: 'A1', profile: { ...profile, identities: [], activeSets: [], editors: [] } as unknown as PublicProfile, mine: true });
    const conn = screen.getByRole('button', { name: /Connections/ });
    expect(conn.textContent).toMatch(/0/);
    await user.click(conn);
    expect(screen.getAllByRole('link', { name: /^Link / })).toHaveLength(3);
  });

  it('shows editors ten at a time', async () => {
    const user = userEvent.setup();
    render(ProfileAbout, { accountId: 'A1', profile });
    await user.click(screen.getByRole('button', { name: /Editors/ }));
    const rows = () => screen.getByRole('list', { name: 'Editors' }).querySelectorAll('li');
    expect(rows()).toHaveLength(10);
    expect(screen.getByText('Showing 10 of 23')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Show 10 more' }));
    expect(rows()).toHaveLength(20);
    await user.click(screen.getByRole('button', { name: 'Show 3 more' }));
    expect(rows()).toHaveLength(23);
  });

  it('leaves out an empty editors block', () => {
    render(ProfileAbout, { accountId: 'A1', profile: { ...profile, editors: [] } as PublicProfile });
    expect(screen.queryByRole('button', { name: /Editors/ })).toBeNull();
    expect(screen.getByRole('button', { name: /Connections/ })).toBeTruthy();
    expect(screen.queryByText('Nothing public here yet.')).toBeNull();
  });

  it('says so once when there is nothing public', () => {
    render(ProfileAbout, { accountId: 'A1', profile: { ...profile, editors: [], identities: [], activeSets: [] } as unknown as PublicProfile });
    expect(screen.getByText('Nothing public here yet.')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });
});
