import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';
import { DEFAULT_RULES, type StandingRules } from '$lib/standing/rules';

const { gql, denied } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>() }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/standing') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => !denied.has(p) }));

let live: StandingRules & { updatedAt: string; updatedBy: { id: string; displayName: string } | null };

beforeEach(() => {
  denied.clear();
  live = { ...DEFAULT_RULES, threshold: 80, updatedAt: '2027-02-03T10:00:00.000Z', updatedBy: { id: '1', displayName: 'nora_byte' } };
  gql.mockReset().mockImplementation(async (q: unknown, vars?: { input?: StandingRules }) => {
    const op = String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1];
    if (op === 'StandingSettings') return { standingSettings: live, standingSettingsDefaults: { ...DEFAULT_RULES } };
    if (op === 'SetStandingSettings') {
      live = { ...live, ...vars!.input!, updatedAt: '2027-02-04T10:00:00.000Z' };
      return { setStandingSettings: live };
    }
    throw new Error(`unexpected ${op}`);
  });
});

const box = (id: string) => document.getElementById(`st-${id}`) as HTMLInputElement;
const save = () => screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement;

describe('standing settings page', () => {
  it('shows the live numbers, their defaults, a summary and who changed them last', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('threshold').value).toBe('80'));
    expect(box('floor').value).toBe('-50');
    expect(document.getElementById('st-threshold-hint')!.textContent).toContain('Default 100.');
    expect(document.body.textContent).toContain('Uploads are approved at once from 80 points.');
    expect(document.body.textContent).toContain('Each approval adds 1 point for the first 10 in a row, 2 points for the next 10, then 3 points.');
    expect(document.body.textContent).toContain('Last changed 2027/02/03 by nora_byte.');
    // Nothing changed yet: nothing to save.
    expect(save().disabled).toBe(true);
  });

  it('checks each number as the API does and keeps Save off while one is wrong', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('threshold').value).toBe('80'));
    await fireEvent.input(box('decayFloor'), { target: { value: '80' } });
    expect(await screen.findByText('Decay floor must be between -50 and 79.')).toBeTruthy();
    expect(box('decayFloor').getAttribute('aria-invalid')).toBe('true');
    expect(save().disabled).toBe(true);
    await fireEvent.input(box('decayFloor'), { target: { value: '0' } });
    await fireEvent.input(box('step2UpTo'), { target: { value: '5' } });
    expect(await screen.findByText('Step 2 streak must be between 11 and 10.000.')).toBeTruthy();
    await fireEvent.input(box('step2UpTo'), { target: { value: 'ten' } });
    expect(await screen.findByText('Enter a whole number.')).toBeTruthy();
    expect(save().disabled).toBe(true);
  });

  it('saves every number and shows the answer', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('threshold').value).toBe('80'));
    await fireEvent.input(box('threshold'), { target: { value: '1.000' } });
    await fireEvent.input(box('deniedPenalty'), { target: { value: '5' } });
    expect(save().disabled).toBe(false);
    await fireEvent.click(save());
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => String(c[0]).includes('SetStandingSettings'))).toBe(true));
    const call = gql.mock.calls.find((c) => String(c[0]).includes('SetStandingSettings'))!;
    expect(call[1]).toEqual({ input: { ...DEFAULT_RULES, threshold: 1000, deniedPenalty: 5 } });
    await vi.waitFor(() => expect(box('threshold').value).toBe('1.000'));
    expect(save().disabled).toBe(true);
    expect(document.body.textContent).toContain('Last changed 2027/02/04');
  });

  it('fills the defaults on Reset, which still needs Save, and Discard puts the saved ones back', async () => {
    render(Page);
    await vi.waitFor(() => expect(box('threshold').value).toBe('80'));
    await fireEvent.click(screen.getByRole('button', { name: 'Reset to defaults' }));
    expect(box('threshold').value).toBe('100');
    expect(gql.mock.calls.some((c) => String(c[0]).includes('SetStandingSettings'))).toBe(false);
    expect(save().disabled).toBe(false);
    expect((screen.getByRole('button', { name: 'Reset to defaults' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    expect(box('threshold').value).toBe('80');
    expect(save().disabled).toBe(true);
  });

  it('is closed without the permission', async () => {
    denied.add('standing.settings');
    render(Page);
    expect(await screen.findByText('Access denied')).toBeTruthy();
  });
});
