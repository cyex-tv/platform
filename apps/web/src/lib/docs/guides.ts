// The guide sections of /developers, as data: the page renders them in order, and the index's
// Notes group lists them. Inline `code` and [links](#anchor) are written as in the API spec.
import { EX, paragraphs, withoutDecisions, type Segment } from './example';
import spec from '../../../../../openapi/openapi.json';
import { baseUrl } from './rest';

export type Block =
  | { t: 'lede'; text: Segment[][] }
  | { t: 'p'; text: Segment[][] }
  | { t: 'ol' | 'ul'; items: Segment[][][] }
  | { t: 'base'; rows: [string, string][] }
  | { t: 'fmt'; rows: [string, Segment[][]][]; plain?: boolean }
  | { t: 'codes'; rows: ErrorCodeRow[] }
  | { t: 'note'; text: Segment[][] }
  | { t: 'pre'; code: string };

export interface ErrorCodeRow {
  code: string;
  group: string;
  meaning: string;
  when: string;
}

/** Every stable error code, from `components.schemas.ErrorCode` of the spec (the one list in the API). */
export const errorCodes: ErrorCodeRow[] = (
  (spec.components.schemas as unknown as Record<string, { 'x-codes'?: ErrorCodeRow[] }>).ErrorCode?.['x-codes'] ?? []
).map((c) => ({ ...c, meaning: withoutDecisions(c.meaning), when: withoutDecisions(c.when) }));

export interface Guide {
  id: string;
  title: string;
  /** What the filter matches besides the title. */
  search: string;
  blocks: Block[];
}

const ws = baseUrl.replace(/^http/, 'ws');
const SPEC = 'https://github.com/cyex-tv/platform/blob/main';

const lede = (s: string): Block => ({ t: 'lede', text: paragraphs(s) });
const p = (s: string): Block => ({ t: 'p', text: paragraphs(s) });
const note = (s: string): Block => ({ t: 'note', text: paragraphs(s) });
const ol = (...items: string[]): Block => ({ t: 'ol', items: items.map(paragraphs) });
const ul = (...items: string[]): Block => ({ t: 'ul', items: items.map(paragraphs) });
const fmt = (...rows: [string, string][]): Block => ({ t: 'fmt', rows: rows.map(([k, v]) => [k, paragraphs(v)]) });
/** A grid whose left column is a name, not a value. */
const table = (...rows: [string, string][]): Block => ({ ...(fmt(...rows) as Extract<Block, { t: 'fmt' }>), plain: true });

