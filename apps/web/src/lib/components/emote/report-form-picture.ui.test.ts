// The report form in its picture wording (ADR 0054): every state a viewer can be in.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import ReportForm from './ReportForm.svelte';
import type { ReportTarget } from './report-target';

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/users/A') } }));

const target = (over: Partial<ReportTarget> = {}): ReportTarget => ({ who: 'in', reported: false, report: vi.fn(async () => {}), ...over });

describe('reporting a picture', () => {
  it('asks about the picture and sends the reason', async () => {
    const t = target();
    render(ReportForm, { viewer: t, name: 'quietoak', what: 'picture' });
    expect(screen.getByLabelText(/What’s wrong with quietoak’s picture\?/)).toBeTruthy();
    const send = screen.getByRole('button', { name: 'Send report' }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'Not them' } });
    await fireEvent.click(send);
    await waitFor(() => expect(t.report).toHaveBeenCalledWith('Not them'));
  });

  it('offers sign-in when signed out', () => {
    render(ReportForm, { viewer: target({ who: 'out' }), name: 'quietoak', what: 'picture' });
    expect(screen.getByText('Sign in to report this picture.')).toBeTruthy();
  });

  it('says it is sent, or already with the moderators', () => {
    const a = render(ReportForm, { viewer: target({ reported: true }), name: 'quietoak', what: 'picture' });
    expect(screen.getAllByText('Report sent.').length).toBeGreaterThan(0);
    a.unmount();
    render(ReportForm, { viewer: target({ reported: true, already: true }), name: 'quietoak', what: 'picture' });
    expect(screen.getAllByText('Already reported.').length).toBeGreaterThan(0);
  });

  it('shows a failure and keeps the form', async () => {
    const t = target({ report: vi.fn(async () => { throw new Error('You can’t report your own picture.'); }) });
    render(ReportForm, { viewer: t, name: 'quietoak', what: 'picture' });
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'x' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send report' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/your own picture/);
  });
});
