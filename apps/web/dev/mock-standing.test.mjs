// The mock's upload standing settings (ADR 0070): public reads, who changed them only for staff,
// the write for staff only with the API's ranges and words, and the karma answers follow it.
import { spawn } from 'node:child_process';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { freePort } from './free-port.mjs';

const PORT = await freePort();
const BASE = `http://localhost:${PORT}`;
let child;

beforeAll(async () => {
  child = spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(PORT) }, stdio: 'ignore' });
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

const STAFF = 'mock_session=1; mock_admin=1';
const USER = 'mock_session=1';
async function gql(query, variables = {}, cookie = STAFF) {
  const headers = { 'content-type': 'application/json' };
  if (cookie) headers.cookie = cookie;
  const res = await fetch(`${BASE}/v1/gql`, { method: 'POST', headers, body: JSON.stringify({ query, variables }) });
  return res.json();
}
const code = (r) => r.errors?.[0]?.extensions?.code;

const READ = `query StandingSettings { standingSettings { threshold floor step2UpTo updatedAt updatedBy { displayName } } standingSettingsDefaults { threshold floor } }`;
const SET = `mutation SetStandingSettings($input: StandingSettingsInput!) { setStandingSettings(input: $input) { threshold floor updatedBy { displayName } } }`;
const DEFAULTS = { threshold: 100, floor: -50, decayFloor: 0, deniedPenalty: 3, removedPenalty: 10, decayPoints: 10, decayDays: 30, importedPoints: 1, step1Points: 1, step1UpTo: 10, step2Points: 2, step2UpTo: 20, step3Points: 3, seasonalMinPoints: 0 };

describe('standing settings', () => {
  it('are public, with the defaults beside them', async () => {
    const r = await gql(READ, {}, null);
    expect(r.data.standingSettings).toMatchObject({ threshold: 100, floor: -50, step2UpTo: 20, updatedBy: null });
    expect(r.data.standingSettingsDefaults).toEqual({ threshold: 100, floor: -50 });
  });

  it('change only for staff, within the API ranges', async () => {
    expect(code(await gql(SET, { input: DEFAULTS }, null))).toBe('signed_out');
    expect(code(await gql(SET, { input: DEFAULTS }, USER))).toBe('forbidden');
    const bad = await gql(SET, { input: { ...DEFAULTS, decayFloor: 100 } });
    expect(code(bad)).toBe('bad_standing_settings');
    expect(bad.errors[0].message).toBe('Decay floor must be between -50 and 99.');
    const ok = await gql(SET, { input: { ...DEFAULTS, threshold: 60 } });
    expect(ok.data.setStandingSettings.threshold).toBe(60);
    expect(ok.data.setStandingSettings.updatedBy.displayName).toBeTruthy();
    // Others see the numbers but not who changed them; the karma answers follow.
    expect((await gql(READ, {}, USER)).data.standingSettings).toMatchObject({ threshold: 60, updatedBy: null });
    expect((await gql(`query MyKarma { myKarma { threshold } }`, {}, USER)).data.myKarma.threshold).toBe(60);
    await gql(SET, { input: DEFAULTS });
  });
});
