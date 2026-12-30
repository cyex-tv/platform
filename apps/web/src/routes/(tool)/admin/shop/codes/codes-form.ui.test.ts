import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import Page from './+page.svelte';

const { gql, denied, only } = vi.hoisted(() => ({ gql: vi.fn(), denied: new Set<string>(), only: { has: null as Set<string> | null } }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$app/navigation', () => ({ beforeNavigate: () => {}, goto: vi.fn(), afterNavigate: () => {} }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/admin/shop/codes') } }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));
vi.mock('$lib/tool/session.svelte', async (orig) => ({ ...(await orig<typeof import('$lib/tool/session.svelte')>()), can: (p: string) => (only.has ? only.has.has(p) : !denied.has(p)) }));
vi.mock('$lib/cosmetics/store.svelte', () => ({ loadCatalog: async () => ({ badges: new Map(), paints: new Map() }) }));
const { copied } = vi.hoisted(() => ({ copied: [] as string[] }));
vi.mock('$lib/clipboard.svelte', () => ({ copy: async (t: string) => (copied.push(t), true) }));

beforeEach(() => {
  denied.clear();
  only.has = null;
  copied.length = 0;
  gql.mockReset().mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
    if (vars && 'input' in vars) return { createCodeBatch: { batch: { id: 'K', name: 'x', prefix: '' }, codes: ['K7PX2QMWRT'], revealable: true } };
    return { codeBatches: { items: [], total: 0 }, shopItems: [] };
  });
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

async function open() {
  render(Page);
  const [btn] = await screen.findAllByRole('button', { name: /New batch/ });
  await fireEvent.click(btn);
  const d = document.querySelectorAll('dialog')[0] as HTMLDialogElement;
  return d;
}
const sent = () => (gql.mock.calls.find((c) => (c[1] as { input?: unknown })?.input)?.[1] as { input: Record<string, unknown> } | undefined)?.input;
const errors = (d: HTMLElement) => [...d.querySelectorAll('.ui-error')].map((e) => e.textContent).join(' ');
const byLabel = (d: HTMLElement, label: string | RegExp) => within(d).getByLabelText(label, { selector: 'input,select' }) as HTMLInputElement;
const button = (d: HTMLElement, name: string | RegExp) => within(d).getByRole('button', { name, hidden: true });
const box = (d: HTMLElement, name: string | RegExp) => within(d).getByRole('checkbox', { name, hidden: true }) as HTMLInputElement;
const preview = (d: HTMLElement) => d.querySelector('.tk-code')!.textContent!.replace(/\s+/g, '');
const dayPick = (d: HTMLElement, name: string) => within(within(d).getByRole('group', { name: 'Quick picks', hidden: true })).getByRole('button', { name, hidden: true });
/** Names the batch and gives 30 days: the least a valid batch needs. */
async function minimal(d: HTMLElement) {
  await fireEvent.input(byLabel(d, 'Name'), { target: { value: 'Prize' } });
  await fireEvent.click(button(d, 'Subscription days'));
  await fireEvent.click(dayPick(d, '30 days'));
}
const create = (d: HTMLElement) => fireEvent.submit(d.querySelector('form')!);

