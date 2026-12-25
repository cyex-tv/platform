// Writes the references that are Edge's own picture of a file, as an <img> draws it, in sRGB.
// Run here: node browser.js
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');

const names = ['tag-p3', 'tag-bt2020', 'tag-pq', 'tag-hlg', 'p3-420', 'p3-alpha'];
const tmp = fs.mkdtempSync(os.tmpdir() + '/avif-edge-').replace(/\\/g, '/');
fs.writeFileSync(tmp + '/page.html', '<p>');
const edge = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', [
  '--headless=new', '--disable-gpu', '--force-color-profile=srgb', '--remote-debugging-port=0',
  '--user-data-dir=' + tmp + '/profile', 'file:///' + tmp + '/page.html',
]);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

(async () => {
  let port;
  for (let i = 0; i < 100 && !port; i++) {
    await sleep(100);
    try { port = fs.readFileSync(tmp + '/profile/DevToolsActivePort', 'utf8').split('\n')[0]; } catch {}
  }
  await sleep(500);
  const tabs = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const waiting = {};
  ws.onmessage = (e) => { const m = JSON.parse(e.data); waiting[m.id]?.(m); };
  const send = (method, params) => new Promise((r) => { waiting[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  for (const name of names) {
    const file = fs.readFileSync(name + '.avif').toString('base64');
    const answer = await send('Runtime.evaluate', {
      awaitPromise: true,
      returnByValue: true,
      expression: `(async () => {
        const img = new Image();
        img.src = 'data:image/avif;base64,${file}';
        try { await img.decode(); } catch (e) { return { error: String(e) }; }
        const c = new OffscreenCanvas(img.naturalWidth, img.naturalHeight);
        c.getContext('2d').drawImage(img, 0, 0);
        const png = new Uint8Array(await (await c.convertToBlob()).arrayBuffer());
        return { size: [c.width, c.height], png: btoa(String.fromCharCode(...png)) };
      })()`,
    });
    const got = answer.result.result.value;
    console.log(name, got.error ?? got.size.join('x'));
    if (got.png) fs.writeFileSync(name + '.png', Buffer.from(got.png, 'base64'));
  }
  await send('Browser.close', {});
  ws.close();
})().catch((e) => { console.error(e); edge.kill(); process.exit(1); });
