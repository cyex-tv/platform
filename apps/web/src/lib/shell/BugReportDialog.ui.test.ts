// The bug report dialog (ADR 0062): opens on the site's say-so with focus in Summary, Send waits for a
// summary of 3 characters, the page goes along without a redeem code, success says thanks, and the
// API's refusals (too soon, held) take the form's place; a held account never sees the form.
import { fireEvent, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api';
import { session } from '$lib/tool/session.svelte';
import BugReportDialog from './BugReportDialog.svelte';
import { currentClient } from './bug-report';
import { bugReport, closeBugReport } from './bug-report.svelte';

const m = vi.hoisted(() => ({ gql: vi.fn() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => m.gql(...a), onSignedOut: () => () => {} }));

const me = (over: Record<string, unknown> = {}) => (session.me = { id: 'A1', permissions: [], identities: [], bugReportsBlocked: false, ...over } as unknown as typeof session.me);

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
  m.gql.mockReset();
  m.gql.mockResolvedValue({ reportBug: { id: '1' } });
  closeBugReport();
  me();
  history.replaceState(null, '', '/emotes/123?tab=activity&code=SECRET-CODE');
});

async function open() {
  render(BugReportDialog);
  bugReport.open = true;
  await tick();
  await tick();
}
const summary = () => screen.getByLabelText('Summary') as HTMLInputElement;
const send = () => screen.getByRole('button', { name: 'Send' }) as HTMLButtonElement;

describe('Report a bug', () => {
  it('opens with the focus in Summary and says what is sent along', async () => {
    await open();
    expect(screen.getByRole('dialog', { name: 'Report a bug' })).toBeTruthy();
    expect(document.activeElement).toBe(summary());
    expect(screen.getByText('The page you’re on and your browser details are sent with it.')).toBeTruthy();
    expect(summary().maxLength).toBe(120);
    expect((screen.getByLabelText('What happened') as HTMLTextAreaElement).maxLength).toBe(4000);
  });

  it('needs a summary of 3 characters, and Enter in an empty one sends nothing', async () => {
    const user = userEvent.setup();
    await open();
    expect(send().disabled).toBe(true);
    await user.type(summary(), 'ab{Enter}');
    expect(m.gql).not.toHaveBeenCalled();
    await user.type(summary(), 'c');
    expect(send().disabled).toBe(false);
  });

  it('says the minimum under the summary once it was touched', async () => {
    const user = userEvent.setup();
    await open();
    expect(screen.queryByText('At least 3 characters.')).toBeNull();
    await user.type(summary(), 'ab');
    await user.tab();
    expect(screen.getByText('At least 3 characters.')).toBeTruthy();
    await user.type(summary(), 'c');
    expect(screen.queryByText('At least 3 characters.')).toBeNull();
  });

  it('shows a counter only near the limit of the details', async () => {
    await open();
    const area = screen.getByLabelText('What happened') as HTMLTextAreaElement;
    expect(screen.queryByText(/\/ 4\.000/)).toBeNull();
    await fireEvent.input(area, { target: { value: 'x'.repeat(3600) } });
    expect(screen.getByText('3.600 / 4.000')).toBeTruthy();
  });

  it('sends the words, the page without its code and the client line, then says thanks', async () => {
    const user = userEvent.setup();
    await open();
    await user.type(summary(), '  Grid jumps  ');
    await user.type(screen.getByLabelText('What happened'), 'It jumps when I scroll.');
    await user.click(send());
    expect(m.gql).toHaveBeenCalledOnce();
    const input = m.gql.mock.calls[0][1].input;
    expect(input).toMatchObject({ summary: 'Grid jumps', details: 'It jumps when I scroll.', page: '/emotes/123?tab=activity' });
    expect(input.page).not.toContain('code');
    expect(input.client).toMatch(/ · (dark|light) · (mouse|touch)$/);
    expect(await screen.findByText('Thanks, we got it.')).toBeTruthy();
    expect(screen.queryByLabelText('Summary')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Close' }));
    expect(bugReport.open).toBe(false);
  });

  it('says how long to wait in place of the form', async () => {
    const user = userEvent.setup();
    m.gql.mockRejectedValue(new ApiError('You can send another bug report in 7 minutes.', 'bug_report_too_soon'));
    await open();
    await user.type(summary(), 'Something');
    await user.click(send());
    expect(await screen.findByText('You can send another bug report in 7 minutes.')).toBeTruthy();
    expect(screen.queryByLabelText('Summary')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Send' })).toBeNull();
  });

  it('says the hold in the API’s words when it refuses', async () => {
    const user = userEvent.setup();
    m.gql.mockRejectedValue(new ApiError('Your account can’t send bug reports until 2026/12/20 10:00 UTC.', 'bug_reports_blocked'));
    await open();
    await user.type(summary(), 'Something');
    await user.click(send());
    expect(await screen.findByText(/until 2026\/12\/20/)).toBeTruthy();
    expect(screen.queryByLabelText('Summary')).toBeNull();
  });

  it('shows no form to an account that is held', async () => {
    me({ bugReportsBlocked: true });
    await open();
    expect(screen.getByText('You can’t send bug reports right now.')).toBeTruthy();
    expect(screen.queryByLabelText('Summary')).toBeNull();
    expect(m.gql).not.toHaveBeenCalled();
  });

  it('keeps the form with its words after another kind of error, Send still there', async () => {
    const user = userEvent.setup();
    m.gql.mockRejectedValueOnce(new ApiError('Something went wrong on our side.', 'internal'));
    await open();
    await user.type(summary(), 'Something');
    await user.click(send());
    expect((await screen.findByRole('alert')).textContent).toContain('Something went wrong on our side.');
    expect(summary().value).toBe('Something');
    expect(send().disabled).toBe(false);
    await user.click(send());
    expect(await screen.findByText('Thanks, we got it.')).toBeTruthy();
  });

  it('closes on Cancel and starts empty the next time', async () => {
    const user = userEvent.setup();
    await open();
    await user.type(summary(), 'Half a thought');
    await user.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(bugReport.open).toBe(false);
    bugReport.open = true;
    await tick();
    await tick();
    expect(summary().value).toBe('');
  });
});

describe('the client line of this browser', () => {
  it('reads the site theme and the pointer in use', () => {
    document.documentElement.dataset.theme = 'light';
    document.documentElement.dataset.input = 'touch';
    expect(currentClient()).toMatch(/ · light · touch$/);
    delete document.documentElement.dataset.theme;
    delete document.documentElement.dataset.input;
    expect(currentClient()).toMatch(/ · dark · mouse$/);
  });
});