describe('the code creator', () => {
  it('has the deck’s cards and a preview with an example of 10 characters', async () => {
    const d = await open();
    expect([...d.querySelectorAll('.fc-h h3')].map((h) => h.textContent)).toEqual(['Code', 'Gives', 'When it works', 'Who can redeem it', 'For staff']);
    expect(preview(d)).toMatch(/^[ABCDEFGHJKMNPQRSTUVWXYZ23456789]{10}$/);
    expect(d.querySelector('.tk-note')?.textContent).toMatch(/Example/);
    expect(button(d, 'Create code')).toBeTruthy();
    expect(button(d, 'Cancel')).toBeTruthy();
  });

  it('the length follows the slider and the number; Regenerate draws a new example', async () => {
    const d = await open();
    await fireEvent.input(byLabel(d, 'Length', ), { target: { value: '12' } });
    expect(preview(d)).toHaveLength(12);
    const n = d.querySelector('#cc-len') as HTMLInputElement;
    await fireEvent.input(n, { target: { value: '6' } });
    expect(preview(d)).toHaveLength(6);
    await fireEvent.keyDown(n, { key: 'ArrowDown' });
    expect(preview(d)).toHaveLength(6);
    await fireEvent.input(n, { target: { value: '40' } });
    await fireEvent.blur(n);
    expect(preview(d)).toHaveLength(12);
    const before = preview(d);
    let changed = false;
    for (let i = 0; i < 5 && !changed; i++) {
      await fireEvent.click(button(d, 'Regenerate the example'));
      changed = preview(d) !== before;
    }
    expect(changed).toBe(true);
  });

  it('a prefix counts in the length and must leave 6 random characters', async () => {
    const d = await open();
    await fireEvent.click(box(d, 'Start every code with a prefix'));
    await fireEvent.input(byLabel(d, 'Prefix'), { target: { value: 'gift' } });
    // Untouched, the length follows the prefix: 8 random characters after it, up to 12.
    expect(preview(d)).toMatch(/^GIFT[A-Z2-9]{8}$/);
    await fireEvent.input(d.querySelector('#cc-len') as HTMLInputElement, { target: { value: '9' } });
    await minimal(d);
    await create(d);
    expect(errors(d)).toMatch(/10 characters or longer/);
    expect(sent()).toBeUndefined();
  });

  it('nothing is sent with mistakes: they show next to their fields and the first is focused', async () => {
    const d = await open();
    await create(d);
    expect(errors(d)).toMatch(/Add what the code gives/);
    expect(errors(d)).toMatch(/Enter a name/);
    expect(sent()).toBeUndefined();
    // The first mistake in the dialog's order: the missing reward (its Add buttons), before the name.
    await vi.waitFor(() => expect(document.activeElement).toBe(d.querySelector('.add button')));
    // Focus carries the first mistake; the field errors aren't alerts, so a reader doesn't hear them all at once.
    for (const e of d.querySelectorAll('.add ~ .ui-error, label + .ui-error, .ui-field .ui-error')) expect(e.getAttribute('role')).toBeNull();
  });

  it('sends one generated code of 10 characters by default, with no prefix', async () => {
    const d = await open();
    await minimal(d);
    await create(d);
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ name: 'Prize', count: 1, length: 10, prefix: '', code: null, subscriptionDays: 30, usesPerCode: 1, perAccountLimit: null, maxUses: null, startsAt: null, expiresAt: null, badgeIds: [], paintIds: [], eventIds: [], itemId: null });
  });

  it('accepts 1.000 and 1000 codes, refuses 1001', async () => {
    const d = await open();
    await minimal(d);
    await fireEvent.input(byLabel(d, 'How many'), { target: { value: '1001' } });
    await create(d);
    expect(errors(d)).toMatch(/Enter between 1 and 1\.000 codes/);
    await fireEvent.input(byLabel(d, 'How many'), { target: { value: '1.000' } });
    expect(button(d, 'Create codes')).toBeTruthy();
    expect(d.querySelector('.tk-note')?.textContent).toMatch(/Example of 1\.000 codes like this/);
    await create(d);
    await vi.waitFor(() => expect(sent()).toMatchObject({ count: 1000 }));
  });

  it('“Use my own code” takes 6 to 12 letters and digits, says what is wrong as it is typed, and copies the code and its link', async () => {
    const d = await open();
    await fireEvent.click(box(d, 'Use my own code'));
    const own = byLabel(d, 'Your code');
    await fireEvent.input(own, { target: { value: 'spring-26' } });
    expect(d.querySelector('#cc-own-check')?.textContent).toMatch(/spaces and dashes/);
    await fireEvent.input(own, { target: { value: 'spring26' } });
    expect(own.value).toBe('SPRING26');
    expect(d.querySelector('#cc-own-check')?.textContent).toBe('8 characters');
    expect(preview(d)).toBe('SPRING26');
    await fireEvent.click(button(d, 'Copy link'));
    expect(copied.at(-1)).toMatch(/^https?:\/\/[^/]+\/redeem\?code=SPRING26$/);
    await fireEvent.click(button(d, /^Copy$/));
    expect(copied.at(-1)).toBe('SPRING26');
    await minimal(d);
    await create(d);
    await vi.waitFor(() => expect(sent()).toMatchObject({ code: 'SPRING26', count: 1, length: null, prefix: '' }));
  });

  it('one code asks only how many people can redeem it, up to unlimited', async () => {
    const d = await open();
    await fireEvent.click(box(d, 'Use my own code'));
    await fireEvent.input(byLabel(d, 'Your code'), { target: { value: 'launch' } });
    expect(within(d).queryByRole('checkbox', { name: /one account|total number/, hidden: true })).toBeNull();
    expect(d.textContent).toContain('Each account can redeem it once.');
    const people = byLabel(d, 'How many people can redeem it?');
    await fireEvent.click(button(d, 'Unlimited'));
    expect(button(d, 'Unlimited').getAttribute('aria-pressed')).toBe('true');
    expect([people.value, people.placeholder]).toEqual(['', 'Unlimited']);
    await minimal(d);
    await create(d);
    await vi.waitFor(() => expect(sent()).toMatchObject({ code: 'LAUNCH', usesPerCode: 1_000_000, maxUses: null, perAccountLimit: null }));
  });

  it('an empty number of people is a mistake', async () => {
    const d = await open();
    await fireEvent.input(byLabel(d, 'How many people can redeem it?'), { target: { value: '' } });
    await minimal(d);
    await create(d);
    expect(errors(d)).toMatch(/or pick Unlimited/);
    expect(sent()).toBeUndefined();
  });

  it('several codes: each limit shows behind its tick box, and the expiry picks fill the date', async () => {
    const d = await open();
    expect(within(d).queryByLabelText('Expires', { selector: 'input#cc-expires' })).toBeNull();
    await fireEvent.click(box(d, 'Expires'));
    await fireEvent.click(within(within(d).getByRole('group', { name: 'Expire after', hidden: true })).getByRole('button', { name: '7 days', hidden: true }));
    expect((d.querySelector('#cc-expires') as HTMLInputElement).value).not.toBe('');
    await fireEvent.input(byLabel(d, 'How many'), { target: { value: '10' } });
    await fireEvent.click(box(d, 'Stop all codes after a total number of redeems'));
    await fireEvent.input(byLabel(d, 'Total redeems'), { target: { value: '50' } });
    await fireEvent.click(box(d, 'Limit how many of these codes one account can redeem'));
    await minimal(d);
    await create(d);
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ maxUses: 50, perAccountLimit: null });
    expect(typeof sent()!.expiresAt).toBe('string');
  });
});

