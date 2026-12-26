// The pictures of the help articles (static/help, listed in src/lib/help/pictures.ts): the real pages
// in a real browser (Edge over CDP) against the dev mock's help scene (MOCK_HELP=1), dark and light.
// Run it again when a page in a picture changes. ONLY=<name>[,<name>] takes just those; OUT=<dir>
// saves elsewhere.
//
//   MOCK_HELP=1 MOCK_ANNOUNCE=0 MOCK_KICK=1 MOCK_DASHBOARD=1 MOCK_SUBSCRIPTION=active \
//     PORT=8787 SITE_ORIGIN=http://localhost:5272 node dev/mock-api.mjs
//   PUBLIC_API_URL=http://localhost:8787 npx vite dev --port 5272
//   msedge --headless=new --remote-debugging-port=5472 --user-data-dir=<tmp> --hide-scrollbars about:blank
//   node dev/e2e/help-pictures.mjs
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';
import { SHOTS } from './help-shots.mjs';

const SITE = process.env.SITE ?? 'http://localhost:5272';
const API = process.env.API ?? 'http://localhost:8787';
const here = dirname(fileURLToPath(import.meta.url));
const OUT = process.env.OUT ?? join(here, '../../static/help');
const only = (process.env.ONLY ?? '').split(',').filter(Boolean);
mkdirSync(OUT, { recursive: true });
// The size of each picture, for the page to keep its place while it loads.
const SIZES = join(here, '../../src/lib/help/picture-sizes.json');
const sizes = existsSync(SIZES) ? JSON.parse(readFileSync(SIZES, 'utf8')) : {};

// The element a step or a frame names: a selector, [selector, text] for the first one saying that,
// or [selector, text, up] for its closest `up`.
const find = (t) => {
  const [sel, text, up] = Array.isArray(t) ? t : [t];
  return `[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.getClientRects().length && ${text ? `(e.getAttribute('aria-label') ?? '').concat(' ', e.textContent).includes(${JSON.stringify(text)})` : 'true'})${up ? `?.closest(${JSON.stringify(up)})` : ''}`;
};

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** A fresh tab for every picture. */
async function openTab() {
  const cdp = `http://127.0.0.1:${process.env.CDP ?? 5472}/json`;
  const tab = await (await fetch(`${cdp}/new?about:blank`, { method: 'PUT' })).json();
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener('open', r));
  let id = 0;
  const pend = new Map();
  ws.addEventListener('message', (e) => {
    const m = JSON.parse(e.data);
    if (m.method === 'Page.javascriptDialogOpening') ws.send(JSON.stringify({ id: ++id, method: 'Page.handleJavaScriptDialog', params: { accept: true } }));
    if (!m.id || !pend.has(m.id)) return;
    const { res, rej } = pend.get(m.id);
    pend.delete(m.id);
    if (m.error) rej(new Error(JSON.stringify(m.error)));
    else res(m.result);
  });
  const send = (method, params = {}) => new Promise((res, rej) => {
    const n = ++id;
    const late = setTimeout(() => { pend.delete(n); rej(new Error(`${method}: no answer`)); }, 20000);
    pend.set(n, { res: (r) => { clearTimeout(late); res(r); }, rej: (x) => { clearTimeout(late); rej(x); } });
    ws.send(JSON.stringify({ id: n, method, params }));
  });
  const ev = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(`${expression.slice(0, 160)}: ${r.exceptionDetails.exception?.description}`);
    return r.result.value;
  };
  const until = async (expression, ms = 20000) => {
    for (const end = Date.now() + ms; Date.now() < end; await wait(100)) if (await ev(expression).catch(() => false)) return;
    throw new Error(`never true: ${expression.slice(0, 160)}`);
  };
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Network.enable');
  await send('Emulation.setFocusEmulationEnabled', { enabled: true });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  return { send, ev, until, close: async () => { ws.close(); await fetch(`${cdp}/close/${tab.id}`); } };
}

