// App sign-in (ADR 0021): the consent page's side. An app such as cyex deck opens
// `/v1/auth/app/authorize`, the API checks the client and the loopback redirect and sends the
// browser here with the same request; Allow or Deny posts it back and the answer says where to go.
import { ApiError, apiUrl } from './api';
import { serverMessage, unreachableMessage } from './components/problem';

/** The authorize request, as it arrives in the page's query. */
export type AppRequest = {
  clientId: string;
  redirectUri: string;
  codeChallenge: string;
  codeChallengeMethod: string;
  state: string;
};

/**
 * The app asking, as /v1/auth/app/clients/{id} describes it. Registered apps (ADR 0083) carry
 * their owner's name, so people see who made the app; cyex deck is `builtIn` and has no owner.
 */
export type AppClient = {
  clientId: string;
  name: string;
  scopes: { id: string; description: string }[];
  builtIn: boolean;
  ownerName: string | null;
  description: string | null;
  homepage: string | null;
};

/**
 * `http://127.0.0.1:<port><path>` or `http://[::1]:<port><path>`, as the API takes them. Registered
 * apps choose their own path (ADR 0083), so any path passes here; the API checks it against the
 * app's. This only spares a round trip for a link that can't work.
 */
export function isLoopback(raw: string): boolean {
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return false;
  }
  return (
    url.protocol === 'http:' &&
    (url.hostname === '127.0.0.1' || url.hostname === '[::1]') &&
    !url.username &&
    !url.password &&
    !url.search &&
    !url.hash
  );
}

/**
 * A registered website redirect (ADR 0083): `https:`, a host, no username, password or #fragment;
 * any path and query. The API matches it exactly against the app's registered URIs.
 */
export function isHttpsRedirect(raw: string): boolean {
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return false;
  }
  return url.protocol === 'https:' && !!url.hostname && !url.username && !url.password && !url.hash && !raw.includes('#');
}

/** Where the browser may be sent back to: this computer's loopback, or a registered https address. */
export const isRedirect = (raw: string): boolean => isLoopback(raw) || isHttpsRedirect(raw);

/** The request from the query, or null when a part is missing or the redirect is neither loopback nor https. */
export function readRequest(params: URLSearchParams): AppRequest | null {
  const clientId = params.get('client_id') ?? '';
  const redirectUri = params.get('redirect_uri') ?? '';
  const codeChallenge = params.get('code_challenge') ?? '';
  const codeChallengeMethod = params.get('code_challenge_method') ?? '';
  const state = params.get('state') ?? '';
  if (!clientId || !codeChallenge || codeChallengeMethod !== 'S256' || !state || !isRedirect(redirectUri)) return null;
  return { clientId, redirectUri, codeChallenge, codeChallengeMethod, state };
}

/** The host of an https redirect (`bot.example.com`), or null for a loopback one. */
export function redirectHost(redirectUri: string): string | null {
  return isHttpsRedirect(redirectUri) ? new URL(redirectUri).host : null;
}

/**
 * What every app someone allows may read, whatever it asks for (`APP_QUERIES` in crates/auth/src/app.rs).
 * The consent pages say it themselves, apart from what the app wants.
 */
export const EVERY_APP_READS =
  'Every app you allow can also read your account, including the platforms you linked, all your emotes and sets (private ones too), your channels, the accounts you edit, your cosmetics, and the emotes and creators you hid.';

/** Where the app listens, for people: `127.0.0.1:53682`. */
export function listener(redirectUri: string): string {
  try {
    return new URL(redirectUri).host;
  } catch {
    return '';
  }
}

export async function errorOf(response: Response): Promise<ApiError> {
  if (response.status === 429) return new ApiError('Too many requests. Try again in a moment.', 'rate_limited');
  try {
    const body = (await response.json()) as { error?: string; message?: string };
    return new ApiError(body.message ?? serverMessage(), body.error ?? 'error');
  } catch {
    return new ApiError(serverMessage(), 'bad_answer');
  }
}

/** The app's name and what it asks for. `null` for an unknown client. */
export async function appClient(clientId: string, fetcher: typeof fetch = fetch): Promise<AppClient | null> {
  let response: Response;
  try {
    response = await fetcher(`${apiUrl()}/v1/auth/app/clients/${encodeURIComponent(clientId)}`);
  } catch {
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (response.status === 404) return null;
  if (!response.ok) throw await errorOf(response);
  return (await response.json()) as AppClient;
}

/** Allow or deny. `shown` is the IDs of the scopes the page listed: the app gets no others. Resolves to where to send the browser (the app's loopback or registered https address; the API decides which). */
export async function answer(request: AppRequest, shown: string[], allow: boolean, fetcher: typeof fetch = fetch): Promise<string> {
  let response: Response;
  try {
    response = await fetcher(`${apiUrl()}/v1/auth/app/consent`, {
      method: 'POST',
      credentials: 'include',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ ...request, scopes: shown, allow }),
    });
  } catch {
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (!response.ok) throw await errorOf(response);
  const body = (await response.json()) as { location?: string };
  if (!body.location || !isRedirect(body.location.split('?')[0])) throw new ApiError(serverMessage(), 'bad_answer');
  return body.location;
}
