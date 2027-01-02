// Device sign-in (ADR 0083, RFC 8628): an app with no browser of its own shows a code, and the
// person types it on /activate. These are the page's pure helpers and its two API calls. The
// app's name and owner come in the same shape as on /authorize (`AppClient`).
import { ApiError, apiUrl } from './api';
import { type AppClient, errorOf } from './app-auth';
import { unreachableMessage } from './components/problem';

/** The letters a user code is made of: no vowels, nothing that reads as a digit. */
export const CODE_LETTERS = 'BCDFGHJKLMNPQRSTVWXZ';
export const CODE_LENGTH = 8;

/** What the person typed, cleaned to the letters of a code: upper case, no dash or spaces, at most 8. */
export function normalizeCode(raw: string): string {
  return raw
    .toUpperCase()
    .split('')
    .filter((c) => CODE_LETTERS.includes(c))
    .join('')
    .slice(0, CODE_LENGTH);
}

/** `BCDFGHJK` as `BCDF-GHJK` (a shorter code gets the dash once it passes four letters). */
export function formatCode(raw: string): string {
  const code = normalizeCode(raw);
  return code.length > 4 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}

/** True for a complete code in any case, with or without the dash. */
export function isCompleteCode(raw: string): boolean {
  const compact = raw.replace(/[\s-]/g, '').toUpperCase();
  return compact.length === CODE_LENGTH && [...compact].every((c) => CODE_LETTERS.includes(c));
}

/** `onlyScopes`: this app's sign-in can do what its scopes name and nothing else. */
export type DeviceRequest = { userCode: string; client: AppClient & { onlyScopes?: boolean }; scopes: { id: string; description: string }[] };

/** The host of an app's homepage for display, or null when it isn't an https address. */
export function homepageHost(raw: string | null | undefined): string | null {
  if (!raw) return null;
  try {
    const u = new URL(raw);
    return u.protocol === 'https:' ? u.host : null;
  } catch {
    return null;
  }
}

/** Who made the app, for "by …". */
export const madeBy = (client: Pick<AppClient, 'builtIn' | 'ownerName'>): string => (client.builtIn ? 'cyex.tv' : client.ownerName || 'an unnamed developer');

/** What the lookup and approve calls can say, for a person. Codes the API sends keep its words. */
function failure(err: unknown): ApiError {
  if (err instanceof ApiError && err.code === 'rate_limited') return new ApiError('Too many tries. Wait a moment, then try again.', 'rate_limited');
  if (err instanceof ApiError && err.code === 'too_many_code_attempts') return new ApiError('Too many wrong codes. Wait a few minutes, then try again.', 'too_many_code_attempts');
  if (err instanceof ApiError && err.code === 'bad_request') return new ApiError('That code doesn’t look right. It has 8 letters, like BCDF-GHJK.', 'bad_request');
  return err instanceof ApiError ? err : new ApiError(unreachableMessage(), 'offline');
}

async function send(path: string, init: RequestInit, fetcher: typeof fetch): Promise<Response> {
  let response: Response;
  try {
    response = await fetcher(`${apiUrl()}${path}`, { credentials: 'include', ...init });
  } catch {
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (!response.ok) {
    // A 429 with a body names its reason (`too_many_code_attempts`); a plain one is the rate limit.
    const named = response.status === 429 ? await response.clone().json().catch(() => null) : null;
    throw failure(named?.error ? new ApiError(named.message ?? '', named.error) : await errorOf(response));
  }
  return response;
}

/** Looks the code up: which app asks, and for what. Throws an `ApiError` (`signed_out`, `device_code_invalid`, …). */
export async function lookupCode(raw: string, fetcher: typeof fetch = fetch): Promise<DeviceRequest> {
  const code = normalizeCode(raw);
  const response = await send(`/v1/auth/app/device/lookup?user_code=${encodeURIComponent(code)}`, {}, fetcher);
  return (await response.json()) as DeviceRequest;
}

/** Allow or deny the device. `shown` is the IDs of the scopes the page listed: the app gets no others. Resolves to the app's name. */
export async function approveCode(raw: string, shown: string[], allow: boolean, fetcher: typeof fetch = fetch): Promise<string> {
  const response = await send(
    '/v1/auth/app/device/approve',
    { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ userCode: normalizeCode(raw), scopes: shown, allow }) },
    fetcher,
  );
  const body = (await response.json()) as { clientName?: string };
  return body.clientName ?? 'the app';
}