async function take(theme) {
  for (const [name, shot] of Object.entries(SHOTS).filter(([n]) => !only.length || only.includes(n))) {
  const { path, width = 1180, dialog, frame = dialog ? 'dialog[open]' : undefined, height = frame && !dialog ? 2600 : 900, steps = [], pad = dialog ? 0 : 12, max, left = 0, tall = 0, signedOut, scale = 2 } = shot;
  const { send, ev, until, close } = await openTab();
  await send('Page.addScriptToEvaluateOnNewDocument', { source: `try { localStorage.setItem('cyexTheme', '${theme}') } catch {}` });
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false });
  if (signedOut) await send('Network.deleteCookies', { name: 'mock_session', url: API });
  else await send('Network.setCookie', { name: 'mock_session', value: '1', url: API });
    try {
      await send('Page.navigate', { url: SITE + path });
      await until(`document.readyState === 'complete' && !!document.querySelector('main h1, main h2') && document.documentElement.dataset.theme ${theme === 'light' ? "=== 'light'" : "!== 'light'"}`);
      await wait(1200); // hydration
      // No fades: a tab in the background draws no frames, so one would be caught halfway.
      await ev(`document.head.insertAdjacentHTML('beforeend', '<style>.skip { display: none !important } * { transition: none !important }</style>')`);
      for (const s of steps) {
        if (s.file) {
          const file = join(mkdtempSync(join(tmpdir(), 'help-')), s.name);
          writeFileSync(file, Buffer.from(await (await fetch(s.file)).arrayBuffer()));
          const { root } = await send('DOM.getDocument');
          const { nodeId } = await send('DOM.querySelector', { nodeId: root.nodeId, selector: s.in });
          await send('DOM.setFileInputFiles', { nodeId, files: [file] });
        } else if (s.type) {
          await ev(`(${find(s.in)}).focus()`);
          await send('Input.insertText', { text: s.type });
        } else if (s.eval) await ev(s.eval);
        else {
          await until(`!!${find(s.click)}`);
          await ev(`(${find(s.click)}).click()`);
        }
        await wait(s.wait ?? 500);
      }
      if (!shot.focus) await ev(`document.activeElement?.blur()`);
      await until(`[...document.images].filter((i) => { const b = i.getBoundingClientRect(); return b.width && b.top < innerHeight && b.bottom > 0; }).every((i) => i.complete)`, 12000).catch(() => {});
      await wait(400);
      const box = frame ? await ev(`(() => { const e = ${find(frame)}; if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.x + scrollX, y: b.y + scrollY, width: b.width, height: b.height }; })()`) : { x: 0, y: 0, width, height };
      if (!box) throw new Error(`no ${JSON.stringify(frame)}`);
      const p = frame ? pad : 0;
      const clip = { x: Math.max(0, box.x - p - left), y: Math.max(0, box.y - p), width: Math.min(width, box.width + 2 * p + left), height: Math.min(Math.max(box.height + 2 * p, tall), max ?? Infinity), scale: 1 };
      const { data } = await send('Page.captureScreenshot', { format: 'png', clip, captureBeyondViewport: true });
      const file = await sharp(Buffer.from(data, 'base64')).webp({ quality: 82, effort: 6, smartSubsample: true }).toBuffer({ resolveWithObject: true });
      writeFileSync(join(OUT, `${name}-${theme}.webp`), file.data);
      if (theme === 'dark') {
        sizes[name] = [file.info.width / scale, file.info.height / scale].map(Math.round);
        console.log(`${name}: ${file.info.width}×${file.info.height}, ${(file.data.length / 1024).toFixed(0)} KB`);
      }
    } catch (e) {
      console.log(`${name} (${theme}) FAILED: ${e.message}`);
      process.exitCode = 1;
    }
    await close();
  }
}

await Promise.all(['dark', 'light'].map(take));
if (!process.env.OUT) writeFileSync(SIZES, `${JSON.stringify(Object.fromEntries(Object.entries(sizes).filter(([n]) => SHOTS[n]).sort()), null, 1)}\n`);
