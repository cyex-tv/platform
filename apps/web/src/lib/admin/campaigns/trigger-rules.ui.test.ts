import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import TriggerRules from './TriggerRules.svelte';

const { gql, calls } = vi.hoisted(() => ({ gql: vi.fn(), calls: [] as { op: string; vars: Record<string, unknown> }[] }));
const held = vi.hoisted(() => new Set<string>());
vi.mock('$lib/tool/can-any', () => ({ canAny: (...p: string[]) => p.some((x) => held.has(x)) }));
vi.mock('$env/dynamic/public', () => ({ env: {} }));
vi.mock('$lib/api', async (orig) => ({ ...(await orig<typeof import('$lib/api')>()), gql: (...a: unknown[]) => gql(...a), onSignedOut: () => () => {} }));

const SEEDED = {
  id: 'emote-import', name: 'Imported emotes', event: 'emotes.imported', enabled: true, oncePerAccount: true, startsAt: null, endsAt: null,
  givesCampaignId: null, givesTrigger: 'EMOTE_IMPORT', fired: 412, lastFiredAt: '2026-12-06T10:00:00.000Z', createdAt: '2026-12-01T00:00:00.000Z', updatedAt: '2026-12-01T00:00:00.000Z',
  json: '{\n  "version": 1,\n  "id": "emote-import"\n}',
};
const UNFIRED = { ...SEEDED, id: 'kick-welcome', name: 'Signed up with Kick', event: 'account.created', enabled: false, givesTrigger: null, givesCampaignId: 'CIMPORT', fired: 0, lastFiredAt: null };
const CATALOG = {
  version: 1,
  events: [
    { name: 'emotes.uploaded', description: 'An emote was uploaded.', template: '{\n  "version": 1,\n  "gives": { "campaign": "PASTE_CAMPAIGN_ID" }\n}', fields: [{ name: 'uploads_total', kind: 'INTEGER', description: 'Uploads.', ops: ['gte'], values: [] }] },
  ],
};
const campaigns = [
  { id: 'CIMPORT', name: 'Import trial', trigger: 'EMOTE_IMPORT', enabled: true, startsAt: '2026-12-01T00:00:00Z', endsAt: null },
  { id: 'CRULES', name: 'Uploaders', trigger: 'RULES', enabled: true, startsAt: '2026-12-01T00:00:00Z', endsAt: null },
];

beforeEach(() => {
  held.clear();
  held.add('campaigns.manage');
  calls.length = 0;
  gql.mockReset().mockImplementation(async (q: unknown, vars: Record<string, unknown> = {}) => {
    const op = String(q).match(/(?:query|mutation)\s+(\w+)/)?.[1] ?? '';
    calls.push({ op, vars });
    switch (op) {
      case 'CampaignRules': return { campaignRules: [SEEDED, UNFIRED] };
      case 'CampaignRuleCatalog': return { campaignRuleCatalog: CATALOG };
      case 'ValidateCampaignRule': {
        const json = String(vars.json);
        if (json.includes('PASTE_CAMPAIGN_ID') || !json.includes('"version"')) {
          return { validateCampaignRule: { ok: false, problems: [{ path: 'gives.campaign', message: 'Put a campaign’s id here.' }], json: null, notes: [] } };
        }
        return { validateCampaignRule: { ok: true, problems: [], json, notes: ['The rule is off.'] } };
      }
      case 'ImportCampaignRule': return { importCampaignRule: { ...SEEDED, id: 'uploads', name: 'Uploads', event: 'emotes.uploaded', givesCampaignId: 'CRULES', givesTrigger: null, fired: 0, lastFiredAt: null, json: String(vars.json) } };
      case 'SetCampaignRuleEnabled': return { setCampaignRuleEnabled: { ...SEEDED, enabled: vars.enabled } };
      case 'DeleteCampaignRule': return { deleteCampaignRule: true };
      default: throw new Error(`unexpected ${op}`);
    }
  });
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute('open');
    this.dispatchEvent(new Event('close'));
  };
});

const dialog = () => document.querySelector('dialog') as HTMLDialogElement;
const area = () => dialog().querySelector('textarea') as HTMLTextAreaElement;
const save = () => within(dialog()).getByRole('button', { name: 'Save' }) as HTMLButtonElement;

