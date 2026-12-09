// Role chips and flags in the admin pages read at least 4.5:1 in the light theme, also on a picked row's accent wash.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { contrast } from '$lib/cosmetics/paint';

const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const light = read('../../tokens.css').split('[data-theme="light"] {')[1] ?? '';
const token = (n: string) => new RegExp(`${n}:\\s*(#[0-9a-f]{6})`, 'i').exec(light)?.[1] ?? '';
/** A colour drawn over white at an alpha, as #rrggbb. */
const over = (rgb: [number, number, number], a: number) => '#' + rgb.map((c) => Math.round(255 - a * (255 - c)).toString(16).padStart(2, '0')).join('');

describe('admin role chips, light theme', () => {
  it('the flags read --muted, not --dim', () => {
    expect(read('./admin.css')).toMatch(/\[data-theme='light'\] \.adm-flags \{ color: var\(--muted\); \}/);
  });
  it('--muted passes 4.5:1 on white, the neutral chip and the picked-row wash; --dim does not on the wash', () => {
    const wash = over([4, 106, 130], 0.16);
    for (const bg of ['#ffffff', token('--surface'), token('--neutral-chip'), wash]) expect(contrast(token('--muted'), bg), bg).toBeGreaterThanOrEqual(4.5);
    expect(contrast(token('--dim'), wash)).toBeLessThan(4.5);
  });
});