export const guides: Guide[] = [
  {
    id: 'start-here',
    title: 'Start here',
    search: 'basics intro overview chat client',
    blocks: [
      lede('cyex.tv hosts emotes for Twitch and Kick chat. Use this API to read them from chat clients, bots, and tools.'),
      p('A chat client needs three reads and one socket:'),
      ol(
        `Look up the channel by its platform ID with [Get a channel](#rest-get_channel) to get its active set.`,
        `Fetch that set with [Get a set](#rest-get_set), along with [the global set](#rest-get_global_set), which applies to every channel.`,
        `Render each emote from its CDN files; see [Emotes and files](#emotes-and-files).`,
        `Stay up to date with [the event socket](#ws-events) instead of polling.`,
      ),
      note('Reads are public with no API key or sign-in required. CORS is open to all origins, so browser extensions can call the API directly from twitch.tv or kick.com.'),
    ],
  },
  {
    id: 'bot-commands',
    title: 'Bot commands',
    search: 'bot chat command lookup emote channel set curl fetch javascript !emote !emotes twitch kick example',
    blocks: [
      p('A chat bot can answer `!emote <name>` and `!emotes` with two public reads, no key or sign-in. For a high-volume bot, add an [API key](#api-keys).'),
      p('Look up an emote by name with [searchEmotes](#gql-query-searchEmotes). `exact: true` matches the name as written; the result carries the emote’s `id`, which links to `https://cyex.tv/emotes/<id>`.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/gql' \\n  -H 'content-type: application/json' \\n  -d '{"query":"query($q:String!){ searchEmotes(query:$q, exact:true, perPage:1){ total items{ id name owner{ displayName } } } }","variables":{"q":"${EX.emoteName}"}}'\n\n{ "data": { "searchEmotes": { "total": 1,\n  "items": [ { "id": "${EX.emoteId}", "name": "${EX.emoteName}", "owner": { "displayName": "Lumen Fox" } } ] } } }` },
      p('To list a channel’s emotes, get the channel with [Get a channel](#rest-get_channel) for its `active_set_id`, then read the set with [a set’s emotes](#rest-get_set_emotes). A channel is found by its platform and platform ID, not its login.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/channels/twitch/${EX.twitchId}'\n\n{ "platform": "twitch", "platform_channel_id": "${EX.twitchId}", "login": "${EX.login}",\n  "active_set_id": "${EX.setId}", … }\n\ncurl -s '${baseUrl}/v1/sets/${EX.setId}/emotes?per_page=120'` },
      { t: 'pre', code: `// Node.js 18+ or any browser: the reply for "!emote foxwave"\nconst API = '${baseUrl}/v1';\n\nexport async function emoteCommand(name) {\n  const res = await fetch(\`\${API}/gql\`, {\n    method: 'POST',\n    headers: { 'content-type': 'application/json' },\n    body: JSON.stringify({\n      query: 'query($q: String!) { searchEmotes(query: $q, exact: true, perPage: 1) { items { id name } } }',\n      variables: { q: name },\n    }),\n  });\n  if (res.status === 429) return 'Try again in a moment.';\n  const { data } = await res.json();\n  const hit = data?.searchEmotes?.items?.[0];\n  return hit ? \`\${hit.name}: https://cyex.tv/emotes/\${hit.id}\` : \`No emote called \${name}.\`;\n}` },
      note('Cache replies for a few seconds and honor `Retry-After` on a `429` (see [Rate limits](#rate-limits)). Keep emote and channel IDs as strings.'),
    ],
  },
  {
    id: 'base-urls',
    title: 'Base URLs',
    search: 'host server version v1 openapi schema',
    blocks: [
      {
        t: 'base',
        rows: [
          ['REST', `${baseUrl}/v1`],
          ['GraphQL', `${baseUrl}/v1/gql`],
          ['Events', `${ws}/v1/events`],
          ['Files', 'https://cdn.cyex.tv'],
        ],
      },
      fmt(
        ['/v1/…', 'REST: cacheable reads, sign-in, and uploads. JSON with `snake_case` fields.'],
        ['/v1/gql', 'GraphQL: everything else. Fields use `camelCase`; enums use `SCREAMING_SNAKE_CASE` (`TWITCH`).'],
        ['/v1/events', 'Event socket using JSON frames, designed for chat clients.'],
        ['/v1/gql/ws', 'The same live events over GraphQL subscriptions (`graphql-transport-ws`).'],
      ),
      p('All endpoints live under `/v1`. Within v1, changes are strictly additive: anything being removed is deprecated first and only removed in v2.'),
      p(`This reference is generated from the machine-readable specs: [openapi.json](${SPEC}/openapi/openapi.json) and [schema.graphql](${SPEC}/schema/schema.graphql).`),
    ],
  },
  {
    id: 'ids',
    title: 'IDs',
    search: 'id ids snowflake ulid string number 64-bit store',
    blocks: [
      p(`Emote, account, and set IDs are 64-bit Snowflakes formatted as digit strings, like \`${EX.emoteId}\`. Because JavaScript numbers can’t represent all 64-bit integers safely, always store and send them as strings. This applies to every referencing field (\`owner_id\`, \`set_id\`, \`emote_id\`, \`active_set_id\`, and so on) across REST, GraphQL, and the event socket.`),
      p('Snowflakes aren’t secret and shouldn’t be parsed for internal structure, though they sort chronologically: larger values are newer. All other IDs (badges, paints, roles, orders, images, notifications) are 26-character ULIDs.'),
      note('Emotes, accounts, and sets previously used ULIDs. Until 2027/06/01 (see [Versioning and deprecations](#versioning)), every endpoint that accepts these IDs also accepts legacy ULIDs, and `/emotes/<ULID>`, `/users/<ULID>`, and `/sets/<ULID>` redirect to the new URLs. Responses always return Snowflakes, so migrate stored IDs to Snowflake strings. Event topics use `set:<Snowflake>`, though `set:<ULID>` still works.'),
    ],
  },
  {
    id: 'naming',
    title: 'Names in REST and GraphQL',
    search: 'naming snake_case camelCase enum case per_page perPage is_static isStatic rest graphql mapping',
    blocks: [
      p('REST and GraphQL return the same data with identical values; only identifier casing differs according to fixed rules. Automated tests verify parity across every resource.'),
      table(
        ['Field names', 'REST uses `snake_case`, GraphQL uses `camelCase`: `is_static` / `isStatic`, `platform_user_id` / `platformUserId`, `removed_ids` / `removedIds`.'],
        ['Enum values', 'REST uses lowercase, GraphQL uses `SCREAMING_SNAKE_CASE`: `twitch` / `TWITCH`, `approved` / `APPROVED`, `linear_gradient` / `LINEAR_GRADIENT`.'],
        ['Inputs', 'The same rules apply to query parameters and request bodies: `per_page` / `perPage`, `user_ids` / `userIds`. `GET /v1/cosmetics/users` takes a comma-separated `ids` parameter; GraphQL `userCosmetics` takes a `userIds` list.'],
        ['IDs and times', 'Identical in both: Snowflakes as strings, timestamps as RFC 3339 with milliseconds.'],
        ['Lists', 'REST wraps lists in an object (`{ "sets": [ … ] }`, `{ "users": [ … ] }`); GraphQL returns the list directly.'],
      ),
    ],
  },
  {
    id: 'signing-in',
    title: 'Signing in',
    search: 'auth authentication session cookie origin login',
    blocks: [
      p('Public reads need no authentication. Actions on behalf of an account (uploads, sets, channel settings, moderation) require a session.'),
      p('Sessions come from signing in with Twitch or Kick on cyex.tv. [Start sign-in](#rest-login) redirects the browser to the platform; [Finish sign-in](#rest-callback) sets the `cyex_tv_session` cookie. It lasts 30 days and renews on activity.'),
      p('The cookie is `HttpOnly` and `SameSite=Lax`, and any write request using it must include `Origin: https://cyex.tv` to prevent cross-site requests. Code samples for signed-in calls read your cookie from `CYEX_TV_SESSION` so you can test them against your account.'),
      fmt(
        ['signed_out', 'Missing or expired session. Sign in again.'],
        ['forbidden', 'Signed in, but missing the required permission.'],
        ['bad_origin', 'Request sent from an untrusted origin.'],
      ),
      note('Desktop apps use a Bearer token instead of a cookie; see [App sign-in](#app-sign-in).'),
    ],
  },
  {
    id: 'app-sign-in',
    title: 'App sign-in',
    search: 'app desktop deck oauth pkce loopback bearer token refresh client_id scope consent register developer cyex_app',
    blocks: [
      lede('Desktop apps such as cyex deck sign in through the browser and receive a Bearer token. The app never sees a Twitch or Kick token, and users can revoke access from cyex.tv.'),
      p('The flow uses OAuth 2.0 authorization code with PKCE (S256) and a loopback redirect (RFC 6749, 7636, and 8252). Apps are public clients with no client secret. cyex deck is built in; you register your own app in Settings → Account → Developers (up to 5 per account) and get a client ID that starts with `cyex_app_`. An app on this computer uses a loopback redirect; a website registers an https redirect URI ([From a website](#app-sign-in-website)); an app with no browser to open can use [a device code](#device-sign-in) instead.'),
      ol(
        'Generate a random verifier (43 to 128 characters from `A-Z a-z 0-9 - . _ ~`), its unpadded challenge `base64url(sha256(verifier))`, and a random `state`. Listen on `http://127.0.0.1:<any free port>` at the redirect path you set when you registered the app, such as `/callback`.',
        'Open [Start app sign-in](#rest-authorize) in the browser with `response_type=code`, `client_id`, `redirect_uri`, `code_challenge`, `code_challenge_method=S256`, and `state`. The user signs in on cyex.tv if needed and chooses Allow or Deny on the consent screen, which shows your app’s name and your name, and says “Not made by cyex.tv”.',
        'The browser redirects back to your listener with `code` and `state`, or `error=access_denied`. Verify that `state` matches what you sent.',
        'Exchange the code at [Get app tokens](#rest-token) with a form-encoded request containing `grant_type=authorization_code`, `code`, `code_verifier`, `client_id`, and the same `redirect_uri`. Send `access_token` as `Authorization: Bearer <token>`.',
        'Before the access token expires, refresh it at the same endpoint with `grant_type=refresh_token`, `refresh_token`, and `client_id`. Store the new refresh token: each one is single-use.',
        'To sign out, call [Sign an app out](#rest-revoke) with either token, or [Sign out](#rest-logout) with the Bearer token.',
      ),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/token' \\\n  -d grant_type=authorization_code \\\n  -d client_id=cyex-deck \\\n  -d code=… -d code_verifier=… \\\n  -d redirect_uri=http://127.0.0.1:53682/callback\\n\\n{ "access_token": "…", "token_type": "Bearer", "expires_in": 3600,\\n  "refresh_token": "…", "scope": "sets.emotes cosmetics.select" }` },
      table(
        ['client_id', '`cyex-deck` (cyex deck), or the `cyex_app_…` ID of an app you registered in Settings → Account → Developers. The client ID is public.'],
        ['redirect_uri', '`http://127.0.0.1:<port><path>` or `http://[::1]:<port><path>` on any port, where the path is the one you registered (cyex deck uses `/callback`). `localhost`, `https`, and custom schemes are rejected.'],
        ['Code', 'Single-use, valid for 2 minutes. A wrong verifier invalidates it; reusing a code revokes the session it created.'],
        ['Access token', 'Valid for 1 hour. After that, the API returns `signed_out` until you refresh.'],
        ['Refresh token', 'Valid for 60 days, reset on each refresh. Each token is single-use: presenting an already-used token revokes the entire session, so never retry a refresh with an old token.'],
        ['Signing out', 'People can sign out of a single app under Settings → Account → Connected apps; Sign out everywhere revokes it along with all other sessions. Deleting a registered app signs out everyone who signed in with it.'],
        ['Revoked apps', 'If staff revoke your app, its tokens stop working at once and sign-in answers `invalid_client`. If staff remove a scope, calls that need it answer `insufficient_scope`; one they add counts only for new sign-ins. You get a notification, and `myApps` shows it in `revokedAt`, `revokedReason`, and `blockedScopes`.'],
        ['Limits', '`/v1/auth/app/*` shares the sign-in limit (30 requests per minute per IP); GraphQL requests count against a limit that all apps and tokens of the account share, apart from the website’s.'],
      ),
      p('Access tokens last 1 hour and refresh tokens 60 days. Refresh tokens rotate: every refresh returns a new one, so a program holding tokens must store the new refresh token each time and drop the old one. Presenting an old refresh token signs the whole session out (reuse detection).'),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/token' \\\n  -d grant_type=refresh_token \\\n  -d client_id=cyex_app_… \\\n  -d refresh_token=…\n\n{ "access_token": "…", "token_type": "Bearer", "expires_in": 3600,\n  "refresh_token": "… (new, store it)", "scope": "sets.emotes cosmetics.select" }` },
      p('Scopes control which mutations a token can run, and some queries. Every app can read what is public and your own account (without invisible roles), sets, emotes, channels, and cosmetics. `editorSets` and `channelEditableSets` need `sets.emotes` or `channels.active_set`, `channelActivatableSets` needs `channels.active_set`, and `channelEditAccess` needs `editors.read`. Any other query or mutation returns `insufficient_scope`, and uploads are rejected. Standard permission checks still apply (set owner, account editors with `EMOTES`, set editors, and set capacity); staff permissions never apply to app tokens.'),
      fmt(
        ['sets.emotes', 'Manage emotes in sets you can edit: [addSetEmote](#gql-mutation-addSetEmote), [updateSetEmote](#gql-mutation-updateSetEmote), [removeSetEmote](#gql-mutation-removeSetEmote).'],
        ['channels.active_set', 'Choose a channel’s active set with [setActiveSet](#gql-mutation-setActiveSet), for the channel’s owner and account editors with `SETS` or `CHANNELS`. [channelActivatableSets](#gql-query-channelActivatableSets) lists the sets they can pick. No other channel setting can be changed.'],
        ['editors.read', 'Ask whether someone else may edit emotes in a channel with [channelEditAccess](#gql-query-channelEditAccess). Read-only.'],
        ['cosmetics.select', 'Choose your cosmetics with [selectCosmetics](#gql-mutation-selectCosmetics) and list what you own with `me { user { cosmetics } }` ([Users](#user-graph)).'],
      ),
      p('To check what you can edit in a channel beforehand, query [channelEditableSets](#gql-query-channelEditableSets) with the platform and the channel’s ID or login. It returns the channel (including `activeSetId`), your role, `canEditActiveSet`, and each editable set with your access reason (`OWNER`, `ACCOUNT_EDITOR`, `SET_EDITOR`, `STAFF`), `capacity`, and `slotsUsed`.'),
      p('To let a channel’s cyex.tv editors use a chat command, ask [channelEditAccess](#gql-query-channelEditAccess) with the platform, the channel’s ID and the chatter’s user ID, and act when `canEditActiveSet` is true. Ask on every command, because editors can be removed at any time. The token’s own account must be the channel’s owner or an editor who can change its emotes. The answer only covers sets that account can edit too, and staff permissions don’t count. Someone without a cyex.tv account gets `false`.'),
      { t: 'pre', code: `query { channelEditAccess(platform: TWITCH, id: "${EX.twitchId}", userId: "…") { role canEditActiveSet setIds } }` },
      fmt(
        ['invalid_grant', 'The code or refresh token is invalid, expired, or already used. Start sign-in again.'],
        ['invalid_client', 'Unknown `client_id`, or the app was revoked.'],
        ['insufficient_scope', 'The token doesn’t have permission to run that query or mutation. Perform this action on cyex.tv instead.'],
      ),
    ],
  },
  {
    id: 'app-sign-in-website',
    title: 'Sign in from a website',
    search: 'website web server https redirect_uri redirect uri callback pkce state code exchange bot bots editor server session confidential',
    blocks: [
      lede('A website or server can sign people in with their cyex.tv account and act for them, using the same authorization code flow with PKCE as [App sign-in](#app-sign-in), but with an https redirect instead of a loopback address.'),
      ol(
        'In Settings → Account → Developers, register your app and add the exact https redirect URI, such as `https://bot.example.com/cyex/callback`. The host can’t be `localhost` or an IP address.',
        'For each sign-in, your server makes a random PKCE verifier (S256) and a random `state`, and keeps both in that user’s server session.',
        'Send the browser to `https://api.cyex.tv/v1/auth/app/authorize` with `response_type=code`, `client_id=cyex_app_…`, `redirect_uri=<the exact registered URI>`, `code_challenge`, `code_challenge_method=S256`, and `state`.',
        'cyex.tv shows the consent screen with your app’s name, your name, and “Not made by cyex.tv”, then sends the browser back to your redirect URI with `code` and `state`, or `error=access_denied`.',
        'Check that `state` matches the one in the session, then exchange the code within 2 minutes.',
      ),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/token' \\\n  -d grant_type=authorization_code \\\n  -d client_id=cyex_app_… \\\n  -d code=… \\\n  -d code_verifier=… \\\n  --data-urlencode redirect_uri=https://bot.example.com/cyex/callback` },
      table(
        ['redirect_uri', 'Must match a registered URI exactly: no trailing-slash, scheme, port, or host variants. An app can have up to 5.'],
        ['Client secret', 'None. Apps are public clients for now; confidential clients may come later. Keep the verifier and tokens on your server.'],
        ['Tokens', 'Access 1 hour, refresh 60 days and rotated on every refresh. See [App sign-in](#app-sign-in).'],
      ),
      p('**Bots.** There are two ways for a bot to act on emotes. The bot’s own cyex.tv account can sign in once with [a device code](#device-sign-in), and streamers add that account as an editor with the Emotes permission. Or each user connects their own cyex.tv account on the bot’s site, and the bot acts with that user’s token, which can only do what that user can do, and only within the app’s scopes.'),
    ],
  },
  {
    id: 'device-sign-in',
    title: 'Sign in with a device code',
    search: 'device code activate oauth rfc 8628 user_code device_code polling interval slow_down authorization_pending headless bot console no browser verification_uri',
    blocks: [
      lede('An app with no browser or no way to listen on the loopback, such as a bot or a command-line tool, can show a short code and let the user approve it on cyex.tv from any device. The app receives the same Bearer tokens as in [App sign-in](#app-sign-in).'),
      p('This is the OAuth 2.0 Device Authorization Grant (RFC 8628). Register your app in Settings → Account → Developers and turn Device sign-in on. The same scopes and limits as App sign-in apply.'),
      ol(
        'Ask for a code: `POST /v1/auth/app/device` with a form-encoded `client_id` and, optionally, `scope` (space-separated; the default is everything your app is registered for).',
        'Show the user `user_code` and `verification_uri`, or open or show `verification_uri_complete`, which has the code filled in. They sign in on cyex.tv if needed, check the app’s name, and choose Allow or Deny. With the complete address they also confirm that the code is the one on their device, so keep `user_code` in view either way.',
        'While they do, poll `POST /v1/auth/app/token` every `interval` seconds with `grant_type=urn:ietf:params:oauth:grant-type:device_code`, `device_code`, and `client_id`. Stop when you get tokens or an error other than the two below.',
        'On success you get `access_token` and `refresh_token`. Send `access_token` as `Authorization: Bearer <token>`. Refresh with `grant_type=refresh_token`, `refresh_token`, and `client_id`; each refresh token is single-use.',
      ),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/device' \\\n  -d client_id=cyex_app_… \\\n  -d scope='sets.emotes cosmetics.select'\n\n{"device_code":"…","user_code":"BCDF-GHJK","verification_uri":"https://cyex.tv/activate",\n "verification_uri_complete":"https://cyex.tv/activate?code=BCDF-GHJK","expires_in":600,"interval":5}` },
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/token' \\\n  -d grant_type=urn:ietf:params:oauth:grant-type:device_code \\\n  -d client_id=cyex_app_… \\\n  -d device_code=…\n\n{ "access_token": "…", "token_type": "Bearer", "expires_in": 3600,\n  "refresh_token": "…", "scope": "sets.emotes cosmetics.select" }` },
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/auth/app/token' \\\n  -d grant_type=refresh_token \\\n  -d client_id=cyex_app_… \\\n  -d refresh_token=…` },
      table(
        ['Device code', 'Valid for 600 seconds (`expires_in`). The user code is 8 letters shown as `XXXX-XXXX`; users can type it in any case, with or without the dash.'],
        ['interval', '5 seconds. Never poll faster.'],
        ['Access token', 'Valid for 1 hour.'],
        ['Refresh token', 'Valid for 60 days, reset on each refresh. Single-use: store the new one every time.'],
        ['Wrong codes', 'Each account may try 10 wrong codes per 10 minutes on cyex.tv.'],
      ),
      fmt(
        ['authorization_pending', 'The user hasn’t answered yet. Keep polling at your interval.'],
        ['slow_down', 'You polled too fast. Add 5 seconds to your interval and keep going.'],
        ['access_denied', 'The user chose Deny. Stop.'],
        ['expired_token', 'The device code ran out (600 seconds). Ask for a new one.'],
        ['invalid_grant', 'The device code is unknown or was already used. Ask for a new one.'],
        ['invalid_client', 'Unknown `client_id`, or the app was revoked.'],
        ['unauthorized_client', 'Device sign-in is off for this app. Turn it on in Settings → Account → Developers.'],
      ),
    ],
  },
  {
    id: 'api-token',
    title: 'Personal API token',
    search: 'token console bearer personal key copy devtools playground script revoke cyextv',
    blocks: [
      lede('To test the API as yourself from a GraphQL playground or script, generate a personal API token in the browser console. It’s a Bearer token that acts as your account.'),
      ol(
        'Sign in on cyex.tv and open your browser’s developer console.',
        'Run `copy(await cyextv.token())`. The token is copied to your clipboard and isn’t stored on the page.',
        'Send it as `Authorization: Bearer <token>` to `/v1/gql` or any REST endpoint that requires a session.',
      ),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/gql' \\\n  -H 'authorization: Bearer <token>' \\\n  -H 'content-type: application/json' \\\n  -d '{"query":"{ me { id displayName } }"}'` },
      table(
        ['Permissions', 'Matches your account and roles. Owner-only operations and website-only actions (deleting your account, exporting your data, signing out other sessions, creating another token) aren’t allowed.'],
        ['Lifetime', '3 days from creation, regardless of activity. Settings → Account shows when it expires and lets you generate a new one.'],
        ['One at a time', 'Creating a new token revokes the previous one. Limited to 5 per hour.'],
        ['Revoking', 'Signing out in any browser or app, or using Sign out everywhere in Settings → Account, revokes it. You can also revoke it by calling [Sign out](#rest-logout) with the token, calling [revokeSession](#gql-mutation-revokeSession) with its `session_id`, or creating a new token. [mySessions](#gql-query-mySessions) lists it as `Console token`, and [myConsoleToken](#gql-query-myConsoleToken) returns its expiration.'],
      ),
      p('Under the hood, `cyextv.token()` calls [Make a personal API token](#rest-export_token) (or the [createConsoleToken](#gql-mutation-createConsoleToken) mutation), which is restricted to browser sessions on cyex.tv.'),
      note('Anyone with this token can act as your account until it expires or is revoked. Don’t share it in chats or third-party sites, and revoke it when you’re done. Your browser session stays in an `HttpOnly` cookie that scripts can’t read; this is the only way to make a personal token yourself.'),
      p('Need a token that lasts longer, such as for a bot? cyex.tv staff can create one for your account, with an expiration date or without one. It appears under your own token in Settings → Account, where you show it once and can revoke it at any time. You can have several, and they stay active when you sign out. They act as your account without any staff permissions, and can’t be renewed. [myIssuedTokens](#gql-query-myIssuedTokens) lists them.'),
    ],
  },
  {
    id: 'api-keys',
    title: 'API keys',
    search: 'developer key bot read-only bearer cyex_live usage revoke rate limit',
    blocks: [
      lede('Bots and high-volume tools can use a developer API key for dedicated read-only rate limits instead of sharing a per-IP allowance.'),
      ol(
        'Sign in on cyex.tv, open Settings → Account, and go to Developers.',
        'Give the key a name (use one per bot or tool so you can revoke them individually) and create it. Copy it immediately: it’s only shown once.',
        'Send it as `Authorization: Bearer cyex_live_…` on REST read endpoints and `POST /v1/gql` queries.',
      ),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/sets/global' \\n  -H 'authorization: Bearer cyex_live_<key>'` },
      table(
        ['Permissions', 'Public reads only. Requests using an API key run unauthenticated: they never act as your account, carry no roles, and ignore session cookies. Mutations, uploads, sign-in, and WebSockets return `api_key_read_only`.'],
        ['Rate limit', '3.000 requests per minute per key and 3.000 per minute across all keys on an account, replacing the per-IP read and GraphQL limits. `RateLimit-Limit`, `RateLimit-Remaining`, and `RateLimit-Reset` reflect the tighter of the two.'],
        ['Maximum', 'Up to 10 keys per account. Keys can only be created on cyex.tv, not with an API token.'],
        ['Usage', 'Settings → Account shows each key’s prefix, creation and last-used times, and daily request counts for the last 30 days ([myApiKeys](#gql-query-myApiKeys)).'],
        ['Revoking', 'Revoking disables a key within 30 seconds ([revokeApiKey](#gql-mutation-revokeApiKey)). Deleting your account or receiving a staff block also revokes all keys. Signing out does not, so bots keep running.'],
      ),
      note('Revoked or nonexistent keys return `401 api_key_invalid`. Keep keys on your server: a leaked key can only access public data, but it consumes your rate limit.'),
    ],
  },
  {
    id: 'webhooks',
    title: 'Webhooks',
    search: 'webhook push http callback events channel signature hmac retry delivery secret',
    blocks: [
      lede('Webhooks push channel events to your server via HTTP POST, so bots don’t need to keep the event socket open. Channel owners and account editors with the channel settings permission can set them up under Channel settings on the Channel dashboard.'),
      table(
        ['URL', 'Must be an `https://` URL on a public address using port 443. Private, local, and reserved addresses are rejected both when saved and before every delivery. Redirects aren’t followed. Only the channel owner and the webhook’s creator can see the full URL; other editors see only the host.'],
        ['Events', '`set.emote_added`, `set.emote_removed`, `set.emote_renamed`, `channel.active_set_changed`, and `emote.updated` for the channel’s active set; `cosmetic.created`, `cosmetic.updated`, `cosmetic.released`, and `cosmetic.deleted` for the cosmetics catalog. `channel.active_set_changed` is also sent when a theme of the active set is switched on or off: fetch the set again.'],
        ['Maximum', '5 per channel.'],
        ['Retries', 'Respond with a 2xx status within 10 seconds. Any other result is retried up to 8 times with exponential backoff (10 s, 20 s, 40 s, and so on). A webhook is turned off if 5 deliveries in a row fail every attempt, or if at least 20 deliveries failed and more than 80 % of a day’s deliveries did; the channel owner is notified at most once a day and can turn it on again once it is fixed. If 100 deliveries are queued, new ones are dropped and logged.'],
        ['Send test', 'Sends a single `webhook.test` event immediately. The delivery log retains the latest 50 deliveries.'],
      ),
      p('Each delivery sends a JSON payload with `X-Cyex-Signature`, `X-Cyex-Event`, and `X-Cyex-Delivery` headers:'),
      { t: 'pre', code: `{\n  "delivery_id": "1842",\n  "webhook_id": "01JDK3Z8Q4M9V2N6R7T5W1X0YA",\n  "channel": { "platform": "twitch", "id": "${EX.twitchId}", "login": "${EX.login}" },\n  "event": {\n    "id": "90211",\n    "type": "set.emote_added",\n    "created_at": "2026-11-26T14:05:00.000+00:00",\n    "data": { "set_id": "${EX.setId}", "emote_id": "${EX.emoteId}", "name": "KEKW" }\n  }\n}` },
      p('`event.data` matches the payload sent by [the event socket](#live-events). Delivery is at-least-once and not guaranteed to arrive in order: use `delivery_id` to deduplicate and `event.id` to order events. Manage webhooks via [createWebhook](#gql-mutation-createWebhook), [updateWebhook](#gql-mutation-updateWebhook), [testWebhook](#gql-mutation-testWebhook), and [webhookDeliveries](#gql-query-webhookDeliveries).'),
    ],
  },
  {
    id: 'webhook-signatures',
    title: 'Verifying webhook signatures',
    search: 'signature verify hmac sha256 secret x-cyex-signature timestamp replay node python rust',
    blocks: [
      p('Each webhook has a secret (`cyexhook_…`), shown once when you add the webhook or make a new secret. Every delivery includes `X-Cyex-Signature: t=<unix seconds>,v1=<signature>`, where the signature is the hex HMAC-SHA256 of `<t>.<body>` signed with the secret. For 24 hours after you make a new secret, the header includes a second `v1=` signed with the previous secret; accept the delivery if any `v1` matches.'),
      ol(
        'Read the raw request body as bytes before parsing JSON.',
        'Split the header on `,` and extract `t` and `v1`.',
        'Compute the hex HMAC-SHA256 of `<t>.<body>` using the secret and compare it to `v1` in constant time.',
        'Reject the delivery if `t` differs from your clock by more than 5 minutes to prevent replay attacks.',
      ),
      { t: 'pre', code: `// Node.js\nimport { createHmac, timingSafeEqual } from 'node:crypto';\n\nexport function verify(secret, header, rawBody, tolerance = 300) {\n  const parts = header.split(',').map((p) => p.trim().split('='));\n  const t = Number(parts.find(([k]) => k === 't')?.[1]);\n  if (!Number.isFinite(t) || Math.abs(Date.now() / 1000 - t) > tolerance) return false;\n  const expected = Buffer.from(createHmac('sha256', secret).update(\`\${t}.\`).update(rawBody).digest('hex'), 'utf8');\n  return parts.filter(([k]) => k === 'v1').some(([, v]) => {\n    const given = Buffer.from(v ?? '', 'utf8');\n    return given.length === expected.length && timingSafeEqual(given, expected);\n  });\n}` },
      { t: 'pre', code: `# Python\nimport hashlib, hmac, time\n\ndef verify(secret: str, header: str, raw_body: bytes, tolerance: int = 300) -> bool:\n    parts = [p.strip().split("=", 1) for p in header.split(",") if "=" in p]\n    t = int(next((v for k, v in parts if k == "t"), "0"))\n    if abs(time.time() - t) > tolerance:\n        return False\n    expected = hmac.new(secret.encode(), f"{t}.".encode() + raw_body, hashlib.sha256).hexdigest()\n    return any(hmac.compare_digest(expected, v) for k, v in parts if k == "v1")` },
      p('Test vector: with secret `key`, timestamp `1`, and body `{}`, the signature is `1ba6b8171186efc613e8bcc0cbdab2748f24984d7c5a84faa2637afa0e40d224`.'),
      note('Keep the secret on your server. If it leaks, make a new secret under Channel settings on the Channel dashboard ([rotateWebhookSecret](#gql-mutation-rotateWebhookSecret)); the previous secret stops signing after 24 hours.'),
    ],
  },
  {
    id: 'errors',
    title: 'Errors and caching',
    search: 'error codes etag 304 cache if-none-match',
    blocks: [
      p('REST errors return `{ "error": "not_found", "message": "No emote with that ID." }`. Match on `error` (a stable code); `message` is human-readable and may change. GraphQL errors carry the same codes in `extensions.code`, and a response can contain both `data` and `errors`.'),
      p('See [Error codes](#error-codes) for the full list of codes.'),
      p('Public read endpoints return an `ETag`. Pass it back in `If-None-Match` to get an empty `304` response when nothing has changed.'),
      { t: 'pre', code: `curl -s -i '${baseUrl}/v1/sets/${EX.setId}' \\\n  -H 'if-none-match: "3f9a1c"'\n\nHTTP/2 304\netag: "3f9a1c"` },
      p('GraphQL queries are limited to depth 12 (24 for a query that only reads the schema, so the full introspection query tools send fits), complexity 1.000, and 50 top-level fields (aliases count); every 10 after the first count as one more request. Search fields cost 50 and single lookups like `emote` or `channel` cost 10, so batch lookups in a list query rather than repeating aliases.'),
      p('A query text is at most 32 KB (`too_large`), nests at most 64 brackets deep, uses names of at most 100 characters, and gives a field at most 50 arguments; send long lists as variables. Whole sets with more than 8.000 emotes together, or one with more than 10.000, are refused (`too_many`), and an answer is cut at 600.000 fields and values, about 2.500 emotes of a set with everything about them: the rest is `null` and `errors` says `too_many_fields`. So ask for sets without `emotes` and read those of one set at a time ([paginated set emotes](#rest-get_set_emotes)). An answer counts as one more request against your [rate limit](#rate-limits) for each 100.000 fields it comes to, and can come with `busy` while many large ones are being built: wait a few seconds and ask again.'),
    ],
  },
  {
    id: 'rate-limits',
    title: 'Rate limits',
    search: 'limits 429 retry-after throttle',
    blocks: [
      p('Limits apply per IP, and on GraphQL also per account; requests using an [API key](#api-keys) use the key’s allowance instead. Exceeding a limit returns `429` with code `rate_limited` and a `Retry-After` header in seconds. Every `429` includes `Retry-After`, including event socket connection and open-socket limits.'),
      p('Public read endpoints and `POST /v1/gql` include `RateLimit-Limit`, `RateLimit-Remaining`, and `RateLimit-Reset` headers on every response (total allowance, requests remaining, and seconds until reset). Signed-in GraphQL requests count against the per-account allowance.'),
      table(
        ['Reads', '1.200 per minute per IP. Most responses are served from cache.'],
        ['GraphQL', '300 per minute per IP; 600 per minute per account, the website counted apart from the account’s apps and tokens. A large answer, or a query with many top-level fields, counts as several requests.'],
        ['Sign-in', '30 per minute per IP, including app sign-in and token refreshes.'],
        ['Uploads', '30 per hour per IP; 20 per hour per account.'],
        ['Reports', '10 per hour per account; 1 open report per emote.'],
        ['Event socket', '60 connections per minute per IP, 50 concurrent connections; 10 frames per second and 16 KB per frame from clients.'],
        ['GraphQL socket', '60 connections per minute per IP, 50 concurrent connections; 64 KB per message, `connection_init` within 10 s, 8 subscriptions per socket.'],
      ),
    ],
  },
  {
    id: 'upload-limits',
    title: 'Upload limits',
    search: 'limits upload size bytes side frames pixels duration name tags quota effective role badge paint emote',
    blocks: [
      p('All upload and field limits are published in one endpoint: the GraphQL `limits` query or `GET /v1/limits` over REST. For each kind (`emote`, `badge`, `paint`), it returns `maxBytes`, `maxSide`, `maxFrames`, `maxTotalPixels`, `maxDurationMs` (`null` means uncapped), minimum dimensions, maximum aspect ratio (`maxAspect`, width over height), `maxFps` (emotes only), and the maximum CDN height, along with name/tag length caps and per-IP rate limits. Query this endpoint rather than hardcoding limits: emote limits are fixed globally, while badge and paint limits reflect server configuration.'),
      p('When signed in, GraphQL `limits.account` returns your per-account limits (`uploads_per_hour`, `pending_emotes`, `set_capacity_max`, and others) with both `default` and `effective` values after role overrides. `uploadQuota` includes the global emote limits (`maxBytes`, `maxSide`, `maxFrames`, `maxFps`, `maxAspect`) alongside `pendingMax` and `uploadsPerHour`.'),
      p('Roles can override badge and paint file limits (`badge_max_side`, `badge_max_frames`, `paint_max_bytes`, `paint_max_side`, and `paint_max_frames`), listed in `limits.account` up to the operator’s ceiling (default: 4.096 px for badges, 16 MB and 6.144 px for paints). A badge file may be up to `limits.badge.maxBytes` (24 MB) for everyone. Emote limits can’t be overridden per role or by the operator. `setRoleLimits` returns `bad_limit` for `badge_max_bytes` and any `emote_max_*` key.'),
      p('Emote, badge and paint uploads take GIF, PNG, APNG, JPEG, WebP or AVIF files as they are, still or animated.'),
      note('Fixed emote limits: up to 1.000 × 1.000 px, 8 MB (8 × 1024 × 1024 bytes), 1.000 frames, 50 fps, and an aspect ratio between 1:8 and 4:1 (width up to 4 × height, height up to 8 × width). One run of an animation lasts at most 30 seconds, counted as shown; a longer file returns `413 too_large`, and emotes uploaded before this rule stay. Matching browser behavior, GIF frames with delays under 20 ms (0 or 10 ms) are normalized to 100 ms so they don’t exceed 50 fps. Aspect ratios outside 1:8 to 4:1 return `bad_dimensions`; emotes uploaded before the shape rule are grandfathered. The CDN serves emotes at up to 128 px tall, plus 256 px (`8x`) when the original is at least that tall.'),
      p('Both upload endpoints (`POST /v1/emotes` and `POST /v1/cosmetics/images`) return `202` with four common fields alongside the resource: `id`, `state`, `files`, and `limits_used`. `state` is the review state for emotes (starting at `pending`), or `processing` → `ready` for badge and paint images; `files` stays empty until processing finishes. `limits_used` reports the limits applied (`kind`, `max_bytes`, `max_side`, `max_frames`): fixed rules for emotes, or your effective role limits for badges and paints. Both endpoints share error codes (`bad_form`, `signed_out`, `forbidden`, `restricted`, `too_large`, `unsupported_format`, `invalid_image`, `rate_limited`, `unavailable`); emote uploads can also return `too_many_pending`, `blocked`, `duplicate_emote` (the same file or pixels as an emote someone else has), `looks_like_existing` (90% or more alike: nothing is stored; send the same form again with `upload_anyway=true` to go ahead, `matches` has up to 3 emotes), `bad_name`, or `bad_dimensions` (outside 1:8 to 4:1), and cosmetic images can return `bad_kind` or `bad_dimensions`.'),
      p('Badge and paint images also support direct uploads to storage, avoiding large payloads through the API. Call `POST /v1/cosmetics/images/uploads` with `{ kind, size, content_type }` to get a `201` response with `id`, `url`, `method` (`PUT`), `headers`, and `expires_at`. Upload the file via `PUT` to `url` with those exact headers (size and content type are signed into the URL) within 15 minutes, then call `POST /v1/cosmetics/images/uploads/{id}/finalize`, which validates the file and returns the same `202` response. The initial request checks permissions, your byte limit, content type, rate limit, and the 10-upload concurrency cap (`too_many_uploads`). Finalize can also return `upload_missing`, `size_mismatch`, `upload_expired` (after 1 hour), or `already_finalized`. If direct uploads aren’t configured on the server, the first call returns `501 direct_upload_off`; fall back to multipart form upload.'),
      { t: 'pre', code: `HTTP/2 202\n\n{ "id": "${EX.emoteId}", "state": "pending", "files": [],\n  "limits_used": { "kind": "emote", "max_bytes": 8388608, "max_side": 1000, "max_frames": 1000 },\n  "name": "OMEGALUL", … }` },
    ],
  },
  {
    id: 'role-colours',
    title: 'Role colors',
    search: 'role color colour hex ring avatar profile roleColor public',
    blocks: [
      p('Roles support an optional hex color in `Role.color` (`#rrggbb`, stored lowercase, e.g. `#3b82f6`, or `null`). Set it via the `color` input on `createRole` or `updateRole` (requires `roles.manage`). Passing an empty string to `updateRole` clears it; omitting it leaves it unchanged. Invalid formats return `bad_color`. Changes are recorded in the audit log.'),
      p('On public profiles, `roles` on [user](#user-graph) lists public roles with their `color`, highest priority first. `roleColor` is the ring color around the profile picture: the first public role that defines a `color`, or `null` for the neutral ring. It never derives from badges, paints, or hidden roles, so every viewer sees the same ring. Display a role’s color as a dot next to its name rather than as text color: the 3:1 contrast check on light and dark backgrounds is only an editor hint and isn’t enforced by the API.'),
    ],
  },
  {
    id: 'name-fonts',
    title: 'Show name fonts',
    search: 'name fonts username font subscriber woff2 fontId font_id chat client cosmetics',
    blocks: [
      p('Subscribers can show their username in a font from a short fixed list. [The cosmetics catalog](#rest-get_cosmetics) lists it as `fonts`: `id`, `name`, `url` (a WOFF2 file of 2 to 43 KB) and `license_url`. What a chatter shows is the `font_id` in [cosmetics by user](#rest-get_user_cosmetics) and in the `user.cosmetics_updated` event, `null` for none. A `font_id` you don’t find in the catalog counts as none.'),
      p('Load a font the first time someone in view shows it, and draw the name normally until it is there. The address of a file never changes its content, so cache it for good. The fonts hold `A-Z a-z 0-9 _` only: show a name with any other character in your own font as a whole. Give people a switch to turn name fonts off.'),
      p('The files are sized to match ordinary chat text: in every font the small letters are 0.54 of the font size tall, capitals and digits 0.70, tall letters like b and h 0.75, tails reach 0.22 below, all on the same baseline (Metal has small capitals for its lowercase). Use one font size for all of them and don’t scale any. The letters reach a little past the line, so give the name room to be drawn in, and a `line-height` of 0 so the chat line keeps its height. Paints work as on any name.'),
      { t: 'pre', code: `.name-font {\n  font-family: var(--name-font), sans-serif;\n  font-weight: 400;\n  font-synthesis: none;\n  letter-spacing: 0;\n  line-height: 0;\n  padding: 0 .34em;\n  margin: 0 -.34em;\n}` },
    ],
  },
  {
    id: 'user-by-connection',
    title: 'Find an account by platform ID',
    search: 'user by connection platform id twitch kick discord lookup account who profile cosmetics roles connections userByConnection',
    blocks: [
      p('Got a Twitch, Kick or Discord user ID and want the cyex.tv account behind it? [Get a user](#rest-get_user) (`GET /v1/users/{platform}/{id}`) answers with its profile, the badge and paint it shows, its public roles, its linked platforms and its set IDs. `platform` is `twitch`, `kick` or `discord`. It is a public read, cached for 15 seconds with an `ETag`.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/users/twitch/${EX.twitchId}'\n\n{ "account": { "id": "${EX.accountId}", "display_name": "${EX.login}", "avatar": "${EX.avatar}" },\n  "created_at": "2026-11-08T09:00:00.000Z",\n  "connections": [\n    { "platform": "twitch", "login": "${EX.login}", "display_name": "${EX.login}", "platform_user_id": "${EX.twitchId}" },\n    { "platform": "discord", "login": "lumen.fox", "display_name": "Lumen Fox", "platform_user_id": "80351110224678912" } ],\n  "roles": [ { "id": "${EX.roleId}", "name": "Supporter", "color": "#e8b24a" } ],\n  "badge_id": "${EX.otherId}", "paint_id": null,\n  "sets": { "twitch_set_id": "${EX.setId}", "kick_set_id": null, "personal_set_id": "99908371611660331" } }` },
      table(
        ['connections', 'Every linked platform, the one you asked first. `platform_user_id` is set for that one and for Discord (the profile shows it); another Twitch or Kick ID stays private.'],
        ['roles', 'Roles marked public, most senior first. Staff-only roles never show.'],
        ['badge_id, paint_id, font_id', 'What the account shows now, or `null`. Look them up in [the cosmetics catalog](#rest-get_cosmetics).'],
        ['sets', '`twitch_set_id` and `kick_set_id` (each channel’s active set) and `personal_set_id`, each `null` when there is none. Fetch a set with [Get a set](#rest-get_set).'],
      ),
      p('Up to 100 accounts at once with [Look up users](#rest-lookup_users): send `{ "users": [{ "platform": "twitch", "id": "..." }] }`. Answers keep your order and drop repeats; unknown and hidden ones are left out. Each ID counts as one read, and more than 100 returns `400 too_many`. In GraphQL, `userByConnection(platform:, id:)` returns the account as a `User`, with any of its fields (see [Users](#user-graph)).'),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/users/lookup' \\\n  -H 'content-type: application/json' \\\n  -d '{"users":[{"platform":"twitch","id":"${EX.twitchId}"},{"platform":"discord","id":"80351110224678912"}]}'` },
      note('A deleted or blocked account answers `404 not_found`, the same as an ID nobody has: the profile hides it too. A block that has ended no longer hides. A change to roles, blocks or the badge shows within 15 seconds.'),
    ],
  },
  {
    id: 'sub-age',
    title: 'Sub age',
    search: 'subscription subscriber sub age streak days since gift gifted gifter anonymous accounts',
    blocks: [
      p('Read how long an account has been subscribed to cyex.tv with [Get an account’s sub age](#rest-get_subscription_age) or the `subscription` field of GraphQL [user](#user-graph). Both are public reads; the REST answer is cached for a minute.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/accounts/${EX.accountId}/subscription'\n\n{ "subscribed": true, "since": "2026-10-04T18:22:41.000Z", "streak_days": 79, "total_days": 143,\n  "gift": { "anonymous": false,\n    "gifter": { "id": "${EX.editorId}", "display_name": "${EX.login}", "avatar": "${EX.avatar}" } } }` },
      table(
        ['subscribed', 'A subscription period runs now: paid, gifted, from a code or from staff.'],
        ['since', 'When the current unbroken run began, or `null`. Renewals and gifts that follow on without a gap continue a run; any gap starts a new one.'],
        ['streak_days', 'Whole days since `since` (24-hour days, UTC, rounded down), `0` when not subscribed.'],
        ['total_days', 'Whole days subscribed in total, every run and gifted time included. Refunded time doesn’t count.'],
        ['gift', '`null` unless the time running now was gifted. `anonymous: true` with no `gifter` when the buyer chose to stay anonymous, or their account is gone or blocked.'],
      ),
      note('A deleted or blocked account answers `404 not_found`, as its profile does. There are no tiers.'),
    ],
  },
  {
    id: 'paging',
    title: 'Pagination',
    search: 'paging pagination cursor after next page perpage link rel next bad_cursor',
    blocks: [
      p('Long lists support cursor-based pagination. Responses from `searchEmotes`, `searchAccounts`, `setEmotes`, `myEmotes`, `emotes` and `allEmotes` on `user`, and `reviewQueue` include a `next` cursor: pass it as `after` (with the same filters, sort order, and `perPage`) to fetch the next page. `next` is `null` on the last page. Cursors prevent duplicates and skipped items when rows change between requests, unlike numbered pages.'),
      { t: 'pre', code: `query {\n  searchEmotes(query: "pog", sort: NEW, perPage: 50, after: "eyJ2Ijox…") {\n    total\n    next\n    items { id name }\n  }\n}` },
      p('Cursors are opaque: don’t parse or construct them, and only keep them while paginating that list. Modified, invalid, or mismatched cursors (different query, filters, or sort order) return `bad_cursor`; restart from the first page. Page size limits still apply, and `page` is ignored when `after` is provided.'),
      p('`page` and `perPage` remain supported. Cursor pagination has no depth limit; numbered pagination stops at page 1.000.'),
      p('One rule sets the page size of every GraphQL and REST list: `perPage` (`per_page` in REST, `limit` for the activity feeds and the audit log) is 1 to 100, defaulting to 50. Larger values are cut to the maximum, and 0 becomes 1. Five lists use other ranges and keep them, so nothing you read changed; each field’s description gives its own numbers.'),
      table(
        ['All other lists', '`perPage` 1 to 100, default 50: `searchEmotes`, `myEmotes`, `emotes` and `allEmotes` on `user`, `reviewQueue`, `reportQueue`, `myOrders`, `orders`, `codeBatches`, `cosmeticEntitlements`, and `auditLog`.'],
        ['`searchAccounts`', '`perPage` 1 to 50, default 20.'],
        ['`setEmotes`, `GET /v1/sets/{id}/emotes`', '`perPage` 1 to 200, default 120 (sized for chat clients reading full sets).'],
        ['`activity` on `user`, `emoteActivity` and its `…Page` form, `emoteLifecycle`', '`limit` 1 to 100, default 30.'],
        ['`emoteChannels`, `emoteChannelUses`', '`limit` 1 to 50, default 8. `emoteChannelUses` with `perAccount: true` lists each person once and counts people.'],
        ['`listedSets` on `user`: `preview`', 'Up to 50 emotes per card, default 12.'],
      ),
      p('A very big set may not fit into one GraphQL answer (`too_many_fields`). Ask for it as `set(id, emotesUpTo: 2000)`: a set that uses more slots than that comes with `emotes` empty, and `slotsUsed` says how many it uses. Read its emotes in pages with [setEmotes](#gql-query-setEmotes). Over REST, [Get a set](#rest-get_set) still gives the whole set.'),
      p('Over REST, [paginated set emotes](#rest-get_set_emotes) also returns `next` along with a `Link` header pointing to the next page:'),
      { t: 'pre', code: `curl -s -i '${baseUrl}/v1/sets/${EX.setId}/emotes?per_page=120'\n\nHTTP/2 200\nlink: </v1/sets/${EX.setId}/emotes?per_page=120&after=eyJ2Ijox…>; rel="next"` },
    ],
  },
  {
    id: 'bulk-reads',
    title: 'Bulk reads',
    search: 'bulk batch many ids lookup emotes sets channels too_many cap',
    blocks: [
      p('Fetch multiple emotes, sets, or channels in a single request. In GraphQL, `emotes(ids:)` and `sets(ids:)` accept emote and set IDs, while `channels(platform:, ids:)` accepts broadcaster platform IDs. Over REST, [POST /v1/sets/lookup](#rest-lookup_sets) takes `{ "ids": [...] }` and [POST /v1/channels/lookup](#rest-lookup_channels) takes `{ "platform": "twitch", "ids": [...] }`, matching the personal-set lookup.'),
      { t: 'pre', code: `query {\n  sets(ids: ["${EX.setId}", "99908371611660331"]) { id version emotes { name emote { id } } }\n  channels(platform: TWITCH, ids: ["${EX.twitchId}"]) { login activeSetId }\n}` },
      p('Responses preserve request order and deduplicate items. Unknown or inaccessible items are omitted rather than returned as `null`, following the visibility rules of single-item reads (`emote`, `set`, `channel`). REST lookups run unauthenticated and answer what anyone may see, like other chat-client reads: emotes still waiting for review are among them (see [Emotes and files](#emotes-and-files)).'),
      p('Limits are 100 emotes, 100 channels, or 25 sets per request; exceeding them returns `400 too_many` with `details { limit, current }` (see [Limit errors](#limit-errors)). Sets have a lower cap because one set can hold thousands of emotes. In GraphQL, the sets in one answer that include their `emotes` also come to 8.000 emotes at most (`too_many`). A REST lookup counts as 1 request against your rate limit; in GraphQL, `sets` costs the equivalent of individual `set` lookups, while `emotes` and `channels` cost 1 lookup per 10 IDs.'),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/sets/lookup' \\\n  -H 'content-type: application/json' \\\n  -d '{"ids":["${EX.setId}"]}'` },
    ],
  },
  {
    id: 'delta-sync',
    title: 'Delta sync',
    search: 'delta sync since version changes setChanges resync full etag poll removedNames removed_names',
    blocks: [
      p('Every set has a `version` that increments whenever its visible contents change: an emote is added, removed, or renamed, the set is renamed, or a member emote updates (approved, taken down, or files ready). Store `version` alongside your cached set and request only subsequent changes via [GET /v1/sets/{id}?since=<version>](#rest-get_set) over REST or `setChanges(id:, since:)` in GraphQL.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/sets/${EX.setId}?since=41'\n\n{ "id": "${EX.setId}", "version": 44, "since": 41, "full": false, "set": null,\n  "name": "Main", "added": [ … ], "renamed": [ … ], "updated": [ … ],\n  "removed_ids": ["${EX.emoteId}"], "removed_names": ["catJAM"] }` },
      p('Upsert `added`, `renamed`, and `updated` (each entry is the full current set emote), drop the names listed in `removed_names` (`removedNames` in GraphQL), and store the new `version`. A set can hold one emote several times under different names (see [Sets and channels](#sets-and-channels)), so key your copy by the name in the set: `removed_names` lists every name no longer in the set, and `removed_ids` (`removedIds`) the emotes whose last name left it. Deltas are idempotent. If nothing changed, all arrays are empty and `version` matches what you sent.'),
      p('The change log retains 7 days and up to the last 1.000 versions of a set. If `since` is older than that, ahead of the current version, or too far behind, or an emote in the set went private before it was approved, the response sets `full: true` and returns the entire set in `set` so you can replace your local copy. `ETag` and `If-None-Match` work on both delta and full responses. Deltas don’t track an emote’s `channel_count`, owner name, or tags; fetch the full set periodically if you display those.'),
      note('Prefer live events (`set.emote_added`, etc.) for real-time updates. Use deltas to catch up after reconnecting or when a set’s `ETag` changes without fetching the full set.'),
    ],
  },
  {
    id: 'persisted-queries',
    title: 'Persisted queries',
    search: 'persisted queries apq automatic get cache cdn sha256 hash persistedquerynotfound post_required',
    blocks: [
      p('GraphQL queries support `GET` so browsers and the CDN can cache responses. Pass `query`, `variables`, and `operationName` (the last two as JSON) in the query string, or send only the hash as an automatic persisted query: `extensions={"persistedQuery":{"version":1,"sha256Hash":"<sha-256 of the query text, lowercase hex>"}}`.'),
      p('An unknown hash returns `PersistedQueryNotFound` (code `persisted_query_not_found`): retry once with the full `query` text to register it, then send the hash alone on future requests. A hash that doesn’t match the query text returns `persisted_query_mismatch`. Apollo Client’s persisted-queries link handles this automatically. Persisted queries also work over `POST`.'),
      { t: 'pre', code: `curl -s -G '${baseUrl}/v1/gql' \\\n  --data-urlencode 'query={ globalSet { id version } }' \\\n  --data-urlencode 'extensions={"persistedQuery":{"version":1,"sha256Hash":"…"}}'` },
      p('Only queries are allowed over `GET`. Mutations and subscriptions return `405 post_required` (`Allow: POST`). `GET` never reads the session cookie to prevent cross-site leaks; pass a Bearer token for authenticated queries.'),
      p('Unauthenticated error-free responses include `Cache-Control: public, max-age=30` and an `ETag` (supporting `If-None-Match` / `304`). Authenticated responses return `private, no-cache`, error responses return `no-store`, and all responses include `Vary: Authorization`. `GET` requests count against the same GraphQL rate limit as `POST`.'),
    ],
  },
  {
    id: 'limit-errors',
    title: 'Limit errors',
    search: 'limit errors 409 413 422 details current set_full too_many_pending limit_reached too_many status',
    blocks: [
      p('When a request is rejected for exceeding a limit, the response includes the exact numbers so you can display them. Over REST, the error body includes `details.limit` (allowed maximum) and `details.current` (current usage or count sent); in GraphQL, they appear in `extensions.limit` and `extensions.current`. These fields are only included on the limit errors below.'),
      { t: 'pre', code: `HTTP/2 409\n\n{ "error": "too_many_pending",\n  "message": "You have 20 emotes waiting for review. Upload more once some are reviewed.",\n  "details": { "limit": 20, "current": 20 } }` },
      p('Limit errors follow a consistent HTTP status pattern: reaching a capacity limit on an account or set returns `409` (valid request, resource full); exceeding a per-request item cap returns `400`; exceeding a file byte cap returns `413`. For `409` errors, `current` equals `limit`; for request caps, `current` is the count sent; for byte-limit `too_large` errors, `current` is the file size. Dimension and frame-count limits report their numbers in `message` instead.'),
      table(
        ['`set_full`, `too_many_pending`, `too_many_editors`, `too_many_uploads`, `limit_reached`', '`409`: the set, review queue, editors, open direct uploads, or a list is full.'],
        ['`capacity_over_limit`', '`400`: requested set capacity exceeds what the owner’s roles allow (kept as `400` for backward compatibility).'],
        ['`too_many`, `bad_batch`, `too_many_tags`, `too_many_reasons`, `too_many_sets`', '`400`: more items in one request than allowed.'],
        ['`too_large`', '`413`: file exceeds its byte, dimension, or frame limit.'],
        ['`too_many_topics`, `too_many_subscriptions`, `too_many_fields`', 'GraphQL only (HTTP `200` with code in `extensions.code`): topics, subscriptions, or the fields of a query or its answer exceed the limit.'],
        ['`rate_limited`', '`429` with `Retry-After`; see [Rate limits](#rate-limits). No `details`.'],
      ),
    ],
  },
  {
    id: 'error-codes',
    title: 'Error codes',
    search: 'error codes list table meaning when rate_limited not_found forbidden bad_name',
    blocks: [
      p('Every REST `error` field and GraphQL `extensions.code` uses one of the codes below. Codes are stable: they’re never renamed or repurposed, though new codes may be added, so fall back to the HTTP status for unrecognized codes. The same list is published as the `ErrorCode` schema in [openapi.json](' + SPEC + '/openapi/openapi.json).'),
      { t: 'codes', rows: errorCodes },
    ],
  },
  {
    id: 'versioning',
    title: 'Versioning and deprecations',
    search: 'version versioning meta build deprecation deprecated sunset header x-cyex-api-version ulid',
    blocks: [
      p('All endpoints live under `/v1`, where changes are strictly additive. Every response includes `X-Cyex-Api-Version` with the API’s semver version. [GET /v1/meta](#rest-get_meta) (GraphQL: `meta`) returns the same version along with the build hash, limits endpoints, and all active deprecations.'),
      { t: 'pre', code: `curl -s '${baseUrl}/v1/meta'\n\n{ "api_version": "0.1.0", "build": "3ffc9b5d1e20",\n  "limits": { "rest": "/v1/limits", "graphql_field": "limits" },\n  "deprecations": [ { "id": "ulid_id_input", "since": "2026-11-26", "sunset": "2027-06-01", … } ] }` },
      p('Each deprecation lists its `id`, description (`what`), start date (`since`), removal date (`sunset`), and migration path (`replacement`). Nothing is removed before its sunset date, and sunsets are announced in the changelog first.'),
      p('Requests using deprecated inputs are flagged in responses: REST responses include `Deprecation: true`, `Sunset: <HTTP date>`, and `Link: </v1/meta>; rel="deprecation"` (RFC 8594), and GraphQL responses include `extensions.deprecations` with the triggered deprecation IDs. Log these signals to migrate before sunset.'),
      table(
        ['ulid_id_input', 'Passing an account, emote, or set ID as a ULID. Sunset 2027/06/01. Send the Snowflake returned by the API instead (see [IDs](#ids)).'],
        ['file_scale_non_emote', 'The `scale` field on badge and paint files (which uses 1, 2, and 4 for chat sizes, but arbitrary values 7, 14, 28, and 8 for larger assets). Read `width` instead. Emote files keep `scale` (1 to 4, and 8 for the 256 px file) and aren’t affected. Sunset 2027/11/26.'],
      ),
    ],
  },
  {
    id: 'emotes-and-files',
    title: 'Emotes and files',
    search: 'emote object cdn files webp avif static picture image host',
    blocks: [
      p('An emote has an `id` (store this as a string since names can change; see [IDs](#ids)), a `name`, `flags` (`zero_width`, `private`, `wide`; `nsfw` is retired and always `false` as NSFW emotes aren’t allowed), and a `host` with a `files` array. Public reads also return emotes nobody has reviewed yet: their `state` is `pending`, and only a private one stays hidden from everyone but its owner, their editors and reviewers. To show reviewed emotes only, keep those whose `state` is `approved`. Every emote also carries two `approvals`, `public_listing` and `personal_use` (see [Approvals and transfers](#approvals)).'),
      p('Each file entry includes its full `url` (`<host>/<name>`) and media type `mime` (`image/webp` or `image/avif`), so clients can use `url` directly without joining `host` and `name` (both remain present). Example URL:'),
      { t: 'pre', code: `${EX.host}/2x.webp` },
      fmt(
        ['1x.webp … 4x.webp', 'Scales 1 to 4. Pick by line height × device pixel ratio.'],
        ['8x.webp', '256 px tall, for large previews. Only listed in `files` when the original is at least 256 px tall. An animated one over 2 MB has only `8x_static.webp`.'],
        ['1x.avif … 4x.avif', 'Static emotes also come in AVIF. Animated emotes include animated AVIF (`is_static: false`) at sizes where it’s no larger than the animated WebP; inspect `files` rather than assuming every size has an AVIF variant.'],
        ['1x_static.webp', 'First frame of animated emotes, for reduced motion or paused chat.'],
      ),
      p('Because `host` is content-addressed by hash, files never change once published. The CDN serves them with `Cache-Control: public, max-age=31536000, immutable` so you can cache them indefinitely. API metadata endpoints (sets, channels, emotes) change over time and return an `ETag` with route-specific `max-age`; see [Caching](#caching).'),
      p('On-demand resizing (when enabled): append `?w=` (allowed values: 16, 18, 20, 24, 28, 32, 36, 40, 48, 56, 64, 72, 80, 96, 112, 128, 144, 160, 192, 224, 256, 320, 384, 448, 512, 640, 768, or 1024) and optionally `?format=` (`webp`, `avif`, or `auto` to negotiate AVIF via `Accept`) to any emote, badge, or paint file URL, such as `<url>?w=48&format=auto`. Results are never upscaled, preserve animation, and are cached immutably. Unsupported widths, parameters, or paths return `400`. This feature isn’t enabled yet: until it is, a file URL with any query returns `404`, so use the fixed variants (`1x` to `4x`, `128`, `original`), which stay as they are.'),
      note('A zero-width emote overlays the preceding emote instead of appearing beside it.'),
    ],
  },
  {
    id: 'caching',
    title: 'Caching',
    search: 'cache caching max-age etag if-none-match stale-while-revalidate stale-if-error vary cache-control private',
    blocks: [
      p('Every public read endpoint returns an `ETag`; send `If-None-Match` to get a lightweight `304` when nothing has changed. `Cache-Control` varies by route based on how often the data updates. `stale-while-revalidate` lets caches serve a stale copy while refreshing in the background, and `stale-if-error` allows serving stale data during upstream errors.'),
      table(
        ['[Get a channel](#rest-get_channel)', '`max-age=10`, `stale-while-revalidate=30`, `stale-if-error=300`. Short TTL because a channel’s active set can change at any time.'],
        ['[Get a set](#rest-get_set), [a set’s emotes](#rest-get_set_emotes)', '`max-age=30`, `stale-while-revalidate=60`, `stale-if-error=600`.'],
        ['[The global set](#rest-get_global_set)', '`max-age=300`, `stale-while-revalidate=600`, `stale-if-error=86400`. Changes rarely.'],
        ['[Get an emote](#rest-get_emote)', '`max-age=30`, `stale-while-revalidate=60`, `stale-if-error=86400`.'],
        ['[Limits](#rest-get_limits)', '`max-age=300`, `stale-while-revalidate=600`, `stale-if-error=86400`. Static configuration.'],
        ['[The cosmetics catalog](#rest-get_cosmetics)', '`max-age=60`, `stale-while-revalidate=120`, `stale-if-error=3600`.'],
        ['[Chatters’ cosmetics](#rest-get_user_cosmetics)', '`max-age=30`, `stale-while-revalidate=60`, `stale-if-error=600`.'],
        ['[Deck badges](#rest-get_deck_badges), [who shows them](#rest-get_user_deck_badges)', '`max-age=60`, `stale-while-revalidate=300`, `stale-if-error=86400`. Read from cyex deck every 5 minutes.'],
      ),
      p('These responses are `public` with `Vary: Accept-Encoding` because they’re identical for all callers. The exception is an account’s [sub age](#rest-get_subscription_age), where the account itself and billing staff can see more: it varies by `Cookie` and `Authorization`, and signed-in responses are `private`.'),
      note('Live changes arrive over [the event socket](#ws-events) faster than any `max-age`; prefer it over polling when possible.'),
    ],
  },
  {
    id: 'approvals',
    title: 'Approvals and transfers',
    search: 'approvals public listing personal use review unlisted pending approved denied transfer ownership reviewApprovals PERSONAL_USE emotes.review_personal emotes.transfer',
    blocks: [
      p('Every emote has two independent moderator approvals: `approvals.public_listing` (whether it appears in search and browse) and `approvals.personal_use` (whether it can be added to personal sets for use across channels). Each is `pending`, `approved`, or `denied` over REST and `PENDING`, `APPROVED`, or `DENIED` in GraphQL (`Emote.approvals { publicListing personalUse }`). Both fields are visible to anyone who can view the emote.'),
      fmt(
        ['Uploads', 'Every upload starts `unlisted` with both approvals `pending` and enters review. Uploaders can only toggle zero-width and private; passing `visibility=unlisted` without `emotes.flags` or `emotes.edit_any` returns `400 bad_visibility`. `public` means “not private” and becomes listed once `public_listing` is approved.'],
        ['Listing', 'An emote whose `public_listing` is `pending` or `denied` is unlisted: anyone can open it by its link or from its uploader’s profile and add it to channel sets. Search and browse return listed emotes only; `searchEmotes` with `owner` returns that person’s unlisted emotes too. Private emotes stay hidden until reviewed. `rejectEmote` denies the public listing and keeps the emote usable; only an emote that staff delete or take down is gone.'],
        ['Personal use', 'Personal sets only accept emotes with `personal_use` set to `approved`; anything else returns `409 personal_use_not_approved`. Emotes already in a personal set remain there. Pass `PERSONAL_USE` in `searchEmotes` `flags` to filter for them.'],
      ),
      p('Reviewers who hold `emotes.delete_any` too can delete uploads that break the rules with [reviewEmotes](#gql-mutation-reviewEmotes) and the verdict `DELETE`. Staff review approvals with [reviewApprovals](#gql-mutation-reviewApprovals) (up to 100 emotes per call): set `publicListing` and `personalUse` each to `APPROVE` or `DENY`, or leave one out; a denial can carry a `reason`, which the owner sees; and use `onlyPending` (default `true`) to skip fields that are already decided. Listing needs `emotes.review`; personal use needs `emotes.review_personal`. [reviewQueue](#gql-query-reviewQueue) has a `PERSONAL` tab for approved emotes whose personal use is pending, along with `counts.personal` and `filter.personalUse`.'),
      p('The owner is notified of every change: `emote.approved` for the initial listing verdict and `emote.approvals_changed` for subsequent changes, both carrying `public_listing`, `personal_use`, and `reason` in the payload.'),
      p('Ownership transfers: only staff with `emotes.transfer` can transfer an emote directly using [transferEmote](#gql-mutation-transferEmote). All other callers, including the owner, receive `403 transfer_staff_only`. Both owners receive an `emote.transferred` notification (`role` is `from` or `to`, with `actor_name` identifying the staff member). The transfer-request flow is retired: `acceptEmoteTransfer`, `declineEmoteTransfer`, and `cancelEmoteTransfer` return `410 transfer_requests_retired`, and `emoteTransferRequests` is always empty. Until sunset, `GET /v1/meta` lists this deprecation as `emote_transfer_requests`.'),
    ],
  },
  {
    id: 'merging-emotes',
    title: 'Merging emotes',
    search: 'merge merged mergedInto mergeEmote emoteMergePreview emotes.merge redirect 301 duplicate retired alias cache removedIds emote.merged',
    blocks: [
      p('Staff with `emotes.merge` can merge a duplicate emote into its canonical target. Inspect the impact first with [emoteMergePreview](#gql-query-emoteMergePreview) (read-only), then execute with [mergeEmote](#gql-mutation-mergeEmote). All set entries for the source emote across channel, personal, and other sets move to the target while keeping their aliases. Sets that already contain the target keep the target’s entry, and `collapsed` lists those sets with both aliases. When the target isn’t approved for personal use, the entries in personal and event sets are removed instead: `dropped` counts them. The target’s name, tags, and files remain unchanged. Merges can’t be undone.'),
      fmt(
        ['Errors', '`merge_into_self` (400), `merge_target_unavailable` (409: target is deleted, pending, rejected, or taken down), `already_merged` (409), `not_found`, and `forbidden` (missing permission). If the target was itself merged, the chain is followed to the final emote and indicated by `followed` in the preview.'],
        ['Notifications', 'Both owners receive `emote.merged` (`role` is `source`, `target`, or `both`). The audit log records `emote.merged` on both emotes.'],
      ),
      p('Client handling: the old ID continues to resolve. `emote(id)` and `emotes(ids)` return the final target’s data with `id` set to the requested ID and `mergedInto` set to the target’s ID; `GET /v1/emotes/{id}` returns `301` to `/v1/emotes/{target}`, so follow redirects. When `mergedInto` is present, replace the old ID in your caches and stored lists.'),
      p('In [delta sync](#delta-sync), every affected set lists the old emote in `removed_ids` and the target in `added` within the same delta. The old emote is also removed from search and browse immediately.'),
    ],
  },
  {
    id: 'sets-and-channels',
    title: 'Sets and channels',
    search: 'set channel personal global active capacity alias slot replaceEmoteId keepAs slot_changed name_taken already_in_set member_ambiguous name rules script bad_name name_script_off',
    blocks: [
      p(`A channel is identified by its platform and broadcaster user ID: Twitch’s user \`id\` (for example \`${EX.twitchId}\`) or Kick’s \`broadcaster_user_id\`. Store the ID, as logins can change.`),
      p('Each channel points to one active set. A set holds up to `capacity` slots: an emote under a name (its alias), which can differ from the emote’s original name. The same emote can be in a set several times under different names, and each one takes a slot. A slot is known by its set and its name.'),
      p('[addSetEmote](#gql-mutation-addSetEmote) uses the emote’s name unless you supply `input.name`. A different emote using that name returns `name_taken`. The same emote under that name returns `already_in_set`.'),
      p('To replace a different emote, send `input.name` and `input.replaceEmoteId`. Include `input.keepAs` to keep the existing emote under a new name. If you get `slot_changed`, reload the set and confirm the choice again.'),
      p('For [updateSetEmote](#gql-mutation-updateSetEmote) and [removeSetEmote](#gql-mutation-removeSetEmote), send the current `name` when known. Omitting it for an emote with multiple names returns `member_ambiguous`.'),
      p('Emote names (uploads, renames, aliases, and imports) are 1 to 100 characters: letters of any script, digits of any script, and `_ - . : ; ! ? \' ( ) < > = + * & # ^ ~`. A combining mark has to follow a letter. Spaces, emoji, and other symbols return `bad_name`. Single scripts can be switched off for new names for a while (`name_script_off`); [nameRules](#gql-query-nameRules) lists which scripts are on. Names already given stay as they are.'),
      fmt(
        ['CHANNEL', 'A channel’s emotes. Channels can maintain multiple sets and switch which one is active.'],
        ['GLOBAL', 'The cyex.tv global set, available in every channel.'],
        ['PERSONAL', 'Every account has one, created at sign-up. Staff can add more for an account (`isExtra`). It holds emotes the owner can use in any channel that allows personal emotes. Default capacity is 3 slots, or 10 with a subscriber role; `capacity` is the number it has now and `capacityOverride` is set when staff chose it by hand. After losing a role a set may hold more than `capacity`: it keeps them and takes no new one until it is under. Only emotes with `personal_use` set to `approved` can be added; others return `409 personal_use_not_approved`.'],
      ),
      p('A chat message can draw from the channel’s active set, the global set, and the sender’s personal set when the channel has `allow_personal_emotes` enabled. Fetch personal sets for up to 100 chatters at once with [Look up personal sets](#rest-lookup_personal_sets). `event_holders` and `event_sets` in the answer carry a chatter’s further sets: extra personal sets first, then event sets.'),
    ],
  },
  {
    id: 'emote-modifiers',
    title: 'Emote modifiers for chat clients',
    search: 'emote modifiers plus KEKW+w wide flip spin rainbow over chat client mobile app parse',
    blocks: [
      p('Chat can change how an emote is drawn by adding short codes after its name: `KEKW+w` is KEKW twice as wide. This section is the whole spec; a chat client can implement it from here alone. Modifiers are a client-side effect: the API only serves the table and each channel’s setting.'),
      p('Syntax. An emote name, then one to three codes, each a `+` and the code, with no spaces: `KEKW+w`, `catJAM+f+rb`. Codes are lowercase and case-sensitive.'),
      p('Parsing, per word of the message (words are split on whitespace):'),
      ol(
        'A word that is already an emote name on its own is that emote, not a modified one. Check for a whole-word match first.',
        'Otherwise the word must contain a `+`. Split at the first one: the part before is the base name, the rest is split on every `+` into codes.',
        'The base must be an emote your client shows in that chat. Any provider counts: cyex.tv, 7TV, BTTV, FFZ or the platform’s own. If it is not an emote, the word stays plain text.',
        'Every code must be one of the ten below. An unknown code, a wrong-case code (`+W`) or an empty part (`+w`, `KEKW+`, `a++w`) makes the whole word plain text.',
        'A repeated code counts once: `KEKW+w+w` is `KEKW+w`. After removing repeats, more than 3 codes make the word plain text (`KEKW+w+f+g+s`).',
        'A message shows at most 8 modified emotes. Past the eighth, the word still shows as the base emote, without its modifiers.',
      ),
      p('The ten codes:'),
      table(
        ['w · Wide', 'The emote’s box takes twice the width in the line. The image is stretched to fill it.'],
        ['t · Tall', 'The box is 1.6 times the line’s emote height and the line grows with it, so nothing overlaps the line above.'],
        ['f · Flip', 'Mirrored left to right inside its box.'],
        ['fv · Flip vertically', 'Mirrored top to bottom. With `f`, the image is turned 180 degrees.'],
        ['sm · Small', 'The box is 0.6 times the normal width and height.'],
        ['g · Ghost', 'Opacity 0.5.'],
        ['o · Over', 'Drawn on top of the emote just before it (see below). Takes no width of its own.'],
        ['s · Spin', 'Moving. Turns round 360 degrees every 2 seconds, linear, forever.'],
        ['sh · Shake', 'Moving. A 0.5 second loop of 1px jitters, in steps: right; left and down; right and up; left; down. Repeats forever.'],
        ['rb · Rainbow', 'Moving. Cycles the hue through 360 degrees every 3 seconds, linear, forever.'],
      ),
      p('Effects combine. The size codes multiply (`w+sm` is 1.2 times as wide and 0.6 times as tall), flips, spin and shake apply together, and moving codes can run side by side. Size changes the emote’s box, so the line makes room; flips, spin and shake only move the picture inside its box. A picture that spins is not widened, as it would sweep over the lines around it: `KEKW+w+s` spins at its own width and is wide only where nothing moves. A wide picture that spins makes its line taller, by half of what it is wider than tall above and below.'),
      p('Over. `o` stacks an emote on the one before it. It works only when the previous word of the message is an emote (plain or modified); the space between the two is dropped. The overlay is centred on that emote, aligned to its bottom edge, and adds no width to the line unless it is widened itself (`Hat+o+w`). Several `o` emotes in a row all stack on the same base. The overlay keeps its other codes (`Hat+o+sm`), except `w` or `t` when its base has the same, and `s` on a base that is wide or tall. With no emote right before it, `o` does nothing and the word shows as a plain emote.'),
      p('Channel setting. Each channel picks which modifiers its chat shows. In GraphQL it is `Channel.modifiers`: `ALL` (default), `STILL` or `OFF`. In REST it is `"modifiers": "all" | "still" | "off"` on [Get a channel](#rest-get_channel) (`GET /v1/channels/{platform}/{id}`) and on every channel in [Look up channels](#rest-lookup_channels) (`POST /v1/channels/lookup`). Read it with the channel you already load.'),
      table(
        ['all', 'Every modifier.'],
        ['still', 'Only the ones that do not move. A moving code is dropped and the rest still apply: with `still`, `KEKW+w+s` shows as `KEKW+w`, and `KEKW+s` as plain KEKW.'],
        ['off', 'None. `KEKW+w` is plain text, as if the feature did not exist.'],
      ),
      p('The table. Clients can read the ten codes from the API instead of only hard-coding them, which keeps them current when codes are added. [emoteModifiers](#gql-query-emoteModifiers) returns each `code`, its `name` and whether it is `moving`. Ship the table above as a fallback. A code you do not know how to draw counts as unknown, so the word stays plain text.'),
      { t: 'pre', code: `query { emoteModifiers { code name moving } }\n\n{ "data": { "emoteModifiers": [\n  { "code": "w", "name": "Wide", "moving": false },\n  { "code": "t", "name": "Tall", "moving": false },\n  …\n  { "code": "rb", "name": "Rainbow", "moving": true } ] } }` },
      p('Reduced motion. When the person’s system asks for reduced motion, drop every moving code (`s`, `sh`, `rb`) exactly as `still` does. The other codes still apply.'),
      p('Nice to have. After `Name+` in the message box, suggest the codes with their names. Add a line such as “Wide, Flip” to the emote’s normal tooltip.'),
      p('Test cases, with `KEKW`, `catJAM` and `Hat` known as emotes and `notAnEmote` not:'),
      table(
        ['KEKW+w', 'KEKW, wide.'],
        ['catJAM+f+rb', 'catJAM, flipped, rainbow.'],
        ['KEKW+w+w', 'Same as `KEKW+w`.'],
        ['KEKW+w+f+g', 'Three codes: applies.'],
        ['KEKW+w+f+g+s', 'Four codes: plain text.'],
        ['KEKW+W', 'Wrong case: plain text.'],
        ['KEKW+x', 'Unknown code: plain text.'],
        ['KEKW+', 'Empty code: plain text.'],
        ['+w', 'Empty base: plain text.'],
        ['notAnEmote+w', 'Base is not an emote: plain text.'],
        ['KEKW Hat+o', 'Hat sits on KEKW.'],
        ['hello Hat+o', 'Nothing to sit on: Hat shows as a plain emote.'],
        ['KEKW+s, channel `still`', 'Plain KEKW.'],
        ['KEKW+w, channel `off`', 'Plain text.'],
      ),
    ],
  },
  {
    id: 'live-events',
    title: 'Live events',
    search: 'websocket socket realtime subscribe topics',
    blocks: [
      p('One WebSocket handles every channel you display, eliminating polling. Subscribe to topics to receive changes in real time.'),
      fmt(
        [`channel:twitch:${EX.twitchId}`, 'The channel’s active set or an emote in it changed.'],
        [`set:${EX.setId}`, 'An emote was added to, removed from, or renamed in this set.'],
        [`user:twitch:${EX.twitchId}`, 'This user’s personal set changed.'],
      ),
      p('After reconnecting, resume with your session ID and the last event ID you received to replay missed events from the last 24 hours. An `ack` names the topics that weren’t taken: `busy` ones can be asked for again later. See [Event socket](#ws-events) for frames, limits, and a sample client; GraphQL clients can use [the events subscription](#gql-subscription-events).'),
    ],
  },
  {
    id: 'graphql',
    title: 'GraphQL',
    search: 'graphql gql graphiql introspection query mutation',
    blocks: [
      p(`Send queries and mutations via \`POST ${baseUrl}/v1/gql\` with a JSON body containing \`query\` and \`variables\`. Open the same URL in a browser for GraphiQL. Introspection is enabled, so Postman, Insomnia, Altair and codegen tools can load the schema straight from the endpoint; the same schema is also published as [schema.graphql](${SPEC}/schema/schema.graphql).`),
      p('Use REST for repeated chat-client reads (which support caching and `304` responses), and GraphQL for search, accounts, sets, and authenticated actions. Operations requiring a session or permission return `signed_out` or `forbidden` otherwise and are labeled below.'),
      p(`Subscriptions use \`graphql-transport-ws\` at \`${ws}/v1/gql/ws\`.`),
    ],
  },
  {
    id: 'user-graph',
    title: 'Users: user, userByConnection and me',
    search: 'user users userByConnection me graph account profile fields connections roles badge paint subscription activity listedSets eventSets cosmetics 7tv one query',
    blocks: [
      p('Everything about an account hangs off one `User` object. Get it one of three ways, then select the fields you want, in one request:'),
      table(
        ['user(id:)', 'By the account’s Snowflake ID (the old ULID works too). `null` when nobody has it, or the account is deleted or blocked.'],
        ['userByConnection(platform:, id:)', 'By a Twitch, Kick or Discord user ID, the same lookup as [Find an account by platform ID](#user-by-connection). `null` under the same rules.'],
        ['me { user }', 'You, signed in. Fields kept to the account itself answer for you.'],
      ),
      { t: 'pre', code: `curl -s -X POST '${baseUrl}/v1/gql' \\\n  -H 'content-type: application/json' \\\n  -d '{"query":"{ user(id: \\"${EX.accountId}\\") { createdAt displayName roles { name color } badge { name } subscription { subscribed streakDays totalDays } listedSets(preview: 3) { id name } } }"}'\n\n{ "data": { "user": {\n  "createdAt": "2026-11-08T09:00:00.000Z", "displayName": "${EX.login}",\n  "roles": [ { "name": "Supporter", "color": "#e8b24a" } ],\n  "badge": { "name": "Early fox" },\n  "subscription": { "subscribed": true, "streakDays": 79, "totalDays": 143 },\n  "listedSets": [ { "id": "${EX.setId}", "name": "Main" } ] } } }` },
      { t: 'pre', code: `query FromChat($id: String!) {\n  userByConnection(platform: TWITCH, id: $id) {\n    id displayName nameColor\n    connections { platform login platformUserId }\n    badge { id name } paint { id name }\n    sets { twitchSetId kickSetId personalSetId }\n  }\n}\n\n# variables: { "id": "${EX.twitchId}" }` },
      { t: 'pre', code: `{\n  me {\n    user {\n      displayName\n      cosmetics { badges { id name } paints { id name } }\n      activity(limit: 10) { entries { kind createdAt } next }\n      billing { state }\n    }\n  }\n}` },
      p('Who may read a field is what it was before as its own query: the profile, connections, roles, badge and paint, `subscription`, `activity`, `listedSets`, `eventSets`, `emotes`, `channels`, `karma` and `collection` are public; `cosmetics`, `editorGrants`, `allRoles`, `permissions`, `allEmotes`, `billing` and `uploadQuota` answer the account itself (and its editors or staff, as each says); `admin`, `status`, `staffNotes`, `sessions` and the other staff fields need their permission. A field you may not read is `null` with a `signed_out` or `forbidden` error at its path; the rest of the user still answers.'),
      p('Connections show the Discord user ID, and with `userByConnection` the ID you asked by; other Twitch and Kick IDs stay private. All IDs come back as Snowflakes.'),
      note('Heavy fields count toward the query cost like their old queries (`activity` and `listedSets` 100, `emotes` and `allEmotes` 50), so one user with every field fits, but aliasing many users with them is refused for complexity. The profile, connections, badge and paint of several users in one request are loaded together.'),
    ],
  },
];