describe('trigger rules', () => {
  it('lists each rule with its event, what it opens and how often it fired', async () => {
    render(TriggerRules, { campaigns });
    const row = (await screen.findByText('Imported emotes')).closest('tr')!;
    expect(row.textContent).toContain('emote-import');
    expect(row.textContent).toContain('emotes.imported');
    expect(row.textContent).toContain('Opens every “Imported emotes” campaign');
    expect(row.textContent).toContain('Fired for 412 accounts');
    expect(within(row).getByRole('switch', { name: 'Imported emotes on' })).toHaveProperty('checked', true);
  });

  it('checks the JSON live, lists problems with their path, and saves only a valid rule', async () => {
    render(TriggerRules, { campaigns });
    await fireEvent.click(await screen.findByRole('button', { name: /Import JSON/ }));
    expect(dialog().hasAttribute('open')).toBe(true);
    expect(save().disabled).toBe(true);

    // The template, with no campaign picked, keeps the placeholder: the check names its path.
    await fireEvent.change(within(dialog()).getByLabelText('Campaign'), { target: { value: '' } });
    await fireEvent.click(within(dialog()).getByRole('button', { name: 'Template' }));
    expect(area().value).toContain('PASTE_CAMPAIGN_ID');
    await waitFor(() => expect(dialog().textContent).toContain('gives.campaign'));
    expect(area().getAttribute('aria-invalid')).toBe('true');
    expect(save().disabled).toBe(true);

    // Picking the campaign fills its id in; then it is valid and saves.
    await fireEvent.change(within(dialog()).getByLabelText('Campaign'), { target: { value: 'CRULES' } });
    await fireEvent.click(within(dialog()).getByRole('button', { name: 'Template' }));
    expect(area().value).toContain('"CRULES"');
    await waitFor(() => expect(dialog().textContent).toContain('Valid. Save makes a new trigger.'));
    expect(dialog().textContent).toContain('The rule is off.');
    await waitFor(() => expect(save().disabled).toBe(false));
    await fireEvent.click(save());
    await waitFor(() => expect(calls.some((c) => c.op === 'ImportCampaignRule')).toBe(true));
    expect(String(calls.find((c) => c.op === 'ImportCampaignRule')!.vars.json)).toContain('CRULES');
    await waitFor(() => expect(dialog().hasAttribute('open')).toBe(false));
    expect(await screen.findByText('Uploads')).toBeTruthy();
    expect(screen.getByText('Opens Uploaders')).toBeTruthy();
  });

  it('opens a rule’s JSON for editing, and switches it', async () => {
    render(TriggerRules, { campaigns });
    const row = (await screen.findByText('Imported emotes')).closest('tr')!;
    await fireEvent.click(within(row).getByRole('button', { name: /^Edit/ }));
    expect(area().value).toBe(SEEDED.json);
    await waitFor(() => expect(dialog().textContent).toContain('Save replaces the trigger “emote-import”.'));
    await fireEvent.click(within(dialog()).getByRole('button', { name: 'Cancel' }));

    await fireEvent.click(within(row).getByRole('switch'));
    await waitFor(() => expect(calls.find((c) => c.op === 'SetCampaignRuleEnabled')?.vars).toEqual({ id: 'emote-import', enabled: false }));
  });

  it('offers Delete only for a rule that never fired (one that did is switched off instead)', async () => {
    render(TriggerRules, { campaigns });
    const fired = (await screen.findByText('Imported emotes')).closest('tr')!;
    expect(within(fired).queryByRole('button', { name: /^Delete/ })).toBeNull();
    const unfired = screen.getByText('Signed up with Kick').closest('tr')!;
    await fireEvent.click(within(unfired).getByRole('button', { name: /^Delete/ }));
    const bubble = await screen.findByRole('alertdialog', { hidden: true });
    await fireEvent.click(within(bubble).getByRole('button', { name: 'Delete it', hidden: true }));
    await waitFor(() => expect(calls.find((c) => c.op === 'DeleteCampaignRule')?.vars).toEqual({ id: 'kick-welcome' }));
    await waitFor(() => expect(screen.queryByText('Signed up with Kick')).toBeNull());
  });
});

describe('with a finer permission', () => {
  const open = async (...p: string[]) => {
    held.clear();
    for (const x of p) held.add(x);
    render(TriggerRules, { campaigns });
    await screen.findByText('Signed up with Kick');
  };

  it('viewing offers no change', async () => {
    await open('campaigns.view');
    expect(screen.queryByRole('button', { name: /Import JSON|^Edit|^Delete/ })).toBeNull();
    for (const s of screen.getAllByRole('switch')) expect((s as HTMLInputElement).disabled).toBe(true);
    expect(screen.getAllByRole('button', { name: /^Copy JSON/ }).length).toBe(2);
  });

  it('deleting is apart from editing', async () => {
    await open('campaigns.edit');
    expect(screen.getAllByRole('button', { name: /^Edit/ }).length).toBe(2);
    expect(screen.queryByRole('button', { name: /^Delete/ })).toBeNull();
  });
});
