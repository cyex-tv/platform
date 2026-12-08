import { describe, expect, it } from 'vitest';
import { clientLine, reportPage } from './bug-report';

const CHROME_WIN = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';
const base = { width: 1920, height: 1080, theme: 'dark', input: 'mouse' };

describe('the page a bug report names', () => {
  it('is the path and the query', () => {
    expect(reportPage('/emotes/123', '')).toBe('/emotes/123');
    expect(reportPage('/search', '?q=cat&animated=1')).toBe('/search?q=cat&animated=1');
  });
  it('never carries a redeem code', () => {
    expect(reportPage('/redeem', '?code=ABCD-1234')).toBe('/redeem');
    expect(reportPage('/redeem', '?a=1&code=ABCD-1234&b=2')).toBe('/redeem?a=1&b=2');
  });
});

describe('the client line', () => {
  it('reads the browser from the user agent data when there is some', () => {
    const brands = [{ brand: 'Not_A Brand', version: '24' }, { brand: 'Chromium', version: '131' }, { brand: 'Google Chrome', version: '131' }];
    expect(clientLine({ ...base, userAgent: CHROME_WIN, brands, platform: 'Windows' })).toBe('Chrome 131 · Windows · 1920×1080 · dark · mouse');
    expect(clientLine({ ...base, userAgent: CHROME_WIN, brands: [{ brand: 'Microsoft Edge', version: '131' }, { brand: 'Chromium', version: '131' }], platform: 'Windows' })).toContain('Edge 131');
  });
  it('falls back to the user agent string', () => {
    expect(clientLine({ ...base, userAgent: CHROME_WIN })).toBe('Chrome 131 · Windows · 1920×1080 · dark · mouse');
    expect(clientLine({ ...base, userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0', theme: 'light' })).toBe('Firefox 133 · Linux · 1920×1080 · light · mouse');
    expect(clientLine({ ...base, userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15' })).toContain('Safari 18 · macOS');
    expect(clientLine({ ...base, userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1', input: 'touch' })).toBe('Safari 17 · iOS · 1920×1080 · dark · touch');
    expect(clientLine({ ...base, userAgent: 'Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0' })).toContain('Edge 131');
  });
  it('says so when it cannot tell, and leaves out a size it does not have', () => {
    expect(clientLine({ ...base, userAgent: '', width: 0, height: 0 })).toBe('Unknown browser · Unknown system · dark · mouse');
  });
  it('is one line of at most 300 characters', () => {
    const line = clientLine({ ...base, userAgent: CHROME_WIN, theme: 'x'.repeat(500) });
    expect(line.length).toBeLessThanOrEqual(300);
    expect(line).not.toContain('\n');
  });
});