describe('days and the payment step', () => {
  const skip = (d: HTMLElement) => within(d).queryByRole('checkbox', { name: 'Skip the payment step', hidden: true }) as HTMLInputElement | null;
  const days = (d: HTMLElement) => byLabel(d, 'Days of subscription');

  it('says what redeeming does once days are entered: a free trial', async () => {
    const d = await open();
    await fireEvent.click(button(d, 'Subscription days'));
    await fireEvent.input(days(d), { target: { value: '30' } });
    expect(d.textContent).toContain('Redeeming opens a 0$ checkout');
    expect(d.querySelector('.tk-gives')?.textContent).toContain('30 days, as a free trial');
  });

  it('with subscriptions.grant the payment step can be skipped, once there are days', async () => {
    const d = await open();
    await fireEvent.click(button(d, 'Subscription days'));
    expect(skip(d)!.disabled).toBe(true);
    await fireEvent.input(days(d), { target: { value: '30' } });
    expect(skip(d)!.disabled).toBe(false);
    await fireEvent.click(skip(d)!);
    expect(d.textContent).toContain('Given at once, with no checkout and no renewal.');
    await fireEvent.input(byLabel(d, 'Name'), { target: { value: 'Prize' } });
    await create(d);
    await vi.waitFor(() => expect(sent()).toBeTruthy());
    expect(sent()).toMatchObject({ subscriptionDays: 30, skipCheckout: true });
    expect(sent()).not.toHaveProperty('autoRenew');
  });

  it('is not offered without subscriptions.grant', async () => {
    denied.add('subscriptions.grant');
    const d = await open();
    await minimal(d);
    expect(skip(d)).toBeNull();
    await create(d);
    await vi.waitFor(() => expect(sent()).toMatchObject({ subscriptionDays: 30, skipCheckout: false, autoRenew: true }));
  });

  it('a free trial takes at most 730 days; skipping the step allows up to 3.650', async () => {
    const d = await open();
    await fireEvent.click(button(d, 'Subscription days'));
    await fireEvent.input(days(d), { target: { value: '731' } });
    await create(d);
    expect(errors(d)).toMatch(/at most 730 days/);
    await fireEvent.click(skip(d)!);
    await vi.waitFor(() => expect(errors(d)).not.toMatch(/at most 730 days/));
    await fireEvent.input(days(d), { target: { value: '3651' } });
    expect(errors(d)).toMatch(/1 to 3\.650/);
  });

  it('removing the row takes its days out', async () => {
    const d = await open();
    await minimal(d);
    await fireEvent.click(button(d, 'Remove subscription days'));
    expect(within(d).queryByLabelText('Days of subscription')).toBeNull();
    await create(d);
    expect(errors(d)).toMatch(/Add what the code gives/);
  });
});

