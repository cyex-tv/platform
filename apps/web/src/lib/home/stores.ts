// The browser extension's store listings, for the front page's menu. Edge, Brave, Opera and other
// Chromium browsers install from the Chrome Web Store, so there are two. Pure, so it's tested
// without a browser; the live versions are store-versions.svelte.ts.

export type StoreKey = 'chrome' | 'firefox';

export type Store = { key: StoreKey; browser: string; store: string; url: string; logo: string };

export const STORES: readonly Store[] = [
  { key: 'chrome', browser: 'Chrome', store: 'Chrome Web Store', url: 'https://chromewebstore.google.com/detail/cyextv/eaolhlilodknkmbjjfhnmbfhigbnamen', logo: '/home/browsers/chrome.svg' },
  { key: 'firefox', browser: 'Firefox', store: 'Firefox Add-ons', url: 'https://addons.mozilla.org/firefox/addon/cyex-tv/', logo: '/home/browsers/firefox.svg' },
];

/** The store for the browser this page is open in; null on phones and browsers that can't take the extension. */
export function storeFor(ua: string): StoreKey | null {
  if (/iPhone|iPad|iPod|Android/.test(ua)) return null; // no desktop extensions there
  if (/Firefox\//.test(ua)) return 'firefox';
  if (/Chrome\/|Chromium\//.test(ua)) return 'chrome'; // Edge, Brave, Opera and Vivaldi too
  return null;
}

export type Versions = Record<StoreKey, string>;

/** The listings when this was written, shown until the stores have been asked. */
export const PINNED: Readonly<Versions> = Object.freeze({ chrome: '0.1.1', firefox: '0.1.2' });

/** Up to four short numbers, as both stores number extensions. */
const VERSION = /^\d{1,5}(\.\d{1,5}){0,3}$/;
export const isVersion = (v: unknown): v is string => typeof v === 'string' && VERSION.test(v);

/** Any answer as a full set: a missing or odd version keeps the one before it. */
export function versionsFrom(x: unknown, before: Versions): Versions {
  const got = (x && typeof x === 'object' ? x : {}) as Partial<Record<StoreKey, unknown>>;
  return {
    chrome: isVersion(got.chrome) ? got.chrome : before.chrome,
    firefox: isVersion(got.firefox) ? got.firefox : before.firefox,
  };
}
