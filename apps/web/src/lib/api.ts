// Talking to api.cyex.tv. The browser sends the session cookie itself (credentials: 'include';
// the API allows it for this site's origin). Server-side rendering only asks for public data.
import { browser } from '$app/environment';
import { env } from '$env/dynamic/public';
import { serverMessage, unreachableMessage } from './components/problem';
import type { TypedDocumentString } from './gql/graphql';

/** Where the API is: `PUBLIC_API_URL`, or production. */
export function apiUrl(): string {
  return (env.PUBLIC_API_URL || 'https://api.cyex.tv').replace(/\/+$/, '');
}

/** Where emote, badge and paint pictures are served: `PUBLIC_CDN_URL` (a local stack's own), or production. */
export function cdnUrl(): string {
  return (env.PUBLIC_CDN_URL || 'https://cdn.cyex.tv').replace(/\/+$/, '');
}

/** The origins every page talks to (the API, the picture CDN), for `<link rel="preconnect">`: the connection is open by the first request. */
export function preconnectOrigins(): string[] {
  const origins = new Set<string>();
  for (const url of [apiUrl(), cdnUrl()]) {
    try {
      origins.add(new URL(url).origin);
    } catch {
      /* not an address: nothing to connect to early */
    }
  }
  return [...origins];
}

/** The site's own address, for sign-in return links. */
export function siteUrl(): string {
  return (env.PUBLIC_SITE_URL || 'https://cyex.tv').replace(/\/+$/, '');
}

/** A GraphQL error, with the code the API sets (`signed_out`, `forbidden`, `not_found`, ...). */
export class ApiError extends Error {
  constructor(
    message: string,
    readonly code: string,
    /** `duplicate_emote` and `looks_like_existing` (an upload): the emotes it looks like, closest first. */
    readonly matches: SimilarEmote[] = [],
  ) {
    super(message);
  }
}

/** An existing emote an upload looks like: enough for a small preview and a link. */
export type SimilarEmote = {
  id: string;
  name: string;
  /** The owner's display name, when it has one. */
  owner: string | null;
  /** 0 to 100 (100: the same file or pixels). */
  similarity: number;
  host: string;
  animated: boolean;
  files: { name: string; width: number; height: number; isStatic: boolean }[];
};

/** The API's `matches` (REST, snake_case), read defensively into the shape the form shows. */
function similarFrom(raw: unknown): SimilarEmote[] {
  if (!Array.isArray(raw)) return [];
  const out: SimilarEmote[] = [];
  for (const item of raw) {
    const emote = (item as { emote?: Record<string, unknown> } | null)?.emote;
    if (!emote || typeof emote.id !== 'string' || typeof emote.name !== 'string') continue;
    const files = Array.isArray(emote.files) ? (emote.files as Record<string, unknown>[]) : [];
    out.push({
      id: emote.id,
      name: emote.name,
      owner: typeof (emote.owner as { display_name?: unknown } | null)?.display_name === 'string' ? (emote.owner as { display_name: string }).display_name : null,
      similarity: Number((item as { similarity?: unknown }).similarity) || 0,
      host: typeof emote.host === 'string' ? emote.host : '',
      animated: emote.animated === true,
      files: files.map((f) => ({ name: String(f.name), width: Number(f.width) || 0, height: Number(f.height) || 0, isStatic: f.is_static === true })),
    });
  }
  return out.slice(0, 3);
}

type Fetch = typeof fetch;

// Who wants to know when a call answers `signed_out` (the session ended while the page was open).
const signedOutListeners = new Set<() => void>();
/** Calls `fn` whenever any API call answers `signed_out`. Returns a function that stops listening. */
export function onSignedOut(fn: () => void): () => void {
  signedOutListeners.add(fn);
  return () => signedOutListeners.delete(fn);
}
/** Tells the listeners when `err` is a `signed_out`, and hands it back for `throw`. */
function seen(err: ApiError): ApiError {
  if (err.code === 'signed_out') for (const fn of [...signedOutListeners]) fn();
  return err;
}

