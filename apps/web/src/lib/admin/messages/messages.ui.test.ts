// Messages to users, staff side: each permission shows only its part, one send per confirm, a
// refused send keeps the draft, the 101st recipient is refused, people's text stays text, and
// "Show more" neither repeats nor skips.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const gql = vi.hoisted(() => vi.fn());
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/messages'), params: {}, data: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

import Page from '../../../routes/(tool)/admin/messages/+page.svelte';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import { toasts } from '$lib/tool/notices.svelte';
import ComposeMessage from './ComposeMessage.svelte';

const op = (doc: unknown) => /(?:query|mutation)\s+(\w+)/.exec(String(doc))?.[1] ?? '';
const calls = (name: string) => gql.mock.calls.filter(([doc]) => op(doc) === name).map(([, vars]) => vars);
const message = (id: string, over: object = {}) => ({
  id, tone: 'INFO', types: ['INBOX'], title: `Title ${id}`, text: `Text ${id}`, showSender: false, sentBy: { id: 'S', displayName: 'oak', avatar: null },
  createdAt: '2026-12-31T10:00:00Z', withdrawnAt: null, recipientCount: 3, seenCount: 2, ...over,
});

let list: ReturnType<typeof message>[] = [];
let older: ReturnType<typeof message>[] = [];
let send: () => Promise<unknown>;

const as = (...permissions: string[]) => {
  session.me = { id: 'ME', permissions, displayPlatform: 'TWITCH', identities: [{ platform: 'TWITCH', login: 'me', displayName: 'Mia', platformUserId: '1' }] } as unknown as typeof session.me;
};

beforeEach(() => {
  toasts.length = 0;
  list = [message('M2'), message('M1')];
  older = [];
  send = async () => ({ sendStaffMessage: message('M9', { recipientCount: 1, seenCount: 0 }) });
  gql.mockReset();
  gql.mockImplementation(async (doc: unknown, vars: { before?: string | null }) => {
    switch (op(doc)) {
      case 'StaffMessages':
        return { staffMessages: vars.before ? older : list };
      case 'StaffMessageRecipients':
        return { staffMessageRecipients: [{ account: { id: 'A1', displayName: 'nora', avatar: null }, seenAt: null }] };
      case 'SendStaffMessage':
        return send();
      case 'WithdrawStaffMessage':
        return { withdrawStaffMessage: true };
      default:
        return new Promise(() => {});
    }
  });
});

describe('the messages page by permission', () => {
  it('with only send: writes, and has no list', async () => {
    as('users.message');
    render(Page);
    expect(screen.getByRole('button', { name: /New message/ })).toBeTruthy();
    expect(screen.queryByRole('list', { name: 'Sent messages' })).toBeNull();
    await tick();
    expect(calls('StaffMessages')).toEqual([]);
  });

  it('with only view: lists, with no compose and no withdraw', async () => {
    as('users.messages_view');
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: /Title M2/ }));
    await screen.findByText('Not seen');
    expect(screen.queryByRole('button', { name: /New message/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Withdraw' })).toBeNull();
    expect(screen.queryByRole('dialog', { hidden: true })).toBeNull();
  });

  it('with only withdraw: no access', () => {
    as('users.messages_withdraw');
    render(Page);
    expect(screen.getByText('Access denied')).toBeTruthy();
    expect(gql).not.toHaveBeenCalled();
  });

  it('with view and withdraw: takes one back after asking, once', async () => {
    as('users.messages_view', 'users.messages_withdraw');
    render(Page);
    await fireEvent.click(await screen.findByRole('button', { name: /Title M2/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Withdraw' }));
    expect(calls('WithdrawStaffMessage')).toEqual([]);
    const ask = await screen.findByRole('alertdialog');
    expect(ask.textContent).toContain('disappears from every inbox, banner and pop-up.');
    const yes = within(ask).getByRole('button', { name: 'Withdraw' });
    await fireEvent.click(yes);
    await fireEvent.click(yes);
    await waitFor(() => expect(screen.getByRole('button', { name: /Title M2/ }).textContent).toContain('Withdrawn '));
    expect(calls('WithdrawStaffMessage')).toEqual([{ id: 'M2' }]);
  });
});

describe('the sent list', () => {
  it('pages by the last id without repeating or skipping, and shows text as text', async () => {
    as('users.messages_view');
    list = Array.from({ length: 50 }, (_, i) => message(`N${100 - i}`));
    list[0] = message('N100', { title: '<img src=x onerror=alert(1)>', text: '\u202Eevil<script>alert(1)</script>' });
    older = [message('N51'), message('N50'), message('N49')];
    render(Page);
    const row = await screen.findByRole('button', { name: /<img src=x/ });
    await fireEvent.click(row);
    expect(screen.getByText('evil<script>alert(1)</script>')).toBeTruthy();
    expect(document.querySelector('img[src="x"], .detail script')).toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: /Load more/ }));
    await screen.findByText('Title N49');
    expect(calls('StaffMessages')[1]).toEqual({ before: 'N51', accountId: null });
    const titles = [...screen.getByRole('list', { name: 'Sent messages' }).querySelectorAll('.title')].map((t) => t.textContent);
    expect(titles).toHaveLength(52);
    expect(new Set(titles).size).toBe(52);
    expect(screen.queryByRole('button', { name: /Load more/ })).toBeNull();
  });
});

