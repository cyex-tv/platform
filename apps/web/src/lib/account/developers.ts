// The developer platform in words and numbers: API key usage (ADR 0033) and webhook events and
// deliveries (ADR 0034), and the apps you register for sign-in (ADR 0083). Pure helpers, so the panels stay small and this is tested alone.
import type { EventType } from '$lib/gql/graphql';
import { count, dateTime } from '$lib/format';

/** Keys one account may hold, and webhooks one channel may have (the API's limits). */
export const MAX_KEYS = 10;
export const MAX_WEBHOOKS = 5;
/** Apps one account may register (the API's limit, `too_many_apps`). */
export const MAX_APPS = 5;
/** Registered https redirect URIs one app may have. */
export const MAX_REDIRECT_URIS = 5;
/** Days of usage the API returns. */
export const USAGE_DAYS = 30;

/** The events a webhook can ask for, in the order the form lists them. */
export const WEBHOOK_EVENTS: { id: EventType; label: string }[] = [
  { id: 'SET_EMOTE_ADDED' as EventType, label: 'Emote added' },
  { id: 'SET_EMOTE_REMOVED' as EventType, label: 'Emote removed' },
  { id: 'SET_EMOTE_RENAMED' as EventType, label: 'Emote renamed' },
  { id: 'CHANNEL_ACTIVE_SET_CHANGED' as EventType, label: 'Active set changed' },
  { id: 'EMOTE_UPDATED' as EventType, label: 'Emote approved or changed' },
  { id: 'COSMETIC_CREATED' as EventType, label: 'Cosmetic created' },
  { id: 'COSMETIC_UPDATED' as EventType, label: 'Cosmetic updated' },
  { id: 'COSMETIC_RELEASED' as EventType, label: 'New cosmetic released' },
  { id: 'COSMETIC_DELETED' as EventType, label: 'Cosmetic deleted' },
];

export const eventLabel = (id: string): string => WEBHOOK_EVENTS.find((e) => e.id === id)?.label ?? id;

/** `2026-11-26` for a date in UTC. */
export function utcDay(d: Date): string {
  return d.toISOString().slice(0, 10);
}

/**
 * A key's last `days` UTC days, oldest first, with 0 for days without requests: the bars of the
 * usage view. Days outside the window are dropped.
 */
export function usageBars(usage: { day: string; requests: number }[], now = new Date(), days = USAGE_DAYS): { day: string; requests: number }[] {
  const by = new Map(usage.map((u) => [u.day, u.requests]));
  const out: { day: string; requests: number }[] = [];
  for (let i = days - 1; i >= 0; i--) {
    const day = utcDay(new Date(now.getTime() - i * 86_400_000));
    out.push({ day, requests: by.get(day) ?? 0 });
  }
  return out;
}

/** The requests of a key over the window, and today's. */
export function usageTotals(usage: { day: string; requests: number }[], now = new Date()): { total: number; today: number } {
  const bars = usageBars(usage, now);
  return { total: bars.reduce((n, b) => n + b.requests, 0), today: bars[bars.length - 1]?.requests ?? 0 };
}

/** The hint under a key's name: when it was made and last used. */
export function keyHint(k: { createdAt: string; lastUsedAt?: string | null }): string {
  const used = k.lastUsedAt ? `last used ${dateTime(k.lastUsedAt)}` : 'never used';
  return `Made ${dateTime(k.createdAt)}, ${used}`;
}

/** `12.345 requests in 30 days, 120 today`. */
export function usageLine(usage: { day: string; requests: number }[], now = new Date()): string {
  const t = usageTotals(usage, now);
  return `${count(t.total)} ${t.total === 1 ? 'request' : 'requests'} in ${USAGE_DAYS} days, ${count(t.today)} today`;
}

const OFF: Record<string, string> = {
  failures: 'Off: too many failed deliveries',
  blocked: 'Off: account blocked',
  editor_removed: 'Off: its editor can’t manage the channel any more',
};
/** What a webhook's state says. */
export function webhookState(h: { enabled: boolean; disabledReason?: string | null; failedDeliveries: number }): string {
  if (!h.enabled) return OFF[h.disabledReason ?? ''] ?? 'Off';
  if (h.failedDeliveries > 0) return `On, ${count(h.failedDeliveries)} failed in a row`;
  return 'On';
}

/** One delivery as a line: its state, status and timing. */
export function deliveryLine(d: { state: string; attempts: number; responseStatus?: number | null; error?: string | null; durationMs?: number | null }): string {
  const parts: string[] = [d.state === 'delivered' ? 'Delivered' : d.state === 'failed' ? 'Failed' : 'Waiting'];
  if (d.responseStatus) parts.push(String(d.responseStatus));
  else if (d.error) parts.push(d.error);
  if (d.attempts > 1) parts.push(`${d.attempts} attempts`);
  if (d.durationMs != null && d.attempts > 0) parts.push(`${count(d.durationMs)} ms`);
  return parts.join(' · ');
}

/** A URL checked the way the API checks it, for a message before sending: https, a host, no credentials. */
export function urlProblem(raw: string): string | null {
  const v = raw.trim();
  if (!v) return 'Enter a webhook URL.';
  let u: URL;
  try {
    u = new URL(v);
  } catch {
    return 'Enter a valid URL.';
  }
  if (u.protocol !== 'https:') return 'Webhook URLs must start with https://.';
  if (u.username || u.password) return 'Webhook URLs can’t include a username or password.';
  if (u.port && u.port !== '443') return 'Webhook URLs must use the default HTTPS port (443). Omit the port from the URL.';
  return null;
}

