# 0083: Developer apps and device sign-in

- Status: accepted (pending the owner's review)
- Date: 2026/12/22
- Amends: 0021 (app sign-in: clients are no longer only in code), 0033 (the Developers settings gain apps)

## Context
ADR 0021 lets a desktop app sign in to cyex.tv with the authorization code flow, PKCE and a loopback redirect, and registers its one client, cyex deck, in code. Developers outside cyex.tv now want the same for their own tools (stream deck plugins, chat bots, overlays), and some of those run where a browser can't be opened or a loopback listener can't be run (a TV, a headless box, a plugin host). Chat bots with a website of their own (the owner's example on 2026/12/22: susgee.dev) want people to "connect cyex.tv" on that site, so the bot can run commands with each person's own token. ADR 0021 named the device authorization grant (RFC 8628) as the way to add that later. Registration has to be self-service: a code change per app doesn't scale and puts cyex.tv in the position of vouching for each one.

## Decision
**Developer apps.** Any signed-in account that is neither blocked nor pending deletion may register up to **5** apps in Settings → Account → Developers, beside the API keys (GraphQL `myApps`, `createApp`, `updateApp`, `deleteApp`; cyex.tv only, `website_only` with a token, audited as `account.app_created`, `account.app_updated`, `account.app_deleted`).
- `client_id` is `cyex_app_` and 20 random base32 characters (100 bits). Apps are public clients: no secret, as cyex deck.
- Fields: name (2 to 40 characters, trimmed, no control or hidden characters, the same `text::has_unsafe` check as other names people choose), description (optional, up to 200), homepage (optional, `https://` only, no user name or password), scopes (one or more of the scopes in `app::SCOPES`, today `sets.emotes` and `cosmetics.select`), device sign-in (on by default), loopback redirect path (optional; when set, the PKCE loopback flow is allowed with the same RFC 8252 rules as cyex deck, on that path only), https redirect URIs (optional, up to 5; see "Sign-in from a website"). At least one way to sign in must be on (`no_sign_in_method`). No custom-scheme redirects yet.
- A new name that reads as cyex's own (look-alike letters, spaces and signs folded) is refused with `bad_app_name`; an app that already has one keeps it (2026/12/25).
- Error codes: `too_many_apps` (409), `bad_app_name`, `bad_app_description`, `bad_homepage`, `bad_scopes`, `bad_redirect_path`, `bad_redirect_uris`, `no_sign_in_method`, `not_found`, `website_only`.
- Built-in clients stay in code (`CLIENTS`). `app::find_client` looks at the built-ins first, then `developer_apps`, and finds a registered app only while its owner is neither deleted nor blocked.
- The consent page and the new activate page name the app, say who made it ("by <owner display name>"), say that cyex.tv did not make it, and list its scopes. `mySessions` names an app session after the app (the built-in name in code, a registered app's name from its row).

**Sign-in from a website** (owner decision, 2026/12/22). A developer app may register up to 5 https redirect URIs, managed in the app editor next to the loopback path.
- Registered values: `https://` on a domain name only. IP-literal hosts, `localhost`, `*.localhost` and single-label hosts are refused (loopback keeps its own RFC 8252 rule). No user info, no fragment, up to 300 characters. A query is allowed and is part of the value. Stored as parsed (`app::https_redirect`), once each.
- Matching: at authorize, consent and token, the `redirect_uri` sent must be one of the registered values exactly, compared after parsing both. No wildcards, no prefix match: a trailing slash, another path or query, another host or a subdomain, `http`, or another port is a different redirect and is refused. As before, an unknown client or a redirect that fails answers 400 and is never redirected to.
- The flow is the authorization code with PKCE (S256 only), unchanged from ADR 0021; the code is bound to the redirect it was made for, and a different one at the token call (even another registered one) uses the code up. Apps stay public clients: no client secret for now (RFC 9700 asks for PKCE either way). Confidential clients, with a secret or a private key, can come later for servers that want them; they would add client authentication at the token endpoint, not replace PKCE.
- The consent page names the app, "by <owner>", "Not made by cyex.tv", the scopes, and where the browser goes back to ("You'll go back to susgee.dev", the redirect's host).
- Refresh tokens keep the 60-day rotating rule. A server holding tokens for many people must store the new refresh token on every refresh and drop the old one: presenting an old one signs that person's session out (reuse detection), which is how a leaked copy is noticed.
- Bots have two ways in: the bot's own cyex.tv account signs in once (a device code fits a headless bot) and streamers add that account as an editor with the Emotes permission; or each person connects their own account on the bot's site and the bot acts with that person's token, which can only do what that person can do, within the app's scopes.

**Ending sign-ins.**
- Deleting an app signs out every session it made, its refresh tokens with them, and drops its unused codes and device grants. `sessions.app_client_id` is plain text (built-ins have no row), so this is an `AFTER DELETE` trigger on `developer_apps`; every way an app goes runs it.
- Deleting the owner's account deletes its apps (`schedule_erase` and `erase_account`; `ON DELETE CASCADE` behind them), so the trigger ends their sign-ins.
- Blocking the owner (a staff block or a placed restriction) signs out every session of the owner's apps and drops their codes and grants; the apps stay. While the owner is blocked (a timed block too), `find_client` doesn't find the apps, so `Auth::caller` answers signed out for their tokens and new sign-ins and refreshes answer `invalid_client`. That is the second line behind the deletes.

**Scopes.** A session keeps what the person allowed in `sessions.app_scopes` when it was fewer than all of the app's scopes (a device flow's `scope`); `NULL` means all of them. What a session may do is worked out when the session is read: what was allowed, cut down to the app's scopes of now (`app::granted`, held on `Caller::app_scopes`). Taking a scope off an app takes it off its sessions at once. Adding one reaches only later sign-ins, since nobody allowed it on the older ones. App sessions still run only `APP_QUERIES` and never hold staff grants (ADR 0021, amendment of 2026/11/20).

**Device flow (RFC 8628).**
1. The app posts `client_id` and an optional `scope` (space-separated, a subset of the app's; all of them by default; `invalid_scope` otherwise) to `POST /v1/auth/app/device`, form-encoded. Clients with device sign-in off answer `unauthorized_client`. cyex deck has it off: it has its loopback listener.
2. The answer: `device_code` (256 random bits, stored as sha256), `user_code` (8 letters from `BCDFGHJKLMNPQRSTVWXZ`, shown `XXXX-XXXX`, stored as the sha256 of its normalised form: upper case, no dash), `verification_uri` (the site origin from the auth config plus `/activate`), `verification_uri_complete` (with `?code=`), `expires_in` 600, `interval` 5. A user code already in the table is drawn again.
3. The person opens `/activate`, signs in if needed (the usual site sign-in, coming back to the page), enters the code (any case, with or without the dash) and sees the app card. `GET /v1/auth/app/device/lookup?user_code=` and `POST /v1/auth/app/device/approve` (Allow or Deny) take the site cookie and the site's `Origin` only, never a Bearer token. The lookup requires `Origin` too, though it is a GET, so another site can't probe codes with someone's cookie.
4. The app polls `POST /v1/auth/app/token` with `grant_type=urn:ietf:params:oauth:grant-type:device_code`, `device_code` and `client_id`. Answers: `authorization_pending`; `slow_down` when it polls sooner than its interval, which adds 5 seconds to that device's interval (up to 60); `access_denied` once after a Deny; `expired_token` after the 10 minutes; `invalid_grant` for anything unknown or used. On approval it gets the same token answer as the code flow: an `app` session row with `app_client_id`, the 1 hour access token and the 60 day rotating refresh token with reuse detection, all unchanged from ADR 0021. The grant is single use; presented again after it gave a session, it signs that session out, as a replayed code does (RFC 6749 4.1.2).

**Brute force.** Every `/v1/auth/app/*` route, the device ones included, is under the sign-in limit (30 a minute per IP). Behind that, an account may enter 10 wrong user codes in 10 minutes (`app_device_code_misses`); then lookups and answers say `too_many_code_attempts` (429) until the misses age out. Unknown, expired, answered and used codes all give one plain message, `device_code_invalid` ("That code is expired or already used."), and all count as misses. With 20^8 (about 2^34.6) codes and at most a few thousand live at once, 10 guesses per account and 30 requests a minute per IP leave guessing a live code next to impossible.

**Clean-up.** There is no sweeper for codes: `create_code` clears codes that expired over a day ago. Device grants follow the same pattern: making one clears grants that expired over a day ago (until then a late poll still hears `expired_token`). Misses older than the window are cleared when the account's next one is counted.

## Alternatives
- **Client secrets for registered apps:** most of these apps run on someone else's machine, where a secret isn't secret. PKCE and the device code's single use do the job, as for cyex deck.
- **Wildcard or prefix-matched https redirects:** convenient for developers, but every open redirect or user-controlled path on the developer's site would then leak codes. Exact matching is what RFC 9700 asks for.
- **Custom-scheme redirects:** any app on the machine can claim a scheme; loopback, https and device codes cover the tools asked for so far.
- **Scopes copied onto each session at sign-in, never cut down:** simpler, but an app that drops a scope would keep it on every live session for up to 60 days.
- **Wrong-code limit in memory per instance:** cheaper, but each instance would count on its own; the table is small and only written on a miss.

## Consequences
- Anyone can build a tool that signs in to cyex.tv without asking the owner; the consent text says plainly that cyex.tv did not make it.
- The scope list is now a public contract for third-party apps: widening a scope or adding one changes what existing apps may ask for and needs a note here.
- Every app request reads the client (one indexed lookup for a registered app) and the session's stored scopes, so a deleted app or a blocked owner stops working on the next request.
- Migration `20270227000501_developer_apps_and_device_grants.sql` adds `developer_apps` (with `redirect_uris`), `app_device_grants`, `app_device_code_misses`, `sessions.app_scopes` and the trigger. It is additive.

## Amendment (2026/12/26): only what the page showed

The website sends the scopes it showed with Allow (`scopes` in the consent and device approve requests). The app gets those it still asks for and nothing its developer added in between. A sign-in request that is incomplete is answered with an error on cyex.tv and never redirects to the app's site. A registered app can pick cosmetics only for the person who signed in, not for accounts they edit.
