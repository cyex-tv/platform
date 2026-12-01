// Where an upload came from and its name's script (ADR 0046): the chips on each upload, the
// filters read from the address, and the filter options from reviewQueueFacets.
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { countryName, facetOptions, originChips, originFilter } from './origin';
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
    expect(countries).toEqual([{ value: 'DE', label: 'DE Germany (2)' }, { value: 'UNKNOWN', label: 'Unknown (1)' }]);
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
  it('shows the country code with its name, the region and a non-Latin script', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: 'RU', uploadRegion: 'CIS', nameScript: 'CYRILLIC' } });
    const chips = [...container.querySelectorAll<HTMLElement>('.chip')];
    expect(chips.map((c) => c.textContent)).toEqual(['Uploaded from RussiaRU', 'Region: CIS', 'Name script: Cyrillic']);
    expect(chips[0].title).toBe('Uploaded from Russia');
    // No regional-indicator flags: the code is plain letters.
    expect(container.textContent).not.toMatch(/[\u{1F1E6}-\u{1F1FF}]/u);
  });

  it('shows nothing for an unknown origin and a Latin name', () => {
    const { container } = render(OriginChips, { emote: { uploadCountry: null, uploadRegion: 'UNKNOWN', nameScript: 'LATIN' } });
    expect(container.querySelector('.origin')).toBeNull();
    expect(originChips({})).toEqual({ country: null, region: null, script: null });
  });
});