/** How long a GraphQL call may take before it counts as unanswered. */
export const GQL_TIMEOUT_MS = 20_000;
/**
 * The same during a server-side render: the API's own statement timeout is 5 s, so a page waiting
 * longer is waiting on an API in trouble, and holding the visitor's request that long piles them
 * up on the web server. They get the "didn't answer" page with Try again sooner instead.
 */
export const SSR_GQL_TIMEOUT_MS = 8_000;
/** The deadline for one call from here. */
const gqlDeadline = (): number => (browser ? GQL_TIMEOUT_MS : SSR_GQL_TIMEOUT_MS);
/** An upload that sends nothing for this long has stalled. */
export const UPLOAD_STALL_MS = 30_000;
/** After the last byte is sent, the API gets this long to answer (it checks the picture, a second or two), as long as a stall. */
export const UPLOAD_ANSWER_MS = 30_000;

/**
 * A fetch that also stops when `outer` does, and keeps the call's own deadline (the one `gql`
 * sets): a plain `{ ...init, signal: outer }` would replace that deadline and let a call hang.
 */
export function fetchWith(outer: AbortSignal, base: Fetch = fetch): Fetch {
  return (input, init) => base(input, { ...init, signal: init?.signal ? AbortSignal.any([outer, init.signal]) : outer });
}

/** Runs a query or mutation. Throws `ApiError` for the first GraphQL error. */
export async function gql<TResult, TVariables>(
  doc: TypedDocumentString<TResult, TVariables>,
  variables: TVariables,
  fetcher: Fetch = fetch,
): Promise<TResult> {
  let response: Response;
  // One deadline for the whole call, body included: a server that never answers ends in the
  // shared "cyex.tv didn't answer" problem with Try again, not in a skeleton that never goes.
  const signal = AbortSignal.timeout(gqlDeadline());
  try {
    response = await fetcher(`${apiUrl()}/v1/gql`, {
      method: 'POST',
      // The server-side render never forwards the visitor's cookie to the API subdomain.
      credentials: browser ? 'include' : 'omit',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ query: doc.toString(), variables }),
      signal,
    });
  } catch {
    if (signal.aborted) throw new ApiError(unreachableMessage(), 'timeout');
    throw new ApiError(unreachableMessage(), 'offline');
  }
  return answerOf<TResult>(response, signal);
}

type GqlBody<TResult> = { data?: TResult; errors?: { message: string; extensions?: { code?: string } }[] };

/** A GraphQL answer's data, or the `ApiError` of its first error. */
async function answerOf<TResult>(response: Response, signal: AbortSignal): Promise<TResult> {
  if (response.status === 429) throw new ApiError('Too many requests. Try again in a moment.', 'rate_limited');
  let body: GqlBody<TResult>;
  try {
    body = await response.json();
  } catch {
    if (signal.aborted) throw new ApiError(unreachableMessage(), 'timeout');
    throw new ApiError(serverMessage(), 'bad_answer');
  }
  const first = body.errors?.[0];
  if (first) throw seen(new ApiError(first.message, first.extensions?.code ?? 'error'));
  if (!body.data) throw new ApiError(serverMessage(), 'bad_answer');
  return body.data;
}

/** The longest `GET /v1/gql` address `gqlPublic` sends; longer ones go as POST. */
export const GQL_GET_MAX_URL = 6000;

// Query text → its SHA-256, so each document is hashed once.
const hashes = new Map<string, string>();

/** The SHA-256 of `text`, lowercase hex; null where Web Crypto isn't there. */
export async function sha256Hex(text: string): Promise<string | null> {
  const known = hashes.get(text);
  if (known) return known;
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) return null;
  const digest = new Uint8Array(await subtle.digest('SHA-256', new TextEncoder().encode(text)));
  const hex = [...digest].map((b) => b.toString(16).padStart(2, '0')).join('');
  hashes.set(text, hex);
  return hex;
}

/**
 * Runs a public query, the same for everyone, as `GET /v1/gql` with its persisted-query hash
 * (ADR 0035), so the CDN and the browser can cache the answer. No cookie goes with it: the API
 * never reads one over GET, so this is only for reads that don't depend on who asks. An unknown
 * hash is answered `PersistedQueryNotFound`; then the text goes once with its hash. Mutations,
 * signed-in reads and anything too long for an address use `gql` (POST).
 */
