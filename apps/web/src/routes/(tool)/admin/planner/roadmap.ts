import { BARS } from '$lib/home/logo';

export const stages = { doing: 'In progress', todo: 'Planned', blocked: 'On hold', done: 'Done' };
export type Entry = { title: string; status: string };
export const limit = 12;

// Project only the fields the manager reviewed. No task objects enter the renderer.
export function publication(items: Entry[]) {
  if (!items.length || items.length > limit) return [];
  return items.map(({title,status}) => ({title: title.trim(), status}))
    .filter(e => e.title && Object.hasOwn(stages, e.status));
}

export function lines(text: string, fits: (line: string) => boolean) {
  const result: string[] = [];
  let line = '';
  for (const word of text.trim().split(/\s+/)) {
    if (line && fits(line + ' ' + word)) { line += ' ' + word; continue; }
    if (line) result.push(line);
    line = '';
    for (const ch of word) {
      if (line && !fits(line + ch)) { result.push(line); line = ''; }
      line += ch;
    }
  }
  if (line) result.push(line);
  return result;
}

export function poster(canvas: HTMLCanvasElement, heading: string, entries: Entry[], light: boolean, stamp = '') {
  const ctx = canvas.getContext('2d');
  if (!ctx) throw Error('Canvas unavailable');
  const ink = light ? '#101318' : '#f5f6fa', dim = light ? '#565d69' : '#a7afbe';
  const accent = light ? '#0054d9' : '#79aaff';
  const text = '500 36px Arial, sans-serif';
  ctx.font = text;
  const rows = Object.entries(stages).flatMap(([key, label]) =>
    entries.filter(e => e.status === key).map((e,i) => ({
      label: i ? '' : label, lines: lines(e.title, s => ctx.measureText(s).width <= 1100),
    })));
  ctx.font = 'bold 64px Arial, sans-serif';
  const title = lines(heading, s => ctx.measureText(s).width <= 1450);
  const top = 150 + 74 * title.length;
  canvas.width = 1600;
  canvas.height = top + rows.reduce((h,r) => h + 44 * r.lines.length + 40 + (r.label ? 18 : 0), 0) + 72;
  ctx.fillStyle = light ? '#f5f6f8' : '#090a0d';
  ctx.fillRect(0,0,canvas.width,canvas.height);
  ctx.lineWidth = 3;
  for (const b of BARS) {
    ctx.strokeStyle = b.lit ? accent : ink;
    ctx.strokeRect(65 + b.x * 2, 42 + b.y * 2, b.w * 2, b.h * 2);
  }
  ctx.fillStyle = ink;
  ctx.font = 'bold 36px Arial, sans-serif';
  ctx.fillText('cyex.tv', 145, 86);
  ctx.textAlign = 'right';
  ctx.font = 'bold 24px Arial, sans-serif';
  ctx.fillStyle = dim;
  ctx.fillText('PRODUCT ROADMAP', 1528, 82);
  if (stamp) {
    ctx.font = '26px Arial, sans-serif';
    ctx.fillText('Snapshot  ·  ' + stamp, 1528, canvas.height - 28);
  }
  ctx.textAlign = 'left';
  ctx.font = 'bold 64px Arial, sans-serif';
  ctx.fillStyle = ink;
  title.forEach((s,i) => ctx.fillText(s, 70, 182 + 74*i));
  let y = top;
  for (const row of rows) {
    if (row.label) {
      y += 18;
      ctx.fillStyle = accent;
      ctx.fillRect(72,y+32,12,12);
      ctx.font = 'bold 32px Arial, sans-serif';
      ctx.fillText(row.label,106,y+50);
    }
    ctx.fillStyle = light ? '#ffffff' : '#14171e';
    ctx.fillRect(365,y,1163,row.lines.length*44+36);
    ctx.fillStyle = ink;
    ctx.font = text;
    row.lines.forEach((s,i) => ctx.fillText(s,393,y+52+44*i));
    y += row.lines.length*44+40;
  }
}