describe('renewal after the trial', () => {
  const renew = (d: HTMLElement) => within(d).queryByRole('switch', { name: 'Auto-renew after the trial', hidden: true }) as HTMLInputElement | null;

  it('shows the switch, on, only for a free trial, and sends false once switched off', async () => {
    const d = await open();
    await fireEvent.click(button(d, 'Subscription days'));
    expect(renew(d)).toBeNull();
    await fireEvent.click(dayPick(d, '30 days'));
    expect(renew(d)!.checked).toBe(true);
    await fireEvent.click(renew(d)!);
    await fireEvent.input(byLabel(d, 'Name'), { target: { value: 'Prize' } });
    await create(d);
    await vi.waitFor(() => expect(sent()).toMatchObject({ subscriptionDays: 30, autoRenew: false }));
  });

  it('marks a batch that does not renew', async () => {
    const b = (id: string, over: Record<string, unknown>) => ({ id, name: `Batch ${id}`, prefix: 'B', codeCount: 1, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 12, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [],
      subscriptionDays: 30, skipCheckout: false, autoRenew: true, createdAt: '2026-12-01T10:00:00Z', ...over });
    gql.mockImplementation(async () => ({ shopItems: [], codeBatches: { total: 2, items: [b('Y', {}), b('N', { autoRenew: false })] } }));
    render(Page);
    expect((await screen.findByText('Batch N')).closest('tr')!.textContent).toContain('No auto-renew');
    expect(screen.getByText('Batch Y').closest('tr')!.textContent).not.toContain('No auto-renew');
  });
});

describe('the made codes', () => {
  it('show once with Copy link, which gives /redeem?code= links', async () => {
    const d = await open();
    await minimal(d);
    await create(d);
    const shown = await vi.waitFor(() => {
      const el = [...document.querySelectorAll('dialog')].find((x) => x.querySelector('textarea')?.value.includes('K7PX2QMWRT'));
      if (!el) throw new Error('not shown');
      return el as HTMLElement;
    });
    expect(shown.textContent).toMatch(/kept encrypted/);
    await fireEvent.click(within(shown).getByRole('button', { name: 'Copy link', hidden: true }));
    expect(copied.at(-1)).toMatch(/^https?:\/\/[^/]+\/redeem\?code=K7PX2QMWRT$/);
  });
});

