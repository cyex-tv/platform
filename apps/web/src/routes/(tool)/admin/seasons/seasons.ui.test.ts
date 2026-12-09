import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const calls: { op: string; vars: any }[] = [];
const season = (o: Record<string, unknown>) => ({ defaultStart: null, defaultEnd: null, moving: false, retired: false, years: [], ...o });
let SEASONS: any[] = [];

vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), invalidateAll: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/seasons'), params: {}, route: { id: '/' } } }));
vi.mock('$lib/api', async (orig) => {
  const real = await orig<typeof import('$lib/api')>();
  return {
    ...real,
    onSignedOut: () => () => {},
    gql: vi.fn(async (doc: unknown, vars: any) => {
      const op = String(doc).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
      calls.push({ op, vars });
      const find = () => SEASONS.find((s) => s.id === vars.id);
      switch (op) {
        case 'Seasons': return { seasons: SEASONS.map((s) => ({ ...s })) };
        case 'CreateSeason': {
          if (SEASONS.some((s) => s.key === vars.input.key)) throw new real.ApiError('Another season has that key or name.', 'season_key_taken');
          const s = season({ id: 'NEW', ...vars.input, moving: !vars.input.defaultStart });
          SEASONS.push(s);
          return { createSeason: s };
        }
        case 'UpdateSeason': {
          const s = find();
          Object.assign(s, Object.fromEntries(Object.entries(vars.input).filter(([, v]) => v !== undefined && v !== null)));
          if (vars.input.moving) Object.assign(s, { defaultStart: null, defaultEnd: null });
          return { updateSeason: { ...s } };
        }
        case 'SetSeasonYear': {
          const s = find();
          s.years = [...s.years.filter((y: any) => y.year !== vars.year), { year: vars.year, startsOn: vars.startsOn, endsOn: vars.endsOn }];
          return { setSeasonYear: { ...s } };
        }
        case 'ClearSeasonYear': {
          const s = find();
          s.years = s.years.filter((y: any) => y.year !== vars.year);
          return { clearSeasonYear: { ...s } };
        }
        case 'DeleteSeason': {
          SEASONS = SEASONS.filter((s) => s.id !== vars.id);
          return { deleteSeason: vars.id === 'S1' ? 3 : 0 };
        }
        default: return {};
      }
    }),
  };
});
const perms = vi.hoisted(() => ({ has: new Set<string>(['seasons.manage']) }));
vi.mock('$lib/tool/session.svelte', () => ({ session: { me: { id: 'ME', permissions: [] } }, can: (k: string) => perms.has.has(k) }));

import { toasts } from '$lib/tool/notices.svelte';
import Page from './+page.svelte';

const sent = (op: string) => calls.filter((c) => c.op === op).at(-1)?.vars;

beforeEach(() => {
  SEASONS = [
    season({ id: 'S1', key: 'christmas', name: 'Christmas', defaultStart: '12-01', defaultEnd: '12-26' }),
    season({ id: 'S2', key: 'lunar_new_year', name: 'Lunar New Year', moving: true, years: [{ year: 2027, startsOn: '2027-02-06', endsOn: '2027-02-20' }] }),
    season({ id: 'S3', key: 'valentines', name: 'Valentine’s Day', defaultStart: '02-07', defaultEnd: '02-14', retired: true }),
  ];
  calls.length = 0;
  toasts.length = 0;
  perms.has = new Set(['seasons.manage']);
  HTMLDialogElement.prototype.showModal = function () { this.setAttribute('open', ''); };
  HTMLDialogElement.prototype.close = function () { this.removeAttribute('open'); this.dispatchEvent(new Event('close')); };
});
afterEach(cleanup);