export async function gqlPublic<TResult, TVariables>(
  doc: TypedDocumentString<TResult, TVariables>,
  variables: TVariables,
  fetcher: Fetch = fetch,
): Promise<TResult> {
  const query = doc.toString();
  const hash = /^\s*query\b/.test(query) ? await sha256Hex(query) : null;
  if (!hash) return gql(doc, variables, fetcher);
  const extensions = JSON.stringify({ persistedQuery: { version: 1, sha256Hash: hash } });
  const vars = variables && Object.keys(variables as object).length ? JSON.stringify(variables) : '';
  const address = (withText: boolean) => {
    const params = new URLSearchParams();
    if (withText) params.set('query', query);
    if (vars) params.set('variables', vars);
    params.set('extensions', extensions);
    return `${apiUrl()}/v1/gql?${params}`;
  };
  const once = async (withText: boolean): Promise<Response> => {
    const signal = AbortSignal.timeout(gqlDeadline());
    try {
      const response = await fetcher(address(withText), { method: 'GET', credentials: 'omit', signal });
      // Read the body here, inside this call's deadline.
      const text = await response.text();
      return new Response(text, { status: response.status, headers: response.headers });
    } catch {
      if (signal.aborted) throw new ApiError(unreachableMessage(), 'timeout');
      throw new ApiError(unreachableMessage(), 'offline');
    }
  };
  if (address(true).length > GQL_GET_MAX_URL) return gql(doc, variables, fetcher);
  let response = await once(false);
  let miss = false;
  try {
    const body = (await response.clone().json()) as GqlBody<TResult>;
    const first = body.errors?.[0];
    miss = first?.message === 'PersistedQueryNotFound' || first?.extensions?.code === 'persisted_query_not_found';
  } catch {
    // Not JSON: answerOf says so below.
  }
  if (miss) response = await once(true);
  return answerOf<TResult>(response, AbortSignal.timeout(gqlDeadline()));
}

/** `back` when it is a path on this site; otherwise `/`. Rejects `//host`, backslash and control-character (tab, newline) forms that browsers read as another host. */
export function safeBack(back: string): string {
  if (/[\u0000-\u001F\u007F\\]/.test(back)) return '/';
  return back.startsWith('/') && !back.startsWith('//') ? back : '/';
}

/** The address that starts signing in with a platform, and comes back to `back`. */
export function signInUrl(platform: 'twitch' | 'kick' | 'discord', back = '/'): string {
  const returnTo = encodeURIComponent(safeBack(back));
  return `${apiUrl()}/v1/auth/${platform}/login?return_to=${returnTo}`;
}

/** The address that links another platform to the signed-in account, and comes back to `back`. */
export function linkUrl(platform: 'twitch' | 'kick' | 'discord', back = '/me/settings/account'): string {
  return `${signInUrl(platform, back)}&link=true`;
}

/** A REST call's error: `{ error, message }` from the API, or a stand-in when it didn't answer. */
async function restError(response: Response): Promise<ApiError> {
  if (response.status === 429) return new ApiError('Too many requests. Try again in a moment.', 'rate_limited');
  try {
    const body = (await response.json()) as { error?: string; message?: string; matches?: unknown };
    return seen(new ApiError(body.message ?? 'Something went wrong. Try again.', body.error ?? 'error', similarFrom(body.matches)));
  } catch {
    return new ApiError(serverMessage(), 'bad_answer');
  }
}

/** The upload's answer: the new emote, pending while its files are made. */
export type Uploaded = { id: string; name: string; state: string };

/** Who can find an emote (ADR 0020): public, unlisted (by link only, set by staff) or private. */
export type EmoteVisibility = 'PUBLIC' | 'UNLISTED' | 'PRIVATE';

/**
 * The flags an upload may set at once (all off, and public, when left out): overlaying
 * (zero-width) and private. Unlisted is for staff; NSFW emotes aren't allowed (ADR 0020).
 */
