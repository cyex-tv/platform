// Where an upload came from and its name's script (ADR 0046): the chips on each upload, the
// filters read from the address, and the filter options from reviewQueueFacets.
import { readdirSync } from 'node:fs';
import { fireEvent, render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { countryName, facetOptions, flagSrc, onlyIn, originChips, originFilter } from './origin';
import OriginChips from './OriginChips.svelte';

describe('origin filters', () => {
  it('reads region, country and script from the address, ignoring unknown values', () => {
    expect(originFilter(new URLSearchParams('region=CIS&country=de&script=CYRILLIC'))).toEqual({ country: 'DE', region: 'CIS', script: 'CYRILLIC' });
    expect(originFilter(new URLSearchParams('region=MARS&country=Germany&script=KLINGON'))).toEqual({ country: null, region: null, script: null });
    expect(originFilter(new URLSearchParams('country=UNKNOWN&region=UNKNOWN')).country).toBe('UNKNOWN');
  });

  it('lists facets most first with counts, hides zeros and keeps the chosen one', () => {
    const regions = facetOptions('region', [{ key: 'EUROPE', count: 12 }, { key: 'UNKNOWN', count: 3 }, { key: 'OCEANIA', count: 0 }], null);
    expect(regions).toEqual([{ value: 'EUROPE', label: 'Europe (12)' }, { value: 'UNKNOWN', label: 'Unknown (3)' }]);
    const scripts = facetOptions('script', [{ key: 'CYRILLIC', count: 4 }], 'ARABIC');
    expect(scripts).toEqual([{ value: 'ARABIC', label: 'Arabic' }, { value: 'CYRILLIC', label: 'Cyrillic (4)' }]);
    const countries = facetOptions('country', [{ key: 'DE', count: 2 }, { key: 'UNKNOWN', count: 1 }], null);
    expect(countries).toEqual([{ value: 'DE', label: 'Germany (2)' }, { value: 'UNKNOWN', label: 'Unknown (1)' }]);
    expect(facetOptions('country', undefined, null)).toEqual([]);
  });

  it('names countries, and falls back to the code', () => {
    expect(countryName('de')).toBe('Germany');
    expect(countryName('UNKNOWN')).toBe('Unknown');
    expect(countryName('ZZ')).toBe('ZZ');
    expect(countryName('XQ')).toBe('XQ');
  });
});

describe('OriginChips', () => {
  it('shows the country with its flag, the region and a non-Latin script', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: 'RU', uploadRegion: 'CIS', nameScript: 'CYRILLIC' } });
    const chips = [...container.querySelectorAll<HTMLElement>('.chip')];
    expect(chips.map((c) => c.textContent)).toEqual(['Uploaded from Russia', 'Region: CIS', 'Name script: Cyrillic']);
    expect(chips[0].title).toBe('Uploaded from Russia');
    expect(container.querySelector('img')!.getAttribute('src')).toBe('/flags/ru.webp');
    // A picture, not a flag emoji: Windows doesn't draw those.
    expect(container.textContent).not.toMatch(/[\u{1F1E6}-\u{1F1FF}]/u);
  });

  it('shows nothing for an unknown origin and a Latin name', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: null, uploadRegion: 'UNKNOWN', nameScript: 'LATIN' } });
    expect(container.querySelector('.origin')).toBeNull();
    expect(originChips({})).toMatchObject({ country: null, region: null, script: null });
  });

  it('shows only the country on a card, with the region in its tooltip', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: 'RU', uploadRegion: 'CIS', nameScript: 'CYRILLIC' }, compact: true });
    expect(container.textContent).toBe('Uploaded from Russia');
    expect(container.querySelector<HTMLElement>('.origin')!.title).toBe('Uploaded from Russia (CIS)');
    const none = render(OriginChips, { emote: { uploadCountry: null, uploadRegion: 'CIS', nameScript: 'CYRILLIC' }, compact: true });
    expect(none.container.querySelector('.origin')).toBeNull();
  });

  it('keeps the name when a country has no flag', async () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: 'QZ' }, compact: true });
    await fireEvent.error(container.querySelector('img')!);
    expect(container.querySelector('img')).toBeNull();
    expect(container.textContent).toContain('QZ');
  });

  it('links each chip to the queue showing only its group', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: 'RU', uploadRegion: 'CIS', nameScript: 'CYRILLIC' }, only: onlyIn('personal') });
    expect([...container.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual(['/admin/review?tab=personal&country=RU', '/admin/review?tab=personal&region=CIS', '/admin/review?tab=personal&script=CYRILLIC']);
  });

  it('never lets anything but a two-letter code into a flag address, or a filter out of its value', () => {
    for (const bad of ['../x', 'd', 'DEU', 'de', '//evil.example', 'D/', 'UNKNOWN', '']) expect(flagSrc(bad)).toBeNull();
    const { container } = render(OriginChips, { emote: { uploadCountry: '../../v1', uploadRegion: '<img>', nameScript: 'javascript:' } });
    expect(container.querySelector('*')).toBeNull();
    expect(onlyIn('pending')({ uploader: '1&tab=resolved#x' })).toBe('/admin/review?uploader=1%26tab%3Dresolved%23x');
  });

  it('has a flag file for every country the browser can name', () => {
    const files = new Set(readdirSync('static/flags'));
    const names = new Intl.DisplayNames(['en'], { type: 'region', fallback: 'none' });
    // Codes no longer or not yet in use as a country's: their name stands alone.
    const without = new Set(['AN', 'BU', 'CS', 'DD', 'FX', 'NT', 'QO', 'SU', 'TP', 'YD', 'YU', 'ZR', 'UK', 'EA', 'EZ', 'CT', 'DY', 'FQ', 'HV', 'JT', 'MI', 'NH', 'NQ', 'PU', 'PZ', 'RH', 'VD', 'WK', 'XA', 'XB', 'ZZ', 'TA', 'AC', 'CQ']);
    const letters = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];
    const missing = letters.flatMap((a) => letters.map((b) => a + b)).filter((c) => names.of(c) && !without.has(c) && !files.has(`${c.toLowerCase()}.webp`));
    expect(missing).toEqual([]);
  });
});