describe('revealing codes in the batch panel', () => {
  const batch = { id: 'B1', name: 'Batch B1', prefix: '', codeCount: 2, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 10, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [], createdAt: '2026-12-01T10:00:00Z' };
  const items = [
    { id: 'C1', hint: '\u2026MWRT', uses: 0, pending: 0, disabledAt: null, createdAt: batch.createdAt, revealable: true },
    { id: 'C2', hint: '\u2026WRZT', uses: 0, pending: 0, disabledAt: null, createdAt: batch.createdAt, revealable: false },
  ];
  async function panel() {
    const mod = await import('$app/state');
    (mod.page as { url: URL }).url = new URL('http://localhost/admin/shop/codes?batch=B1');
    gql.mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
      if (vars && 'batchId' in vars && String(_q).includes('revealRedeemCodes')) return { revealRedeemCodes: { total: 2, items: [{ id: 'C1', hint: '\u2026MWRT', code: 'K7PX2QMWRT' }, { id: 'C2', hint: '\u2026WRZT', code: null }] } };
      if (vars && 'batchId' in vars && String(_q).includes('codeRedemptions')) return { codeRedemptions: { total: 0, items: [] } };
      if (vars && 'batchId' in vars) return { redeemCodes: { total: 2, items } };
      return { shopItems: [], codeBatches: { total: 1, items: [batch] } };
    });
    render(Page);
  }

  it('with codes.reveal shows kept codes in full, and copies a code’s link', async () => {
    await panel();
    await fireEvent.click(await screen.findByRole('button', { name: 'Show codes' }));
    expect(await screen.findByText('K7PX2QMWRT')).toBeTruthy();
    expect(screen.getByText('\u2026WRZT')).toBeTruthy();
    expect(gql.mock.calls.some((c) => String(c[0]).includes('revealRedeemCodes'))).toBe(true);
    await fireEvent.click(screen.getByRole('button', { name: 'Copy link to K7PX2QMWRT' }));
    expect(copied.at(-1)).toMatch(/\/redeem\?code=K7PX2QMWRT$/);
  });

  it('one code with the most uses reads as unlimited, once per account', async () => {
    const mod = await import('$app/state');
    (mod.page as { url: URL }).url = new URL('http://localhost/admin/shop/codes?batch=B1');
    gql.mockImplementation(async (q: unknown) => {
      if (String(q).includes('codeRedemptions')) return { codeRedemptions: { total: 0, items: [] } };
      if (String(q).includes('redeemCodes')) return { redeemCodes: { total: 0, items: [] } };
      return { shopItems: [], codeBatches: { total: 1, items: [{ ...batch, codeCount: 1, usesPerCode: 1_000_000, redemptions: 3 }] } };
    });
    render(Page);
    const fact = async (name: string) => (await screen.findByText(name, { selector: 'dt' })).nextElementSibling?.textContent;
    expect([await fact('Uses per code'), await fact('Per account'), await fact('Used'), await fact('Unused')]).toEqual(['Unlimited', 'Once', '3', 'Unlimited']);
  });

  it('without codes.reveal offers nothing to show', async () => {
    denied.add('codes.reveal');
    await panel();
    expect(await screen.findByText('\u2026MWRT')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Show codes' })).toBeNull();
  });
});