/** What an app may ask for, as the API names the scopes, with the words the consent page shows. */
export const APP_SCOPES: { id: string; label: string }[] = [
  { id: 'sets.emotes', label: 'Manage emotes in sets you can edit' },
  { id: 'channels.active_set', label: 'Choose which set is active in channels you manage' },
  { id: 'editors.read', label: 'See what editors may do in channels you manage' },
  { id: 'cosmetics.select', label: 'Choose your cosmetics' },
];

/** A scope in the consent page's words. */
export const scopeLabel = (id: string): string => APP_SCOPES.find((s) => s.id === id)?.label ?? id;

/** What the app form holds, as the API takes it (empty text means not set). */
export type AppInput = {
  name: string;
  description: string;
  homepage: string;
  scopes: string[];
  deviceSignIn: boolean;
  redirectPath: string;
  redirectUris: string[];
};

// Control characters and invisible ones (zero width, bidi marks, the BOM), which the API refuses in a name.
const HIDDEN = /[\p{Cc}\p{Cf}\u2028\u2029]/u;

/** The loopback path rules of the API: `/`, at most 100 of `A-Za-z0-9-._~/`, no `//` or `..`. */
export function redirectPathProblem(raw: string): string | null {
  const v = raw.trim();
  if (!v) return null;
  if (!v.startsWith('/')) return 'The redirect path must start with /, such as /callback.';
  if (v.length > 100) return 'The redirect path can be at most 100 characters.';
  if (!/^[A-Za-z0-9\-._~/]+$/.test(v)) return 'The redirect path can use letters, numbers and - . _ ~ / only.';
  if (v.includes('//') || v.includes('..')) return 'The redirect path can’t contain // or ..';
  return null;
}

/**
 * One registered https redirect URI, checked the way the API checks it: https, a real host (not an
 * IP address, not localhost), no username or password, no #fragment, at most 300 characters.
 */
export function redirectUriProblem(raw: string): string | null {
  const v = raw.trim();
  if (v.length > 300) return 'A redirect URI can be at most 300 characters.';
  let u: URL;
  try {
    u = new URL(v);
  } catch {
    return `“${v}” isn’t a valid redirect URI.`;
  }
  if (u.protocol !== 'https:') return 'Redirect URIs must start with https://. For an app on this computer, use the redirect path.';
  if (u.username || u.password) return 'A redirect URI can’t include a username or password.';
  if (v.includes('#') || u.hash) return 'A redirect URI can’t include a #fragment.';
  const host = u.hostname;
  if (host === 'localhost' || host.endsWith('.localhost') || host.startsWith('[') || /^\d{1,3}(\.\d{1,3}){3}$/.test(host)) return 'A redirect URI needs a real host name, not localhost or an IP address.';
  return null;
}

/** The first thing wrong with an app, in plain words, checked the way the API checks it; null when fine. */
export function appProblem(input: AppInput): string | null {
  const name = input.name.trim();
  if (name.length < 2 || name.length > 40) return 'The name must be 2 to 40 characters.';
  if (HIDDEN.test(name)) return 'The name can’t contain control or invisible characters.';
  if (input.description.trim().length > 200) return 'The description can be at most 200 characters.';
  const home = input.homepage.trim();
  if (home) {
    let u: URL | null = null;
    try {
      u = new URL(home);
    } catch {
      return 'Enter a valid homepage address, such as https://example.com.';
    }
    if (u.protocol !== 'https:') return 'The homepage must start with https://.';
    if (u.username || u.password) return 'The homepage can’t include a username or password.';
  }
  if (!input.scopes.length || input.scopes.some((s) => !APP_SCOPES.some((a) => a.id === s))) return 'Pick at least one thing the app may do.';
  const path = redirectPathProblem(input.redirectPath);
  if (path) return path;
  const uris = input.redirectUris.map((u) => u.trim());
  if (uris.length > MAX_REDIRECT_URIS) return `An app can have at most ${MAX_REDIRECT_URIS} redirect URIs.`;
  for (const u of uris) {
    const bad = redirectUriProblem(u);
    if (bad) return bad;
  }
  if (new Set(uris).size !== uris.length) return 'Each redirect URI can be listed once.';
  if (!input.deviceSignIn && !input.redirectPath.trim() && !uris.length) return 'Turn on device sign-in, set a redirect path or add a redirect URI, so people can sign in.';
  return null;
}

/** The form's values as the API's `DeveloperAppInput`: trimmed, empty text as null. */
export function appPayload(input: AppInput) {
  const opt = (v: string) => v.trim() || null;
  return {
    name: input.name.trim(),
    description: opt(input.description),
    homepage: opt(input.homepage),
    scopes: input.scopes,
    deviceSignIn: input.deviceSignIn,
    redirectPath: opt(input.redirectPath),
    redirectUris: input.redirectUris.map((u) => u.trim()).filter(Boolean),
  };
}

/** The line under an app's name: its scopes in words, and how people sign in. */
export function appHint(a: { scopes: string[]; deviceSignIn: boolean; redirectPath?: string | null; redirectUris?: string[] }): string {
  const scopes = a.scopes.map(scopeLabel).join(', ');
  const ways = [a.deviceSignIn ? 'Device sign-in on' : '', a.redirectPath ? `Browser sign-in at ${a.redirectPath}` : '', a.redirectUris?.length ? `${a.redirectUris.length} redirect ${a.redirectUris.length === 1 ? 'URI' : 'URIs'}` : ''].filter(Boolean).join(', ');
  return `${scopes}. ${ways}.`;
}