/** `keepUnlisted`: don't ask for a public listing (only with instant approval, ADR 0041 amendment 2). */
export type UploadFlags = {
  zeroWidth: boolean;
  visibility: EmoteVisibility;
  keepUnlisted: boolean;
  /** A seasonal version (ADR 0063): the season's key, sent with `seasonalOriginal` or not at all. */
  seasonalSeason: string;
  /** The emote this upload is the seasonal version of (its ID). */
  seasonalOriginal: string;
  /** Go ahead although the picture looks like an existing emote (`looks_like_existing`). */
  uploadAnyway: boolean;
};

/**
 * The multipart form of an upload: name, tags (comma-separated), the flags that are on, the
 * visibility unless public (a private one also sends the older `private` flag), the file.
 */
export function uploadForm(file: Blob, name: string, tags: string[], flags?: Partial<UploadFlags>, ownerId?: string | null): FormData {
  const form = new FormData();
  form.set('name', name);
  // Upload as (ADR 0014): an account you edit with Upload owns it. Left out for your own.
  if (ownerId) form.set('owner_id', ownerId);
  if (tags.length) form.set('tags', tags.join(','));
  if (flags?.zeroWidth) form.set('zero_width', 'true');
  if (flags?.keepUnlisted) form.set('keep_unlisted', 'true');
  if (flags?.uploadAnyway) form.set('upload_anyway', 'true');
  if (flags?.seasonalSeason) form.set('seasonal_season', flags.seasonalSeason);
  if (flags?.seasonalOriginal) form.set('seasonal_original', flags.seasonalOriginal);
  if (flags?.visibility === 'PRIVATE') form.set('private', 'true');
  if (flags?.visibility && flags.visibility !== 'PUBLIC') form.set('visibility', flags.visibility.toLowerCase());
  form.set('file', file);
  return form;
}

/** What `uploadEmote` takes besides the file and fields. */
export type UploadOptions = {
  /** Aborts the upload: it rejects with code `aborted`. */
  signal?: AbortSignal;
  /** No progress for this long (default `UPLOAD_STALL_MS`) rejects with code `stalled`. */
  stallMs?: number;
  /** Waiting for the answer after the last byte (default `UPLOAD_ANSWER_MS`); also `stalled`. */
  answerMs?: number;
};

/**
 * Uploads an emote (`POST /v1/emotes`, multipart). Throws `ApiError` with the API's code.
 * `progress` gets the share of bytes sent (0 to 1); XHR, since fetch can't report an upload's
 * progress. It never hangs: no progress for `stallMs` ends it (`stalled`), and `signal` cancels it (`aborted`).
 */
export function uploadEmote(
  file: File,
  name: string,
  tags: string[],
  flags?: Partial<UploadFlags>,
  progress?: (share: number) => void,
  ownerId?: string | null,
  options: UploadOptions = {},
): Promise<Uploaded> {
  return sendForm<Uploaded>('/v1/emotes', uploadForm(file, name, tags, flags, ownerId), progress, options);
}

/**
 * Uploads your profile picture (`POST /v1/me/avatar`, multipart, ADR 0051), with progress and the
 * same stall and cancel rules as an emote upload. The answer is read back through GraphQL
 * (`myAvatars`), so nothing of the REST shape is used.
 */
export function uploadAvatar(file: File, progress?: (share: number) => void, options: UploadOptions = {}): Promise<unknown> {
  const form = new FormData();
  form.set('file', file);
  return sendForm<unknown>('/v1/me/avatar', form, progress, options);
}

/** Sends a multipart form to the API with progress. */
async function sendForm<T>(path: string, form: FormData, progress: ((share: number) => void) | undefined, options: UploadOptions): Promise<T> {
  const response = await sendXhr('POST', `${apiUrl()}${path}`, form, { credentials: true }, progress, options);
  if (!response.ok) throw await restError(response);
  try {
    return (await response.json()) as T;
  } catch {
    throw new ApiError(serverMessage(), 'bad_answer');
  }
}

