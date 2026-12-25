// The mock's emote imports (ADR 0043): the three sources, a preview with mixed statuses (a wide
// emote, private and already imported ones), a job that moves on each read until it is done and
// leaves a notification, one running import at a time, and the sign-up prompt that shows once.
import { spawn } from 'node:child_process';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { freePort } from './free-port.mjs';

const PORT = await freePort();
const BASE = `http://localhost:${PORT}`;
let child;

beforeAll(async () => {
  child = spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(PORT), MOCK_IMPORT_UNAVAILABLE: '' }, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`${BASE}/mock/nothing`);
      return;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  throw new Error('mock did not start');
}, 15000);
afterAll(() => child?.kill());

async function gql(query, variables = {}, cookie = 'mock_session=1') {
  const res = await fetch(`${BASE}/v1/gql`, { method: 'POST', headers: { 'content-type': 'application/json', cookie }, body: JSON.stringify({ query, variables }) });
  return res.json();
}
const code = (r) => r.errors?.[0]?.extensions?.code;

const SOURCES = `query ImportSources { importSources { provider name available reason importable alreadyImported note runningJobId } }`;
const PREVIEW = `query ImportPreview($provider: ImportProvider!) { importPreview(provider: $provider) { provider maxPerImport emotes {
  externalId name publicListing personalUse personalReason private zeroWidth notes alreadyImported checked width height } } }`;
const START = `mutation StartImport($input: StartImportInput!) { startImport(input: $input) { id state total done imported skipped failed items { externalId outcome reason } } }`;
const JOB = `query ImportJob($id: String!) { importJob(id: $id) { id state total done imported skipped failed items { externalId name outcome reason emoteId } } }`;
const NOTES = `query MyNotifications { myNotifications { kind payload } }`;

describe('mock imports', () => {
  it('lists the three providers, with the BTTV note', async () => {
    const r = await gql(SOURCES);
    const s = r.data.importSources;
    expect(s.map((x) => x.provider)).toEqual(['SEVEN_TV', 'BTTV', 'FFZ']);
    expect(s.every((x) => x.available)).toBe(true);
    expect(s[0]).toMatchObject({ importable: 7, alreadyImported: 2 });
    expect(s[1].note).toMatch(/shared into other channels/);
  });

  it('previews mixed statuses: wide, private, NSFW and already imported', async () => {
    const r = await gql(PREVIEW, { provider: 'SEVEN_TV' });
    const by = Object.fromEntries(r.data.importPreview.emotes.map((e) => [e.name, e]));
    expect(by.longCatWide).toMatchObject({ publicListing: 'APPROVED', personalUse: 'DENIED', personalReason: "Personal emotes can't be wider than 3:1." });
    expect(by.myDraft).toMatchObject({ private: true, checked: true });
    expect(by.spicyOne.publicListing).toBe('PENDING');
    expect(by.oldFriend).toMatchObject({ alreadyImported: true, checked: false });
    expect(by.overlayHat.zeroWidth).toBe(true);
    expect(r.data.importPreview.maxPerImport).toBe(1000);
  });

  it('runs a job that progresses to done, one at a time, and notifies', async () => {
    const ids = ['01HSTVMOCK0000000000000001', '01HSTVMOCK0000000000000003', '01HSTVMOCK0000000000000005', '01HSTVMOCK0000000000000008', 'NOTMINE1'];
    const started = await gql(START, { input: { provider: 'SEVEN_TV', externalIds: ids } });
    const job = started.data.startImport;
    expect(job).toMatchObject({ state: 'RUNNING', total: 5, done: 0 });
    expect(code(await gql(START, { input: { provider: 'FFZ' } }))).toBe('import_running');
    expect((await gql(SOURCES)).data.importSources[0].runningJobId).toBe(job.id);

    const first = (await gql(JOB, { id: job.id })).data.importJob;
    expect(first.state).toBe('RUNNING');
    expect(first.done).toBe(3);
    const last = (await gql(JOB, { id: job.id })).data.importJob;
    expect(last).toMatchObject({ state: 'DONE', total: 5, done: 5, imported: 2, skipped: 2, failed: 1 });
    const out = Object.fromEntries(last.items.map((i) => [i.externalId, i]));
    expect(out['01HSTVMOCK0000000000000008'].reason).toBe('Already imported.');
    expect(out.NOTMINE1.outcome).toBe('SKIPPED');
    expect(out['01HSTVMOCK0000000000000001'].emoteId).toBeTruthy();

    const notes = (await gql(NOTES)).data.myNotifications;
    const done = notes.find((n) => n.kind === 'emote.import_finished');
    expect(JSON.parse(done.payload)).toMatchObject({ provider: '7tv', imported: 2, skipped: 2, failed: 1 });
    // What came in is marked in the preview now.
    const after = (await gql(PREVIEW, { provider: 'SEVEN_TV' })).data.importPreview.emotes;
    expect(after.find((e) => e.name === 'pepeJAM').alreadyImported).toBe(true);
  });

  it('shows the sign-up prompt once', async () => {
    const seen = `query Me { me { id importPromptSeen } }`;
    expect((await gql(seen)).data.me.importPromptSeen).toBe(false);
    expect((await gql(`mutation DismissImportPrompt { dismissImportPrompt }`)).data.dismissImportPrompt).toBe(true);
    expect((await gql(seen)).data.me.importPromptSeen).toBe(true);
  });
});
