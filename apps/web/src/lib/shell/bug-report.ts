// What a bug report sends along with the person's words (ADR 0062): the page they were on and one
// line about their browser. Pure, so it is tested.

/** The page as the site-relative path and query, without a redeem `code` (a code must never be sent). */
export function reportPage(pathname: string, search: string): string {
  const q = new URLSearchParams(search);
  q.delete('code');
  const s = q.toString();
  return pathname + (s ? `?${s}` : '');
}

export type ClientInfo = {
  userAgent: string;
  /** `navigator.userAgentData`, where the browser has it. */
  brands?: { brand: string; version: string }[];
  platform?: string;
  width: number;
  height: number;
  /** `light` or `dark`: the site's theme. */
  theme: string;
  /** `touch` or `mouse`: the pointer in use. */
  input: string;
};

const GREASE = /not.?a.?brand|^chromium$/i;

function browserOf(ua: string, brands?: ClientInfo['brands']): string {
  const named = brands?.find((b) => b.brand && !GREASE.test(b.brand));
  if (named) return `${named.brand.replace(/^(Google|Microsoft) /, '')} ${named.version.split('.')[0]}`.trim();
  const from = (re: RegExp, name: string) => {
    const m = re.exec(ua);
    return m ? `${name} ${m[1].split('.')[0]}` : null;
  };
  return (
    from(/(?:Edg|EdgA|EdgiOS)\/([\d.]+)/, 'Edge') ??
    from(/(?:OPR|Opera)\/([\d.]+)/, 'Opera') ??
    from(/(?:Firefox|FxiOS)\/([\d.]+)/, 'Firefox') ??
    from(/(?:Chrome|CriOS)\/([\d.]+)/, 'Chrome') ??
    from(/Version\/([\d.]+).*Safari\//, 'Safari') ??
    'Unknown browser'
  );
}

function systemOf(ua: string, platform?: string): string {
  if (platform && !/^unknown$/i.test(platform)) return platform === 'Chrome OS' ? 'ChromeOS' : platform;
  if (/Windows/i.test(ua)) return 'Windows';
  if (/iPhone|iPad|iPod/i.test(ua)) return 'iOS';
  if (/Android/i.test(ua)) return 'Android';
  if (/Mac OS X|Macintosh/i.test(ua)) return 'macOS';
  if (/CrOS/i.test(ua)) return 'ChromeOS';
  if (/Linux|X11/i.test(ua)) return 'Linux';
  return 'Unknown system';
}

/** One line such as `Chrome 131 · Windows · 1920×1080 · dark · mouse`, at most 300 characters. */
export function clientLine(c: ClientInfo): string {
  const size = c.width > 0 && c.height > 0 ? `${Math.round(c.width)}×${Math.round(c.height)}` : null;
  return [browserOf(c.userAgent, c.brands), systemOf(c.userAgent, c.platform), size, c.theme, c.input].filter(Boolean).join(' · ').slice(0, 300);
}

/** The client line for this browser. */
export function currentClient(): string {
  const nav = navigator as Navigator & { userAgentData?: { brands?: { brand: string; version: string }[]; platform?: string } };
  return clientLine({
    userAgent: nav.userAgent,
    brands: nav.userAgentData?.brands,
    platform: nav.userAgentData?.platform,
    width: window.innerWidth,
    height: window.innerHeight,
    theme: document.documentElement.dataset.theme === 'light' ? 'light' : 'dark',
    input: document.documentElement.dataset.input === 'touch' ? 'touch' : 'mouse',
  });
}
