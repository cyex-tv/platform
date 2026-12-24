// Staff-made API tokens (ADR 0091): in your account each says when it ends, is shown once and can be
// revoked; staff make one with an end or without, and never get the token.
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
const held = vi.hoisted(() => new Set<string>());
vi.mock('$lib/tool/can-any', () => ({ canAny: (...p: string[]) => p.some((x) => held.has(x)) }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql, onSignedOut: () => () => {} }));

import AccountApiTokens from '$lib/admin/AccountApiTokens.svelte';
import IssuedTokens from './IssuedTokens.svelte';
import { endOf, endText, useText } from './issued-tokens';

const token = (id: string, name: string, more = {}) => ({ id, name, createdAt: '2026-12-01T12:00:00Z', expiresAt: null, expired: false, revealedAt: null, lastUsedAt: null, createdById: null, ...more });
const calls = (op: string) => gql.mock.calls.filter((c) => String(c[0]).includes(op));

beforeEach(() => {
  held.clear();
  held.add('users.api_tokens');
  gql.mockReset();
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});

describe('a token in words', () => {
  it('says when it ends, or that it doesn’t', () => {
    expect(endText({ expiresAt: null, expired: false })).toBe('No expiry');
    expect(endText({ expiresAt: new Date(2027, 0, 31, 14, 5).toISOString(), expired: false })).toMatch(/^Expires 2027\/01\/31.*14:05$/);
    expect(endText({ expiresAt: new Date(2026, 0, 31, 14, 5).toISOString(), expired: true })).toBe('Expired 2026/01/31');
    expect(useText({ revealedAt: null, lastUsedAt: null })).toBe('Not shown yet');
    expect(useText({ revealedAt: '2026-12-01T12:00:00Z', lastUsedAt: null })).toBe('Never used');
  });

  it('never turns a missing or past date into no expiry', () => {
    expect(endOf(true, '')).toBeNull();
    expect(() => endOf(false, '')).toThrow(/Choose/);
    expect(() => endOf(false, '2020-01-01T10:00')).toThrow(/future/);
  });
});

describe('tokens from staff in your account', () => {
  it('shows nothing when there are none', async () => {
    gql.mockResolvedValue({ myIssuedTokens: [] });
    const { container } = render(IssuedTokens);
    await waitFor(() => expect(gql).toHaveBeenCalled());
    expect(container.querySelector('h3')).toBeNull();
  });

  it('shows a new one once and revokes one', async () => {
    const shown = token('T1', 'Chat bot', { revealedAt: '2026-12-23T12:00:00Z' });
    gql.mockImplementation(async (doc: unknown) => {
      const q = String(doc);
      if (q.includes('revealIssuedToken')) return { revealIssuedToken: { token: 'secret-one', issuedToken: shown } };
      if (q.includes('revokeIssuedToken')) return { revokeIssuedToken: true };
      return { myIssuedTokens: [token('T1', 'Chat bot'), token('T2', 'Old', { expired: true, expiresAt: '2026-12-02T12:00:00Z' })] };
    });
    const user = userEvent.setup();
    render(IssuedTokens);
    await screen.findByText('Chat bot');
    // The expired one can't be shown.
    await user.click(screen.getByRole('button', { name: 'Show token' }));
    expect((await screen.findByLabelText<HTMLInputElement>('Token Chat bot')).value).toBe('secret-one');
    expect(screen.queryByRole('button', { name: 'Show token' })).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Revoke Chat bot' }));
    const bubble = await screen.findAllByRole('button', { name: /^Revoke$/ });
    await user.click(bubble[bubble.length - 1]);
    await waitFor(() => expect(screen.queryByText('Chat bot')).toBeNull());
    expect(calls('revokeIssuedToken')[0][1]).toEqual({ id: 'T1' });
    expect(screen.queryByLabelText('Token Chat bot')).toBeNull();
  });
});

describe('tokens on the staff page', () => {
  it('makes one without an expiry', async () => {
    gql.mockImplementation(async (doc: unknown) =>
      String(doc).includes('createIssuedToken') ? { createIssuedToken: token('T9', 'Chat bot') } : { accountIssuedTokens: [] },
    );
    const user = userEvent.setup();
    render(AccountApiTokens, { accountId: 'A2' });
    await user.click(await screen.findByRole('button', { name: 'Create token' }));
    const dialog = document.querySelector('dialog')!;
    await user.type(dialog.querySelector('input[type="text"]')!, 'Chat bot');
    await user.click(screen.getByText('Never'));
    await user.click(dialog.querySelector('button[type="submit"]')!);
    await waitFor(() => expect(dialog.hasAttribute('open')).toBe(false));
    expect(calls('createIssuedToken')[0][1]).toEqual({ accountId: 'A2', input: { name: 'Chat bot', expiresAt: null } });
    expect(screen.getByText('No expiry')).toBeTruthy();
  });
});

describe('the staff page with a finer permission', () => {
  it('shows only what it allows', async () => {
    gql.mockResolvedValue({ accountIssuedTokens: [token('T1', 'Bot')] });
    for (const [p, make, revoke] of [['users.api_tokens_view', false, false], ['users.api_tokens_create', true, false], ['users.api_tokens_revoke', false, true]] as const) {
      held.clear();
      held.add(p);
      const { unmount } = render(AccountApiTokens, { accountId: 'A1' });
      await screen.findByText('Bot');
      expect(!!screen.queryByRole('button', { name: 'Create token' }), p).toBe(make);
      expect(!!screen.queryByRole('button', { name: /^Revoke/ }), p).toBe(revoke);
      unmount();
    }
  });
});
