// A list that couldn't be read is not an empty list: each panel in Settings → Account (and a channel's
// webhooks) says it couldn't load, why, and has Try again.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import { ApiError } from '$lib/api';
import ApiTokenPanel from './ApiTokenPanel.svelte';
import ChannelWebhooks from './ChannelWebhooks.svelte';
import ConnectedApps from './ConnectedApps.svelte';
import DeveloperAppsPanel from './DeveloperAppsPanel.svelte';
import DeveloperKeysPanel from './DeveloperKeysPanel.svelte';
import IssuedTokens from './IssuedTokens.svelte';

const REASON = 'Too many requests. Try again in a moment.';
let down = true;

type Case = { name: string; panel: Component<any>; props?: Record<string, unknown>; open?: string; what: string; answer: Record<string, unknown>; empty: string | null; full: string };
const at = '2026-12-01T12:00:00Z';
const CASES: Case[] = [
  {
    name: 'connected apps', panel: ConnectedApps, what: 'connected apps', empty: 'No apps are signed in.', full: 'Stream helper',
    answer: { mySessions: [{ id: 'S3', kind: 'APP', device: 'Stream helper', createdAt: at, lastSeenAt: at, expiresAt: at, current: false, appClientId: null }] },
  },
  {
    name: 'API keys', panel: DeveloperKeysPanel, what: 'API keys', empty: 'No API keys yet.', full: 'chat-bot',
    answer: { myApiKeys: [{ id: 'K1', name: 'chat-bot', prefix: 'cyex_k1', createdAt: at, lastUsedAt: null, usage: [] }] },
  },
  {
    name: 'registered apps', panel: DeveloperAppsPanel, what: 'your apps', empty: 'No apps yet.', full: 'My overlay',
    answer: { myApps: [{ id: 'A1', clientId: 'cyex_app_abc', name: 'My overlay', description: null, homepage: null, scopes: [], deviceSignIn: true, redirectPath: null, redirectUris: [], createdAt: at, updatedAt: at, revokedAt: null, revokedReason: null, blockedScopes: [] }] },
  },
  {
    name: 'the API token', panel: ApiTokenPanel, what: 'your API token', empty: 'None', full: 'New token',
    answer: { myConsoleToken: { id: 'S9', createdAt: at, expiresAt: '2099-01-01T12:00:00Z' }, myIssuedTokens: [] },
  },
  {
    name: 'tokens from staff', panel: IssuedTokens, what: 'tokens from staff', empty: null, full: 'Raid bot',
    answer: { myIssuedTokens: [{ id: 'T1', name: 'Raid bot', createdAt: at, expiresAt: null, expired: false, revealedAt: at, lastUsedAt: null, createdById: null }] },
  },
  {
    name: 'webhooks', panel: ChannelWebhooks, props: { platform: 'TWITCH', id: '1', key: 'k' }, open: 'Manage', what: 'webhooks', empty: 'No webhooks yet.', full: 'https://example.com/hook',
    answer: { channelWebhooks: [{ id: 'W1', url: 'https://example.com/hook', events: ['SET_EMOTE_ADDED'], enabled: true, failures: 0, disabledReason: null, createdAt: at, lastDeliveryAt: null }] },
  },
];

beforeEach(() => {
  down = true;
  gql.mockReset();
});

describe('a list that couldn’t be read', () => {
  it.each(CASES)('says so instead of showing none: $name', async ({ panel, props, open, what, answer, empty, full }) => {
    gql.mockImplementation(async () => {
      if (down) throw new ApiError(REASON, 'rate_limited');
      return answer;
    });
    const user = userEvent.setup();
    const { container } = render(panel, props ?? {});
    if (open) await user.click(screen.getByRole('button', { name: open }));
    const alert = (await screen.findAllByRole('alert')).find((a) => a.textContent?.includes(`Couldn’t load ${what}`))!;
    expect(alert.textContent).toContain(REASON);
    if (empty) expect(container.textContent).not.toContain(empty);
    // Nothing that would need the list: no count, no form that adds to it.
    expect(container.textContent).not.toMatch(/0\/\d|0 of \d/);
    expect(within(container as HTMLElement).queryByRole('button', { name: /^(Create|Register|Add)/ })).toBeNull();

    down = false;
    await user.click(within(alert).getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(container.textContent).toContain(full));
    expect(container.textContent).not.toContain(`Couldn’t load ${what}`);
  });

  it('still says there are none when there are none', async () => {
    gql.mockResolvedValue({ mySessions: [] });
    render(ConnectedApps);
    expect(await screen.findByText('No apps are signed in.')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });
});
