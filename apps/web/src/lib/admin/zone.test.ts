import { afterEach, describe, expect, it, vi } from 'vitest';
import { zoneLabel, zoneName } from './zone';

afterEach(() => vi.restoreAllMocks());

const zone = (timeZone: string | undefined) =>
  vi.spyOn(Intl, 'DateTimeFormat').mockReturnValue({ resolvedOptions: () => ({ timeZone }) } as unknown as Intl.DateTimeFormat);

describe('the reader’s time zone', () => {
  it('is named as the browser reports it', () => {
    zone('Europe/Zurich');
    expect(zoneName()).toBe('Europe/Zurich');
    expect(zoneLabel()).toBe('Europe/Zurich time');
  });
  it('falls back to plain words when the browser gives none', () => {
    zone(undefined);
    expect(zoneName()).toBe('local time');
    expect(zoneLabel()).toBe('your local time');
  });
});
