// A paste past a field's maxlength is cut by the browser; the admin frame says so.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { toasts } from '$lib/tool/notices.svelte';
import Layout from './+layout.svelte';

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin'), params: {}, route: { id: '/' } } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: vi.fn(async () => ({})), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({
  ...(await orig<typeof import('$lib/tool/session.svelte')>()),
  session: { me: { id: 'A1', permissions: [], roles: [] }, known: true },
  isAdmin: () => true,
  can: () => false,
}));

const paste = (el: Element, text: string) => fireEvent.paste(el, { clipboardData: { getData: () => text } });

describe('admin paste limit', () => {
  it('names the cut when a paste is longer than the field takes, and stays quiet when it fits', async () => {
    render(Layout, { children: createRawSnippet(() => ({ render: () => '<div><input aria-label="Name" maxlength="5" /><input aria-label="Free" /></div>' })) });
    toasts.length = 0;
    await paste(await screen.findByLabelText('Free'), 'x'.repeat(500));
    await paste(screen.getByLabelText('Name'), 'abcde');
    expect(toasts).toHaveLength(0);
    await paste(screen.getByLabelText('Name'), 'abcdefgh');
    expect(toasts.map((t) => t.text)).toEqual(['This field takes 5 characters, so 3 of what you pasted was left out.']);
  });
});