describe('deleting a disabled batch', () => {
  const batch = { id: 'B1', name: 'Batch B1', prefix: '', codeCount: 1, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 10, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [], createdAt: '2026-12-01T10:00:00Z', disabledAt: null as string | null };
  async function panel(disabledAt: string | null) {
    const mod = await import('$app/state');
    (mod.page as { url: URL }).url = new URL('http://localhost/admin/shop/codes?batch=B1');
    gql.mockImplementation(async (q: unknown) => {
      const text = String(q);
      if (text.includes('deleteCodeBatch')) return { deleteCodeBatch: true };
      if (text.includes('codeRedemptions')) return { codeRedemptions: { total: 0, items: [] } };
      if (text.includes('redeemCodes')) return { redeemCodes: { total: 0, items: [] } };
      return { shopItems: [], codeBatches: { total: 1, items: [{ ...batch, disabledAt, status: disabledAt ? 'DISABLED' : 'ACTIVE' }] } };
    });
    render(Page);
  }
  const deletes = () => gql.mock.calls.filter((c) => String(c[0]).includes('deleteCodeBatch'));

  it('asks once more, then deletes it', async () => {
    await panel('2026-12-02T10:00:00Z');
    await fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
    expect(deletes()).toHaveLength(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Delete for good' }));
    await vi.waitFor(() => expect(deletes()).toHaveLength(1));
    expect(deletes()[0][1]).toEqual({ id: 'B1' });
  });

  it('isn’t offered while the batch works', async () => {
    await panel(null);
    expect(await screen.findByRole('button', { name: 'Disable' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });

  it('isn’t offered without codes.delete', async () => {
    denied.add('codes.delete');
    await panel('2026-12-02T10:00:00Z');
    expect(await screen.findByRole('button', { name: 'Enable' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Delete' })).toBeNull();
  });
});

describe('batches with subscription days', () => {
  const batch = (id: string, over: Record<string, unknown>) => ({ id, name: `Batch ${id}`, prefix: 'B', codeCount: 1, usesPerCode: 1, redemptions: 0, custom: false, codeLength: 12, status: 'ACTIVE', badgeIds: [], paintIds: [], eventIds: [],
    subscriptionDays: 30, skipCheckout: false, createdAt: '2026-12-01T10:00:00Z', ...over });

  it('names the kind in the list: a free trial or no checkout', async () => {
    gql.mockImplementation(async () => ({ shopItems: [], codeBatches: { total: 2, items: [batch('T', {}), batch('N', { skipCheckout: true })] } }));
    render(Page);
    const row = async (name: string) => (await screen.findByText(name)).closest('tr') as HTMLElement;
    expect((await row('Batch T')).textContent).toContain('Free trial');
    expect((await row('Batch N')).textContent).toContain('No checkout');
  });
});

describe('events in a batch', () => {
  it('offers open events, preselects the one in ?event=, and sends eventIds', async () => {
    const mod = await import('$app/state');
    (mod.page as { url: URL }).url = new URL('http://localhost/admin/shop/codes?event=E1');
    gql.mockImplementation(async (_q: unknown, vars: Record<string, unknown>) => {
      if (vars && 'input' in vars) return { createCodeBatch: { batch: { id: 'K', name: 'x', prefix: 'WINTER', eventIds: ['E1'] }, codes: ['WINTERK7PX2Q'], revealable: true } };
      if (vars && 'state' in vars) return { events: [{ id: 'E1', title: 'Winter fest', state: 'LIVE' }, { id: 'E2', title: 'Old', state: 'ENDED' }] };
      return { codeBatches: { items: [], total: 0 }, shopItems: [] };
    });
    const user = userEvent.setup();
    render(Page);
    const d = await vi.waitFor(() => {
      const el = document.querySelectorAll('dialog')[0] as HTMLDialogElement;
      if (!el.hasAttribute('open')) throw new Error('not open');
      return el;
    });
    const group = within(d).getByRole('group', { name: 'Events' });
    expect(within(group).queryByLabelText('Old')).toBeNull();
    expect((within(group).getByLabelText('Winter fest') as HTMLInputElement).checked).toBe(true);
    expect(within(d).getByRole('group', { name: 'Event sets' })).toBeTruthy();
    await user.type(byLabel(d, 'Name'), 'Prize');
    await user.click(box(d, 'Start every code with a prefix'));
    await user.type(byLabel(d, 'Prefix'), 'WINTER');
    await user.click(within(d).getByRole('button', { name: 'Create code' }));
    await vi.waitFor(() => expect(gql.mock.calls.some((c) => (c[1] as any)?.input)).toBe(true));
    const input = (gql.mock.calls.find((c) => (c[1] as any)?.input)![1] as any).input;
    expect(input).toMatchObject({ eventIds: ['E1'], badgeIds: [], paintIds: [], itemId: null, prefix: 'WINTER', length: 12 });
  });
});

describe('finer code permissions', () => {
  it('codes.view shows the page but no New batch', async () => {
    only.has = new Set(['codes.view']);
    render(Page);
    expect(await screen.findByText(/Create one code or a batch/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New batch/ })).toBeNull();
  });

  it('codes.disable opens the page without New batch', async () => {
    only.has = new Set(['codes.disable']);
    render(Page);
    expect(await screen.findByText(/Create one code or a batch/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: /New batch/ })).toBeNull();
  });

  it('codes.create opens the page and offers New batch', async () => {
    only.has = new Set(['codes.create']);
    render(Page);
    expect((await screen.findAllByRole('button', { name: /New batch/ })).length).toBeGreaterThan(0);
  });
});
