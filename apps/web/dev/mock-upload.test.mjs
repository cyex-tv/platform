// The mock's upload route reads the multipart form as UTF-8, so names in any script and emoji
// arrive whole (they were mojibake when it was read as latin1).
import { spawn } from 'node:child_process';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { ALL } from './mock/emotes.mjs';
import { freePort } from './free-port.mjs';

const PORT = await freePort();
let child;

beforeAll(async () => {
  child = spawn(process.execPath, ['dev/mock-api.mjs'], { env: { ...process.env, PORT: String(PORT) }, stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      await fetch(`http://localhost:${PORT}/mock/nothing`);
      return;
    } catch {
      await new Promise((r) => setTimeout(r, 100));
    }
  }
  throw new Error('mock did not start');
}, 15000);

afterAll(() => child?.kill());

async function upload(name, fields = {}) {
  const form = new FormData();
  form.set('name', name);
  for (const [k, v] of Object.entries(fields)) form.set(k, v);
  form.set('file', new Blob([new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0xff, 0xfe])], { type: 'image/png' }), 'a.png');
  return fetch(`http://localhost:${PORT}/v1/emotes`, { method: 'POST', body: form, headers: { cookie: 'mock_session=1' } });
}

describe('mock POST /v1/emotes', () => {
  it('keeps right-to-left and emoji names whole', async () => {
    for (const name of ['مرحبا', 'שלום', 'catJAM😀', '猫ジャム']) {
      const res = await upload(name);
      expect(res.status).toBe(202);
      expect((await res.json()).name).toBe(name);
    }
  });

  it('never answers a name of hang (for the stall and Cancel checks)', async () => {
    const out = await Promise.race([upload('hang').then(() => 'answered'), new Promise((r) => setTimeout(() => r('silent'), 800))]);
    expect(out).toBe('silent');
  });

  // A seasonal version (ADR 0063): both fields, public; the link waits in review for the emote.
  it('takes a seasonal version and refuses one that is private or missing a field', async () => {
    const original = ALL[30].id;
    expect((await upload('peepoSnow', { seasonal_season: 'christmas', seasonal_original: original })).status).toBe(202);
    for (const fields of [{ seasonal_season: 'christmas' }, { seasonal_season: 'christmas', seasonal_original: original, private: 'true' }]) {
      const res = await upload('peepoSnow', fields);
      expect(res.status).toBe(400);
      expect((await res.json()).error).toBe('bad_seasonal_upload');
    }
    expect((await (await upload('peepoSnow', { seasonal_season: 'nope', seasonal_original: original })).json()).error).toBe('unknown_season');
  });
});

describe('mock duplicate check', () => {
  it('asks once for a lookalike and goes ahead with upload_anyway', async () => {
    const asked = await upload('lookalike');
    expect(asked.status).toBe(409);
    const body = await asked.json();
    expect(body.error).toBe('looks_like_existing');
    expect(body.matches.length).toBeGreaterThan(0);
    expect(body.matches.length).toBeLessThanOrEqual(3);
    expect(body.matches[0].similarity).toBeGreaterThanOrEqual(90);
    expect(body.matches[0].emote.name).toBeTruthy();
    expect((await upload('lookalike', { upload_anyway: 'true' })).status).toBe(202);
  });

  it('refuses an identical picture whatever upload_anyway says', async () => {
    for (const fields of [{}, { upload_anyway: 'true' }]) {
      const res = await upload('duplicate', fields);
      expect(res.status).toBe(409);
      const body = await res.json();
      expect(body.error).toBe('duplicate_emote');
      expect(body.matches[0].similarity).toBe(100);
    }
  });
});
