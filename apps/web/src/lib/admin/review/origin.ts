// Where an upload came from and what script its name is in (ADR 0046): labels for the queue's
// chips and filters, the filter read from the address, and the filter options from
// reviewQueueFacets. Hints only: nothing here decides anything.
import type { NameScript, UploadRegion } from '$lib/gql/graphql';

export const REGION_LABEL: Record<UploadRegion, string> = {
  EUROPE: 'Europe',
  CIS: 'CIS',
  MIDDLE_EAST_NORTH_AFRICA: 'Middle East and North Africa',
  SUB_SAHARAN_AFRICA: 'Sub-Saharan Africa',
  NORTH_AMERICA: 'North America',
  LATIN_AMERICA: 'Latin America',
  SOUTH_ASIA: 'South Asia',
  EAST_ASIA: 'East Asia',
  SOUTHEAST_ASIA: 'Southeast Asia',
  OCEANIA: 'Oceania',
  OTHER: 'Other region',
  UNKNOWN: 'Unknown',
};

export const SCRIPT_LABEL: Record<NameScript, string> = {
  LATIN: 'Latin',
  CYRILLIC: 'Cyrillic',
  ARABIC: 'Arabic',
  HEBREW: 'Hebrew',
  GREEK: 'Greek',
  CHINESE: 'Chinese',
  JAPANESE: 'Japanese',
  KOREAN: 'Korean',
  THAI: 'Thai',
  DEVANAGARI: 'Devanagari',
  OTHER: 'Other script',
};

const isRegion = (v: string | null | undefined): v is UploadRegion => !!v && Object.hasOwn(REGION_LABEL, v);
const isScript = (v: string | null | undefined): v is NameScript => !!v && Object.hasOwn(SCRIPT_LABEL, v);
const COUNTRY = /^[A-Z]{2}$/;

/** A country's flag (static/flags, from flag-icons, MIT). Only ever two plain letters, so nothing else can reach the path. */
export function flagSrc(code: string): string | null {
  return COUNTRY.test(code) ? `/flags/${code.toLowerCase()}.webp` : null;
}

/** A two-letter code as the API takes it (upper case), `UNKNOWN`, or null for anything else. */
export function countryCode(v: string | null | undefined): string | null {
  const c = (v ?? '').trim().toUpperCase();
  return c === 'UNKNOWN' || COUNTRY.test(c) ? c : null;
}

let names: Intl.DisplayNames | null | undefined;
/** A country's English name ("Germany"); the code itself when the browser doesn't know it. */
export function countryName(code: string): string {
  const c = code.toUpperCase();
  if (c === 'UNKNOWN') return 'Unknown';
  if (names === undefined) {
    try {
      names = new Intl.DisplayNames(['en'], { type: 'region', fallback: 'code' });
    } catch {
      names = null;
    }
  }
  try {
    const n = names?.of(c);
    // ICU's name for ZZ ("Unknown Region") says less than the code.
    return n && n !== 'Unknown Region' ? n : c;
  } catch {
    return c;
  }
}

export const regionLabel = (r: string | null | undefined) => (isRegion(r) ? REGION_LABEL[r] : null);
export const scriptLabel = (s: string | null | undefined) => (isScript(s) ? SCRIPT_LABEL[s] : null);

export type OriginFilter = { country: string | null; region: UploadRegion | null; script: NameScript | null };

/** The origin filters in the address (`country`, `region`, `script`); unknown values are ignored. */
export function originFilter(p: URLSearchParams): OriginFilter {
  const region = p.get('region');
  const script = p.get('script');
  return { country: countryCode(p.get('country')), region: isRegion(region) ? region : null, script: isScript(script) ? script : null };
}

/** The queue's address showing only one uploader, country, region or script, in the tab that is open. */
export type Only = (filter: { uploader?: string; country?: string; region?: string; script?: string }) => string;
export const onlyIn = (tab: string): Only => (filter) => `/admin/review?${new URLSearchParams({ ...(tab === 'pending' ? {} : { tab }), ...filter })}`;

export type Facet = { key: string; count: number };
export type Option = { value: string; label: string };

/**
 * A select's options from a facet list, most first as the API sends them: none with 0, the chosen
 * one kept (with no count) when the current read has none of it, so the select can show it.
 */
export function facetOptions(kind: 'region' | 'country' | 'script', list: readonly Facet[] | undefined, chosen: string | null, fmt: (n: number) => string = String): Option[] {
  const label = (key: string) =>
    kind === 'region' ? (regionLabel(key) ?? key) : kind === 'script' ? (scriptLabel(key) ?? key) : countryName(key);
  const out = (list ?? []).filter((f) => f.count > 0).map((f) => ({ value: f.key, label: `${label(f.key)} (${fmt(f.count)})` }));
  if (chosen && !out.some((o) => o.value === chosen)) out.unshift({ value: chosen, label: label(chosen) });
  return out;
}

/** The chips an upload shows: its country (code and name), region, and script when not Latin. None for unknown. */
export function originChips(e: { uploadCountry?: string | null; uploadRegion?: string | null; nameScript?: string | null }) {
  const code = countryCode(e.uploadCountry);
  const country = code && code !== 'UNKNOWN' ? { code, name: countryName(code) } : null;
  const region = e.uploadRegion && e.uploadRegion !== 'UNKNOWN' ? regionLabel(e.uploadRegion) : null;
  const script = e.nameScript && e.nameScript !== 'LATIN' ? scriptLabel(e.nameScript) : null;
  return { country, region, script, regionKey: region ? e.uploadRegion! : null, scriptKey: script ? e.nameScript! : null };
}
