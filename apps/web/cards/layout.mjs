import { createCanvas, GlobalFonts, loadImage, Path2D } from '@napi-rs/canvas';
import { marks } from './platforms.mjs';

GlobalFonts.registerFromPath('static/fonts/geist-latin-wght-normal.woff2', 'Geist');
const white = '#f6f8ff', dim = '#b1bdd1', dark = '#090b11';
const color = (value, fallback = white) => /^#[0-9a-f]{6}([0-9a-f]{2})?$/i.test(value) ? value : fallback;

function font(ctx, size, weight = 550, spacing = -.03) {
  ctx.font = weight + ' ' + size + 'px Geist, sans-serif';
  ctx.letterSpacing = size * spacing + 'px';
}

function fit(ctx, text, width, size, weight = 790, spacing = -.05) {
  font(ctx, size, weight, spacing);
  const scale = Math.min(1, width / Math.max(1, ctx.measureText(text).width + size * .08));
  font(ctx, Math.max(1, Math.floor(size * scale)), weight, spacing);
  return ctx.measureText(text);
}

function box(ctx, x, y, w, h, radius, fill) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, radius);
  ctx.fillStyle = fill;
  ctx.fill();
}

function portrait(ctx, asset, name, role, x, y, size) {
  const gap = size > 100 ? 4 : 3;
  box(ctx, x - gap * 2, y - gap * 2, size + gap * 4, size + gap * 4, 6 + gap * 2, color(role, '#45536e'));
  box(ctx, x - gap, y - gap, size + gap * 2, size + gap * 2, 6 + gap, dark);
  ctx.save();
  box(ctx, x, y, size, size, 6, '#25314a');
  ctx.clip();
  if (asset) {
    const pic = asset.canvas;
    const side = Math.min(pic.width, pic.height);
    ctx.drawImage(pic, (pic.width - side) / 2, (pic.height - side) / 2, side, side, x, y, size, size);
  } else {
    font(ctx, size * .56, 700);
    ctx.fillStyle = white;
    ctx.textAlign = 'center';
    ctx.fillText(Array.from(name || '?')[0], x + size / 2, y + size * .7);
  }
  ctx.restore();
}

function counter(ctx, total, label) {
  font(ctx, 28, 500);
  const x = 938 - ctx.measureText(label).width;
  ctx.fillStyle = dim;
  ctx.fillText(label, x, 451);
  const width = Math.min(210, fit(ctx, total, 210, 44, 700).width);
  ctx.fillStyle = white;
  ctx.fillText(total, x - width - 11, 454, 210);
  return x - width - 44;
}

function connections(ctx, links, end) {
  const list = links.filter(l => Object.hasOwn(marks, l.platform)).slice(0, 3);
  const width = end - 56;
  function rows(size) {
    font(ctx, size);
    const lines = [[]];
    let used = 0;
    for (const { platform, login } of list) {
      const text = '@' + login;
      const w = ctx.measureText(text).width + size * 1.5;
      if (used && used + w > width) { lines.push([]); used = 0; }
      lines.at(-1).push({ text, platform, w });
      used += w + 26;
    }
    return lines;
  }
  let size = 31;
  let lines = rows(size);
  while (size > 21 && (lines.length > (size > 26 ? 1 : 2) || lines.some(r => r.some(item => item.w > width)))) lines = rows(--size);
  lines.forEach((line, i) => {
    let x = 56;
    const y = 440 + (i - (lines.length - 1) / 2) * (size + 12);
    for (const item of line) {
      ctx.save();
      ctx.translate(x, y - size * .55);
      ctx.scale(size * 1.1 / 24, size * 1.1 / 24);
      ctx.fillStyle = '#bdcaff';
      ctx.fill(new Path2D(marks[item.platform]));
      ctx.restore();
      ctx.fillStyle = white;
      ctx.fillText(item.text, x + size * 1.5, y + size * .33, end - x - size * 1.5);
      x += item.w + 26;
    }
  });
}