const person = (i: number) => ({ id: `A${i}`, name: `Person ${i}`, avatar: null });
const dialog = () => screen.getByRole('dialog', { name: 'New message' });
const sendButton = () => within(dialog()).getAllByRole('button', { name: 'Send' }).find((b) => b.hasAttribute('aria-haspopup'))!;

async function write(count = 1) {
  as('users.message');
  const onsent = vi.fn();
  const r = render(ComposeMessage, { onsent });
  r.component.open(Array.from({ length: count }, (_, i) => person(i)));
  await tick();
  await fireEvent.input(screen.getByRole('textbox', { name: /Title/ }), { target: { value: '  Hello there ' } });
  await fireEvent.input(screen.getByRole('textbox', { name: /Message/ }), { target: { value: 'Line one\nLine two' } });
  return { ...r, onsent };
}
async function confirm() {
  await fireEvent.click(sendButton());
  return within(await screen.findByRole('alertdialog'));
}

describe('writing a message', () => {
  it('asks first with the count, and a double click sends once', async () => {
    let release!: () => void;
    send = () => new Promise((r) => (release = () => r({ sendStaffMessage: message('M9') })));
    const { onsent } = await write(3);
    const ask = await confirm();
    expect(calls('SendStaffMessage')).toEqual([]);
    expect(screen.getByRole('alertdialog').textContent).toContain('3 accounts get it');
    const yes = ask.getByRole('button', { name: 'Send' });
    const button = sendButton();
    await fireEvent.click(yes);
    await fireEvent.click(yes);
    await fireEvent.click(button);
    expect(calls('SendStaffMessage')).toEqual([{ input: { accountIds: ['A0', 'A1', 'A2'], types: ['INBOX'], tone: 'INFO', title: 'Hello there', text: 'Line one\nLine two', showSender: false } }]);
    expect(button.hasAttribute('disabled')).toBe(true);
    release();
    await waitFor(() => expect(onsent).toHaveBeenCalledTimes(1));
    expect(toasts.map((t) => t.text)).toEqual(['Message sent to 3 accounts.']);
    expect(screen.queryByRole('dialog', { name: 'New message' })).toBeNull();
  });

  it('keeps everything typed when the API refuses', async () => {
    send = () => Promise.reject(new ApiError('You can send 60 messages an hour.', 'rate_limited'));
    const { onsent } = await write();
    await fireEvent.click((await confirm()).getByRole('button', { name: 'Send' }));
    await screen.findByText('You can send 60 messages an hour.');
    expect((screen.getByRole('textbox', { name: /Title/ }) as HTMLInputElement).value).toBe('  Hello there ');
    expect((screen.getByRole('textbox', { name: /Message/ }) as HTMLTextAreaElement).value).toBe('Line one\nLine two');
    expect(within(dialog()).getByRole('list', { name: 'Recipients' }).textContent).toContain('Person 0');
    expect(onsent).not.toHaveBeenCalled();
  });

  it('does not ask while something is missing or too long', async () => {
    await write(0);
    await fireEvent.input(screen.getByRole('textbox', { name: /Title/ }), { target: { value: 'x'.repeat(81) } });
    await fireEvent.click(within(dialog()).getByRole('checkbox', { name: 'Inbox' }));
    await fireEvent.click(sendButton());
    expect(screen.queryByRole('alertdialog')).toBeNull();
    for (const line of ['Add at least one account.', 'Choose at least one place.', 'Enter 1 to 80 characters.']) expect(screen.getByText(line)).toBeTruthy();
  });

  it('refuses the 101st account in place', async () => {
    await write(100);
    const field = within(dialog()).getByRole('combobox', { name: 'Add an account' });
    await fireEvent.focus(field);
    await fireEvent.input(field, { target: { value: '1314628736410763264' } });
    await fireEvent.keyDown(field, { key: 'Enter' });
    await screen.findByText('You can send to 100 accounts at most.');
    expect(within(dialog()).getByRole('list', { name: 'Recipients' }).querySelectorAll('li')).toHaveLength(100);
    expect(screen.getByText('100 of 100')).toBeTruthy();
  });

  it('previews each chosen place, with the name only when asked for, as text', async () => {
    await write();
    await fireEvent.input(screen.getByRole('textbox', { name: /Title/ }), { target: { value: '<b>bold</b>' } });
    await fireEvent.click(within(dialog()).getByRole('checkbox', { name: 'Banner' }));
    await fireEvent.click(within(dialog()).getByRole('radio', { name: 'Warning' }));
    const banner = screen.getByRole('img', { name: 'Banner preview, Warning' });
    expect(banner.textContent).toContain('<b>bold</b>');
    expect(banner.textContent).not.toContain('From');
    expect(banner.querySelector('b')).toBeNull();
    await fireEvent.click(within(dialog()).getByRole('radio', { name: 'Your name' }));
    expect(screen.getByRole('img', { name: 'Inbox preview, Warning' }).textContent).toContain('From Mia');
    expect(screen.queryByRole('img', { name: /Pop-up preview/ })).toBeNull();
  });
});
