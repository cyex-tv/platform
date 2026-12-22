// Button heights frame by frame after a reload, plus layout shifts with their sources, on a built
// site against the dev mock. HYBRID=1 plays a touchscreen laptop used with a mouse (the device says
// "finger", the mouse moves): before the 2026/12/22 fix every control painted at 44px and dropped to
// 36px about a second in; now the pointer last used is remembered (lib/shell/input.ts) and nothing
// changes height. MOBILE=1 plays a phone (44px throughout). A height listed as CHANGED is a jump,
// except an entrance animation's scale (a few px over ~100ms, with no layout shift).
//
//   MOCK_ADMIN=1 PORT=8911 SITE_ORIGIN=http://localhost:5911 node dev/mock-api.mjs
//   PUBLIC_API_URL=http://localhost:8911 npm run build
//   PORT=5911 ORIGIN=http://localhost:5911 PUBLIC_API_URL=http://localhost:8911 node build/index.js
//   msedge --headless=new --remote-debugging-port=9911 --user-data-dir=<tmp> about:blank
//   HYBRID=1 SITE=http://localhost:5911 API=http://localhost:8911 CDP=9911 node dev/e2e/button-heights.mjs me/settings/account me/emotes admin
const SITE = process.env.SITE ?? 'http://localhost:5911';
const API = process.env.API ?? 'http://localhost:8911';
const CDP = Number(process.env.CDP ?? 9911);
const LAT = Number(process.env.LAT ?? 120);
const MOBILE = process.env.MOBILE === '1';
const paths = process.argv.slice(2);

const tabs = await (await fetch(`http://127.0.0.1:${CDP}/json`)).json();
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 0;
const pend = new Map();
ws.addEventListener('message', (e) => {
  const m = JSON.parse(e.data);
  if (m.id && pend.has(m.id)) { const { res, rej } = pend.get(m.id); pend.delete(m.id); m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result); }
});
const send = (method, params = {}) => new Promise((res, rej) => { const i = ++id; pend.set(i, { res, rej }); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expr) => { const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description); return r.result.value; };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

await send('Network.enable'); await send('Page.enable'); await send('Runtime.enable');
await send('Network.setCookie', { name: 'mock_session', value: '1', url: API });
await send('Network.emulateNetworkConditions', { offline: false, latency: LAT, downloadThroughput: 2_000_000, uploadThroughput: 1_000_000 });
await send('Emulation.setDeviceMetricsOverride', MOBILE ? { width: 390, height: 844, deviceScaleFactor: 3, mobile: true } : { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false });
if (process.env.HYBRID === '1') { await send('Emulation.setEmulatedMedia', { features: [{ name: 'hover', value: 'none' }, { name: 'pointer', value: 'coarse' }] }); setInterval(() => send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 700 + Math.random() * 4, y: 500, pointerType: 'mouse' }).catch(() => {}), 1500); }
if (MOBILE) await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
await send('Page.addScriptToEvaluateOnNewDocument', { source: `
  window.__rec = { frames: [], shifts: [] };
  if (${process.env.HYBRID === '1'}) { const nm = window.matchMedia.bind(window); window.matchMedia = (q) => { const l = nm(q); if (/pointer: coarse/.test(q)) Object.defineProperty(l, 'matches', { value: true }); return l; }; }
  const t0 = performance.now();
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__rec.shifts.push({ t: Math.round(e.startTime), v: +e.value.toFixed(4), src: (e.sources || []).map((s) => { const n = s.node; const d = n && n.nodeType === 1 ? n.tagName.toLowerCase() + (n.className && typeof n.className === 'string' ? '.' + n.className.trim().split(/\\s+/).join('.') : '') + ' "' + (n.textContent || '').trim().slice(0, 30) + '"' : String(n && n.nodeName); return d + ' ' + s.previousRect.height + '->' + s.currentRect.height; }) }); }).observe({ type: 'layout-shift', buffered: true }); } catch {}
  const tick = () => {
    const bs = [...document.querySelectorAll('button, a.ui-btn, a.btn')].filter((b) => b.getClientRects().length);
    const hs = {};
    for (const b of bs) { const k = (b.className || 'none').toString().replace(/svelte-\\w+/g, '').trim().replace(/\\s+/g, '.') + ' "' + (b.textContent || '').trim().slice(0, 18) + '"'; hs[k] = Math.round(b.getBoundingClientRect().height * 10) / 10; }
    window.__rec.frames.push({ t: Math.round(performance.now() - t0), hs, input: document.documentElement.dataset.input, ss: document.styleSheets.length });
    if (performance.now() - t0 < 5000) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
` });

for (const p of paths) {
  // Warm load (so caches match a reload), then the measured reload.
  await send('Page.navigate', { url: SITE + "/" + p.replace(/^\/+/, "") }); await wait(3000);
  await send('Page.reload', {}); await wait(5500);
  const rec = await ev('window.__rec');
  // Per button: the sequence of heights it went through (with times).
  const seq = {};
  for (const f of rec.frames) for (const [k, h] of Object.entries(f.hs)) { const s = (seq[k] ??= []); if (!s.length || s[s.length - 1][1] !== h) s.push([f.t, h]); }
  console.log('\n== ' + p + ' frames=' + rec.frames.length + ' input first=' + rec.frames[0]?.input + ' last=' + rec.frames.at(-1)?.input + ' coarse=' + await ev("matchMedia('(hover: none) and (pointer: coarse)').matches"));
  for (const [k, s] of Object.entries(seq)) if (s.length > 1) console.log('  CHANGED', k, JSON.stringify(s));
  const stable = Object.entries(seq).filter(([, s]) => s.length === 1).map(([k, s]) => `${k}=${s[0][1]}@${s[0][0]}`);
  console.log('  stable:', stable.slice(0, 12).join(' | '), stable.length > 12 ? `(+${stable.length - 12})` : '');
  console.log('  shifts:', rec.shifts.length ? '' : 'none');
  for (const s of rec.shifts) console.log('   ', s.t, s.v, s.src.join(' ; '));
}
ws.close(); process.exit(0);