function chips(ctx, items, x, y, max) {
  font(ctx, 26, 630);
  const limit = x + max;
  for (let i = 0; i < items.length; i++) {
    const c = color(items[i].color, '#aecbff').slice(0, 7);
    let text = items[i].name;
    const more = i < items.length - 1 && x + ctx.measureText(text).width + 105 > limit;
    if (more) text = '+' + (items.length - i);
    const w = Math.min(limit - x, Math.ceil(ctx.measureText(text).width) + 32);
    if (w < 34) break;
    box(ctx, x, y, w, 44, 8, c + '86');
    box(ctx, x + 2, y + 2, w - 4, 40, 6, '#0b0d14');
    box(ctx, x + 2, y + 2, w - 4, 40, 6, c + '2a');
    ctx.fillStyle = c;
    ctx.fillText(text, x + 16, y + 31, w - 30);
    if (more) break;
    x += w + 10;
  }
}

function paintFill(ctx, paint, w, h) {
  if (!paint) return white;
  if (!paint.stops?.length) return color(paint.color);
  const a = (paint.angle || 0) * Math.PI / 180;
  const x = Math.sin(a), y = -Math.cos(a);
  const length = (w * Math.abs(x) + h * Math.abs(y)) / 2;
  const gradient = paint.kind === 'RADIAL_GRADIENT'
    ? ctx.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, Math.hypot(w, h) / 2)
    : ctx.createLinearGradient(w / 2 - x * length, h / 2 - y * length, w / 2 + x * length, h / 2 + y * length);
  for (const stop of paint.stops) gradient.addColorStop(Math.min(1, Math.max(0, stop.at)), color(stop.color));
  return gradient;
}

function identity(ctx, card, media) {
  const x = media.badge ? 354 : 286;
  const max = 944 - x;
  const y = card.paint?.name ? (card.roles.length ? 242 : 270) : (card.roles.length ? 218 : 249);
  const m = fit(ctx, card.name, max, 90);
  const ascent = ctx.measureText(/^[A-Z0-9_]+$/.test(card.name) ? 'H' : 'x').actualBoundingBoxAscent;
  const mid = y - ascent / 2;
  const badgeY = Math.round(mid - 28);
  const badge = target => target.drawImage(media.badge.canvas, 286, badgeY, 56, 56);
  if (media.badge && !media.badge.duration) badge(ctx);
  ctx.strokeStyle = dark;
  ctx.lineWidth = 5;
  ctx.lineJoin = 'round';
  ctx.strokeText(card.name, x, y, max);
  const w = Math.max(1, Math.min(max, Math.ceil(m.width + 5)));
  const h = Math.max(1, Math.ceil(m.actualBoundingBoxAscent + m.actualBoundingBoxDescent));
  const top = y - m.actualBoundingBoxAscent;
  const nameFont = ctx.font, spacing = ctx.letterSpacing;
  const fill = target => {
    target.save();
    target.font = nameFont;
    target.letterSpacing = spacing;
    target.translate(x, top);
    applyPaint(target, card.paint, media.texture, w, h);
    target.fillText(card.name, 0, m.actualBoundingBoxAscent, max);
    target.restore();
  };
  if (!media.texture?.duration) fill(ctx);
  const draw = target => {
    if (media.badge?.duration) badge(target);
    if (media.texture?.duration) fill(target);
  };
  const region = media.texture?.duration
    ? [260, 80, Math.min(740, Math.max(380, x + w + 32 - 260)), 275]
    : [286, badgeY, 56, 56];
  return { draw, region };
}

function applyPaint(ctx, paint, texture, w, h) {
  if (texture) {
    const img = texture.canvas;
    const scale = Math.max(w / img.width, h / img.height);
    const pattern = ctx.createPattern(img, 'no-repeat');
    pattern.setTransform({ a: scale, d: scale, b: 0, c: 0, e: (w - img.width * scale) / 2, f: (h - img.height * scale) / 2 });
    ctx.fillStyle = pattern;
  } else ctx.fillStyle = paintFill(ctx, paint, w, h);
}

// Measure once per card, including animated paints. Leave the logo its own space.
function paintPreview(ctx, card, texture) {
  const paint = card.paint;
  const y = card.roles.length ? 96 : 124;
  font(ctx, 30, 680);
  const width = Math.min(344, Math.ceil(ctx.measureText(paint.name).width) + 36);
  const available = width - 34;
  let text = paint.name;
  font(ctx, 23, 680);
  if (ctx.measureText(text).width > available) {
    let prefix = '';
    for (const ch of text) {
      if (ctx.measureText(prefix + ch + '\u2026').width > available) break;
      prefix += ch;
    }
    text = prefix + '\u2026';
  }
  const size = Math.min(30, Math.floor(23 * available / Math.max(1, ctx.measureText(text).width)));
  // The label and its blurred shadow stay fixed over the moving swatch.
  const label = createCanvas(width, 50);
  const ink = label.getContext('2d');
  box(ink, 0, 0, width, 50, 8, '#00000060');
  ink.shadowColor = '#000';
  ink.shadowBlur = 4;
  ink.fillStyle = white;
  font(ink, size, 680);
  ink.fillText(text, 17, 25 + size * .34, available);
  return target => {
    target.save();
    target.translate(286, y);
    applyPaint(target, paint, texture, width, 50);
    box(target, 0, 0, width, 50, 8, target.fillStyle);
    target.drawImage(label, 0, 0);
    target.restore();
  };
}