/** Sends a body with XHR (fetch can't report an upload's progress) and hands back whatever was answered. */
function sendXhr(
  method: 'POST' | 'PUT',
  url: string,
  body: XMLHttpRequestBodyInit,
  init: { credentials?: boolean; headers?: Record<string, string> },
  progress: ((share: number) => void) | undefined,
  options: UploadOptions,
): Promise<Response> {
  const { signal, stallMs = UPLOAD_STALL_MS, answerMs = UPLOAD_ANSWER_MS } = options;
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(new ApiError(CANCELLED, 'aborted'));
    const xhr = new XMLHttpRequest();
    let timer: ReturnType<typeof setTimeout> | undefined;
    let settled = false;
    const end = (out: ApiError | Response) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
      if (out instanceof ApiError) {
        xhr.abort();
        reject(out);
      } else resolve(out);
    };
    const watch = (ms: number) => {
      clearTimeout(timer);
      timer = setTimeout(() => end(new ApiError(STALLED, 'stalled')), ms);
    };
    const onAbort = () => end(new ApiError(CANCELLED, 'aborted'));
    signal?.addEventListener('abort', onAbort);
    xhr.open(method, url);
    xhr.withCredentials = !!init.credentials;
    for (const [k, v] of Object.entries(init.headers ?? {})) xhr.setRequestHeader(k, v);
    xhr.responseType = 'text';
    xhr.upload.onprogress = (e) => {
      watch(stallMs);
      if (progress && e.lengthComputable) progress(e.loaded / e.total);
    };
    xhr.upload.onload = () => watch(answerMs);
    xhr.onerror = () => end(new ApiError(unreachableMessage(), 'offline'));
    xhr.onload = () => {
      if (!settled) end(new Response(xhr.responseText || null, { status: xhr.status }));
    };
    watch(stallMs);
    xhr.send(body);
  });
}

/** What `uploadOfflineScreen` takes besides the file. */
export type OfflineScreenUploadOptions = UploadOptions & {
  /** The upload has its id: a cancel after this also has to delete it (`deleteOfflineScreen`). */
  onstart?: (id: string) => void;
};

/**
 * Uploads an offline screen (ADR 0093): asks for a presigned address, sends the bytes straight to
 * storage with progress, then tells the API they are there. The answer is read back through GraphQL
 * (`myOfflineScreens`), so nothing of the REST shape is used. `type` is one of the limits' formats.
 */
export async function uploadOfflineScreen(file: File, type: string, progress?: (share: number) => void, options: OfflineScreenUploadOptions = {}): Promise<void> {
  const { signal, onstart } = options;
  const post = async (path: string, body?: unknown): Promise<Response> => {
    let response: Response;
    try {
      response = await fetch(`${apiUrl()}/v1/me/offline-screen/uploads${path}`, {
        method: 'POST',
        credentials: 'include',
        ...(body ? { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) } : {}),
        signal,
      });
    } catch {
      throw signal?.aborted ? new ApiError(CANCELLED, 'aborted') : new ApiError(unreachableMessage(), 'offline');
    }
    if (!response.ok) throw await restError(response);
    return response;
  };
  const up = (await (await post('', { size: file.size, content_type: type })).json()) as { id: string; url: string; headers?: Record<string, string> };
  onstart?.(up.id);
  // The browser sets the length itself and won't let a page set it; everything else is signed.
  const headers = Object.fromEntries(Object.entries(up.headers ?? {}).filter(([k]) => k.toLowerCase() !== 'content-length'));
  const put = await sendXhr('PUT', up.url, file, { headers }, progress, options);
  if (!put.ok) throw new ApiError('The upload didn’t go through. Try again.', 'upload_failed');
  await post(`/${encodeURIComponent(up.id)}/finalize`);
}

/** The words for an upload that went quiet, and for one the sender stopped. */
export const STALLED = 'Upload stalled. Check your connection and try again.';
export const CANCELLED = 'Canceled.';