describe('the seasons page', () => {
  it('lists every season, retired ones too, with their dates', async () => {
    render(Page);
    const rows = await screen.findAllByRole('row');
    expect(sent('Seasons')).toEqual({ includeRetired: true });
    expect(within(rows[1]).getByText('Christmas')).toBeTruthy();
    expect(within(rows[1]).getByText('12/01 to 12/26')).toBeTruthy();
    expect(within(rows[2]).getByText('Moving')).toBeTruthy();
    expect(within(rows[2]).getByText('2027: 2027/02/06 to 2027/02/20')).toBeTruthy();
    expect(within(rows[3]).getByText('Retired')).toBeTruthy();
    expect(screen.getByText('2 active, 1 retired')).toBeTruthy();
  });

  it('refuses without seasons.manage', () => {
    perms.has = new Set(['seasonal.review']);
    render(Page);
    expect(screen.getByText('Access denied')).toBeTruthy();
  });

  it('adds a season, the key suggested from the name', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New season/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New season' });
    await user.type(within(dialog).getByLabelText('Name'), 'Pride Month');
    expect((within(dialog).getByLabelText(/^Key/) as HTMLInputElement).value).toBe('pride_month');
    await user.click(within(dialog).getByRole('button', { name: 'Add season' }));
    expect(within(dialog).getByText(/Enter both days as MM-DD/)).toBeTruthy();
    expect(sent('CreateSeason')).toBeUndefined();
    await user.type(within(dialog).getByLabelText('Starts on (MM-DD)'), '06-01');
    await user.type(within(dialog).getByLabelText('Ends on (MM-DD)'), '06-30');
    await user.click(within(dialog).getByRole('button', { name: 'Add season' }));
    await waitFor(() => expect(sent('CreateSeason')).toEqual({ input: { name: 'Pride Month', key: 'pride_month', defaultStart: '06-01', defaultEnd: '06-30' } }));
    expect(await screen.findByText('Pride Month')).toBeTruthy();
  });

  it('adds a moving season without days, and shows the API’s refusal', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: /New season/ }));
    const dialog = await screen.findByRole('dialog', { name: 'New season' });
    await user.type(within(dialog).getByLabelText('Name'), 'Christmas');
    await user.click(within(dialog).getByRole('radio', { name: /Moving/ }));
    await user.click(within(dialog).getByRole('button', { name: 'Add season' }));
    expect(await within(dialog).findByText('Another season has that key or name.')).toBeTruthy();
    expect(sent('CreateSeason').input).toMatchObject({ key: 'christmas', defaultStart: null, defaultEnd: null });
  });

  it('renames a season; its key stays', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit Christmas' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit Christmas' });
    expect((within(dialog).getByLabelText(/^Key/) as HTMLInputElement).readOnly).toBe(true);
    const name = within(dialog).getByLabelText('Name');
    await user.clear(name);
    await user.type(name, 'Winter holidays');
    await user.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent('UpdateSeason')).toEqual({ id: 'S1', input: { name: 'Winter holidays', moving: false, defaultStart: '12-01', defaultEnd: '12-26' } }));
    expect(await screen.findByText('Winter holidays')).toBeTruthy();
  });

  it('sets and clears a moving season’s dates for a year', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit Lunar New Year' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit Lunar New Year' });
    const year = within(dialog).getByLabelText('Year');
    await user.clear(year);
    await user.type(year, '2028');
    await user.type(within(dialog).getByLabelText('Starts'), '2028-01-26');
    await user.type(within(dialog).getByLabelText('Ends'), '2028-02-09');
    await user.click(within(dialog).getByRole('button', { name: 'Set dates' }));
    await waitFor(() => expect(sent('SetSeasonYear')).toEqual({ id: 'S2', year: 2028, startsOn: '2028-01-26', endsOn: '2028-02-09' }));
    expect(await within(dialog).findByText('2028/01/26 to 2028/02/09')).toBeTruthy();
    await user.click(within(dialog).getByRole('button', { name: 'Clear the 2027 dates' }));
    await waitFor(() => expect(sent('ClearSeasonYear')).toEqual({ id: 'S2', year: 2027 }));
  });

  it('checks a year’s window before sending it', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Edit Lunar New Year' }));
    const dialog = await screen.findByRole('dialog', { name: 'Edit Lunar New Year' });
    const year = within(dialog).getByLabelText('Year');
    await user.clear(year);
    await user.type(year, '2028');
    await user.type(within(dialog).getByLabelText('Starts'), '2028-03-01');
    await user.type(within(dialog).getByLabelText('Ends'), '2028-02-01');
    await user.click(within(dialog).getByRole('button', { name: 'Set dates' }));
    expect(within(dialog).getByText('The window ends on or after its start.')).toBeTruthy();
    expect(sent('SetSeasonYear')).toBeUndefined();
  });

  it('retires a season and brings one back', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Retire Christmas' }));
    await waitFor(() => expect(sent('UpdateSeason')).toEqual({ id: 'S1', input: { retired: true } }));
    expect(await screen.findByRole('button', { name: 'Bring back Christmas' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Bring back Valentine’s Day' }));
    await waitFor(() => expect(sent('UpdateSeason')).toEqual({ id: 'S3', input: { retired: false } }));
  });

  it('deletes a season once confirmed, saying how many links went with it', async () => {
    const user = userEvent.setup();
    render(Page);
    await user.click(await screen.findByRole('button', { name: 'Delete Christmas' }));
    expect(sent('DeleteSeason')).toBeUndefined();
    const bubble = await screen.findByRole('alertdialog');
    expect(within(bubble).getByText('Its links go too')).toBeTruthy();
    await user.click(within(bubble).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(sent('DeleteSeason')).toEqual({ id: 'S1' }));
    await waitFor(() => expect(screen.queryByText('Christmas')).toBeNull());
    expect(toasts.at(-1)?.text).toBe('Deleted Christmas and its 3 links.');
  });
});