function emote(ctx, card, media) {
  const pic = media.image.canvas;
  const wide = pic.width / pic.height > 1.5;
  const scale = Math.min((wide ? 486 : 322) / pic.width, 256 / pic.height);
  const w = Math.round(pic.width * scale), h = Math.round(pic.height * scale);
  const x = Math.round((wide ? 711 : 737) - w / 2);
  const max = x - 84;
  const tags = card.tags.map(t => '#' + t).join('   ');
  if (card.flags.length) chips(ctx, card.flags.map(name => ({ name })), 48, 105, max);
  const y = card.flags.length ? 242 : tags ? 201 : 229;
  fit(ctx, card.name, max, 88);
  ctx.fillStyle = white;
  ctx.fillText(card.name, 48, y, max);
  if (tags) {
    fit(ctx, tags, max, 29, 500, -.02);
    ctx.fillStyle = '#a8b9d5';
    ctx.fillText(tags, 48, y + 54, max);
  }
  if (card.uploaded) {
    font(ctx, 26, 500);
    ctx.fillStyle = dim;
    ctx.fillText('Uploaded ' + card.uploaded, 48, y + (tags ? 98 : 54), max);
  }
  const end = counter(ctx, card.total, card.total === '1' ? 'channel' : 'channels');
  if (card.creator) {
    font(ctx, 28);
    ctx.fillStyle = dim;
    ctx.fillText('by', 132, 450);
    fit(ctx, card.creator, end - 180, 32, 620, -.03);
    ctx.fillStyle = white;
    ctx.fillText(card.creator, 180, 451, end - 180);
  }
  return [x, Math.round(190 - h / 2), w, h];
}

// The two plates are rendered once from the site logo geometry and the approved star field.
// No browser, WebGL context or user-specific data in the background assets.
export async function layout(card, media) {
  const base = createCanvas(1000, 500);
  const ctx = base.getContext('2d');
  ctx.drawImage(await loadImage(new URL('./' + card.kind + '-plate.png', import.meta.url)), 0, 0);
  const profile = card.kind === 'profile';
  let rect, person;
  const preview = profile && card.paint?.name && paintPreview(ctx, card, media.texture);
  if (profile) {
    if (preview && !media.texture?.duration) preview(ctx);
    chips(ctx, card.roles, 286, preview ? 278 : 257, 390);
    connections(ctx, card.links, counter(ctx, card.total, card.total === '1' ? 'emote made' : 'emotes made'));
    person = identity(ctx, card, media);
  } else rect = emote(ctx, card, media);
  const avatar = profile ? [48, 121, 203] : [60, 411, 58];
  const photo = target => portrait(target, media.avatar, profile ? card.name : card.creator, card.roleColor, ...avatar);
  if (!media.avatar?.duration && (profile || card.creator)) photo(ctx);
  if (rect && !media.image.duration) ctx.drawImage(media.image.canvas, ...rect);
  // Draw the first frame and palette samples at full size. All subsequent
  // frames need only the moving region, in the same coordinate system.
  const region = media.avatar?.duration ? [0, 0, 1000, 500] : rect ?? person.region;
  function surface([x, y, w, h]) {
    const canvas = createCanvas(w, h);
    const frame = canvas.getContext('2d');
    frame.translate(-x, -y);
    return () => {
      frame.drawImage(base, x, y, w, h, x, y, w, h);
      if (media.avatar?.duration) photo(frame);
      if (profile) person.draw(frame);
      if (preview && media.texture?.duration) preview(frame);
      if (rect && media.image.duration) frame.drawImage(media.image.canvas, ...rect);
      return canvas;
    };
  }
  return { draw: surface([0, 0, 1000, 500]), region, surface };
}