/** Ends the session (`POST /v1/auth/logout`). */
export async function signOut(): Promise<void> {
  let response: Response;
  try {
    response = await fetch(`${apiUrl()}/v1/auth/logout`, { method: 'POST', credentials: 'include' });
  } catch {
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (!response.ok && response.status !== 401) throw await restError(response);
}

/**
 * `POST /v1/cosmetics/images`'s answer, in the REST shape (snake_case, lower-case kind). Only the
 * ID is used: the picture is always read back through GraphQL (`cosmeticImage`), because bytes the
 * API already has come back at once, ready, and a REST file list isn't the GraphQL one.
 */
export type CosmeticUpload = { id: string; kind: 'badge' | 'paint'; ready: boolean; created_at?: string };

/** The types a direct upload may declare (ADR 0036); anything else goes through the form. */
const DIRECT_TYPES = ['image/png', 'image/gif', 'image/webp', 'image/avif', 'image/jpeg'];

/**
 * Uploads a badge or paint picture (staff). Poll `cosmeticImage(id)` until ready. Sends the bytes
 * straight to storage when the API offers it (ADR 0036: a presigned `PUT`, then finalize), so a
 * large original doesn't pass through the API; otherwise, or if that path can't be used, as a form
 * to `POST /v1/cosmetics/images`. Both answer the same.
 */
export async function uploadCosmeticImage(file: File, kind: 'badge' | 'paint', signal?: AbortSignal): Promise<CosmeticUpload> {
  const direct = await uploadDirect(file, kind, signal);
  return direct ?? uploadPictureForm(file, kind, signal);
}

/**
 * The direct upload, or `null` where it isn't available (an API without it, `501
 * direct_upload_off`, a type it doesn't take, storage that can't be reached from the browser): the
 * caller then sends the form. A refusal the form would get too (too large, a bad type, a picture
 * that doesn't fit) is thrown as it is.
 */
async function uploadDirect(file: File, kind: 'badge' | 'paint', signal?: AbortSignal): Promise<CosmeticUpload | null> {
  if (!DIRECT_TYPES.includes(file.type) || file.size < 1) return null;
  const stopped = () => new ApiError('Canceled.', 'aborted');
  let response: Response;
  try {
    response = await fetch(`${apiUrl()}/v1/cosmetics/images/uploads`, {
      method: 'POST',
      credentials: 'include',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ kind, size: file.size, content_type: file.type }),
      signal,
    });
  } catch {
    if (signal?.aborted) throw stopped();
    return null;
  }
  // 415 for an AVIF: an API from before AVIF uploads. The form's answer is the one to show.
  if ([404, 405, 501].includes(response.status) || (response.status === 415 && file.type === 'image/avif')) return null;
  if (response.status === 429) throw new ApiError('Too many uploads. Try again in a moment.', 'rate_limited');
  if (!response.ok) throw await restError(response);
  const up = (await response.json()) as { id: string; url: string; headers: Record<string, string> };
  // The browser sets the length itself (and won't let a page set it); the type must be the signed one.
  const headers = Object.fromEntries(Object.entries(up.headers ?? {}).filter(([k]) => k.toLowerCase() !== 'content-length'));
  try {
    const put = await fetch(up.url, { method: 'PUT', headers, body: file, signal });
    if (!put.ok) return null;
  } catch {
    if (signal?.aborted) throw stopped();
    // Storage unreachable from here (no CORS, a blocked host): the form still works.
    return null;
  }
  try {
    response = await fetch(`${apiUrl()}/v1/cosmetics/images/uploads/${encodeURIComponent(up.id)}/finalize`, { method: 'POST', credentials: 'include', signal });
  } catch {
    if (signal?.aborted) throw stopped();
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (response.status === 429) throw new ApiError('Too many uploads. Try again in a moment.', 'rate_limited');
  if (!response.ok) throw await restError(response);
  return (await response.json()) as CosmeticUpload;
}

/** `POST /v1/cosmetics/images` with the picture as a form. */
async function uploadPictureForm(file: File, kind: 'badge' | 'paint', signal?: AbortSignal): Promise<CosmeticUpload> {
  const form = new FormData();
  form.set('kind', kind);
  form.set('file', file);
  let response: Response;
  try {
    response = await fetch(`${apiUrl()}/v1/cosmetics/images`, { method: 'POST', credentials: 'include', body: form, signal });
  } catch {
    if (signal?.aborted) throw new ApiError('Canceled.', 'aborted');
    throw new ApiError(unreachableMessage(), 'offline');
  }
  if (response.status === 429) throw new ApiError('Too many uploads. Try again in a moment.', 'rate_limited');
  if (!response.ok) throw await restError(response);
  return (await response.json()) as CosmeticUpload;
}
