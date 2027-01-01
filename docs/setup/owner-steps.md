# Owner steps for Phase 0

These are the things only you can do: accounts, app registrations, DNS. The values are prepared below. Nothing here touches cyex.app or cyex-api.

## 1. GitHub CLI
```powershell
winget install GitHub.cli
```
Open a new terminal so `gh` is on the PATH, then log in:
```powershell
gh auth login
```
Choose GitHub.com, HTTPS, and log in with the browser. The account needs the right to create repos in the `cyex-tv` org. Check it with:
```powershell
gh auth status
```

## 2. Twitch app (new, not the cyex.app one)
At https://dev.twitch.tv/console/apps, choose "Register Your Application":
- Name: `cyex.tv`
- OAuth Redirect URLs (Twitch allows `http` only for `localhost`, so not `127.0.0.1`):
  - `https://api.cyex.tv/v1/auth/twitch/callback`
  - `http://localhost:8080/v1/auth/twitch/callback`

Local sign-in tests open the site through `localhost`, not `127.0.0.1`.
- Category: Website Integration
- Client type: **Confidential**

Then generate a client secret. Keep the client ID and secret in your password manager. They go into the server's `.env` later, never into the repo.

Scopes: none. We only need the user's identity.

## 3. Kick app
Kick requires 2FA on your Kick account before you can create an app. Then go to kick.com → Account Settings → Developer → Create app:
- Name: `cyex.tv`
- Redirect URLs:
  - `https://api.cyex.tv/v1/auth/kick/callback`
  - `http://localhost:8080/v1/auth/kick/callback`
- Scopes: **`user:read` only** ("Read user information"). It would allow reading the email
  address; cyex.tv never reads or stores it.
- Webhooks: **off**. cyex.tv uses no Kick events.

Keep the client ID and secret in your password manager.

Please **read Kick's Developer Terms** on that page. Their text isn't public, so I couldn't check them. Tell me about anything on caching user data, branding or third-party chat tools.

## 4. Cloudflare
- If `cyex.tv` isn't on Cloudflare yet, add the zone, and point the domain's nameservers to the two Cloudflare gives you.
- R2: create a bucket `cyex-tv-cdn`. Leave public access through `r2.dev` **off**, and don't connect a domain yet: the rule in Phase 3, step 1 comes first.
- DNS for `cyex.tv`, `www.cyex.tv` and `api.cyex.tv` is only needed once there is something to serve (Phase 6 and Phase 9). Don't create tunnel routes yet.
- Leave every cyex.app hostname and rule as it is.

## 5. When done
Mark which of 1-4 are done, and record them in `PROGRESS.md`. Don't paste any secrets into the chat.

# Owner steps for Phase 3: the CDN

For a CDN on R2. Since 2026/11/20 `cdn.cyex.tv` is served from our own server instead (`docs/self-hosted-cdn.md` in the infra repo, which also has the way back to R2, in order); there Caddy does what the rule in step 1 does here.

The worker writes emote files to the R2 bucket `cyex-tv-cdn` (ADR 0003, ADR 0012). These steps make them public at `cdn.cyex.tv`. Nothing here touches cyex.app.

## 1. What may be served
Before the bucket gets its domain: from that moment everything in it is public, except for what this rule blocks. `originals/` must never be, and in R2 there is no per-prefix public switch. Add a WAF custom rule on `cdn.cyex.tv`:
- Name: `cyex.tv: block originals`
- Expression: `(http.host eq "cdn.cyex.tv" and (http.request.uri contains "?" or not (starts_with(http.request.uri.path, "/emotes/") or starts_with(http.request.uri.path, "/cosmetics/") or starts_with(http.request.uri.path, "/avatars/"))))`
- Action: Block

`/cosmetics/` holds the chat badge and paint files (ADR 0015), `/avatars/` the profile pictures (ADR 0051). Their originals are under `/originals/`, which this rule keeps blocked. Addresses with a `?` are blocked because Cloudflare keeps a copy under each, and a takedown clears only the plain one. With the resize Worker below in place, leave out `http.request.uri contains "?" or`: the Worker refuses foreign queries itself, and the rule would stop its `?w=`.

## 2. The bucket's custom domain
In Cloudflare → R2 → `cyex-tv-cdn` → Settings → Custom Domains, connect `cdn.cyex.tv`. Keep public access through `r2.dev` **off**. Then check that `https://cdn.cyex.tv/originals/x` answers `403`; if it doesn't, disconnect the domain until the rule works.

## 3. Caching
The files carry `Cache-Control: public, max-age=31536000, immutable`, and their keys never change. Add a Cache Rule on `cdn.cyex.tv`:
- When: hostname equals `cdn.cyex.tv`
- Cache eligibility: eligible for cache
- Edge TTL: use the cache-control header from the origin
- Browser TTL: respect origin

Only the sha256-keyed files (`emotes/`, `cosmetics/badges/`, `cosmetics/paints/`) are set to `immutable` by the worker (`cyex_tv_storage::cache_control_for`). The private `originals/` have no `Cache-Control` and the WAF rule keeps them unreachable. Reads from the API (`api.cyex.tv`) are not content-addressed and keep `max-age=30` with an `ETag`; do not add a long Cache Rule for them.

## 4. CORS
Chat clients and the extension fetch the files from other origins. In R2 → `cyex-tv-cdn` → Settings → CORS policy:
```json
[
  {
    "AllowedOrigins": ["*"],
    "AllowedMethods": ["GET", "HEAD"],
    "AllowedHeaders": ["*"],
    "MaxAgeSeconds": 86400
  }
]
```

## 5. Keys for the worker and the api
In R2 → Manage API tokens, create an **Account API token** with **Object Read & Write** on `cyex-tv-cdn` only (optionally limited to the server's IPs). The worker and api need its Access Key ID, Secret Access Key and the account's S3 endpoint, not the token value. Put them in `api.env` and `worker.env` in `/srv/cyex-tv/infra/env/` on the server (never the repo or a chat):
```
CYEX_TV_S3_ENDPOINT=https://<account id>.r2.cloudflarestorage.com
CYEX_TV_S3_BUCKET=cyex-tv-cdn
CYEX_TV_S3_ACCESS_KEY_ID=<from the token>
CYEX_TV_S3_SECRET_ACCESS_KEY=<from the token>
CYEX_TV_S3_REGION=auto
```

## 6. The purge token (takedowns and changed sets)
One token does both jobs: the worker purges a taken-down file's CDN URLs, and the api purges the
public reads of a set whenever it changes (the set, its emotes, the channels and the global set
that show it) and of an emote that changed, was taken down, rejected or deleted, so the CDN never
serves a stale one.

Make it in the Cloudflare dashboard: **My Profile → API Tokens → Create Token → Create Custom
Token**, with one permission: **Zone → Cache Purge → Purge**, and under Zone Resources
**Include → Specific zone → `cyex.tv`**. Optionally limit it to the server's IPs. Copy the token
value at once. The token dialog's "Example usage" box prints the token in clear text, so never
screenshot or share that dialog. (An account-level token, Manage Account → Account API Tokens,
with the same permission limited to `cyex.tv`, works too.)

The Zone ID is on the cyex.tv zone's Overview page (right column, "API"). Both values go in
`worker.env`, in `api.env` and, with offline screens, in `media-worker.env`, all in
`/srv/cyex-tv/infra/env/`:
```
CYEX_TV_CLOUDFLARE_ZONE_ID=<zone id>
CYEX_TV_CLOUDFLARE_PURGE_TOKEN=<token value>
```
Restart what reads them (`scripts/compose.sh up -d` in the infra checkout). Without
either value nothing is purged and nothing fails: set reads expire on their own within a minute or
two, but a taken-down picture can stay in Cloudflare's cache for up to a year. So
`scripts/preflight.sh`, and with it a deploy, asks for both in the workers' files. The api logs one
debug line at start-up. The api reads `CYEX_TV_PUBLIC_URL` (default `https://api.cyex.tv`) to
build the URLs it purges. Reads with a query string (`?since=` deltas, pages) can't be purged by
URL; they stay short-lived on their own.

## 7. Media limits (optional)
The upload limits (file size, side, frames, pixels, duration per badge and paint) and the
badge and paint size ladder are `CYEX_TV_LIMIT_*` variables with the numbers the code ships with
as defaults; `.env.example` lists them all. Set the same values in `api.env` and `worker.env`
(the api checks uploads with them, the worker decodes with them), then restart both; either
refuses to start on a value that doesn't read. Nothing needs setting unless a limit should
change. Emotes have no variables: their rules are fixed in code and the same for everyone
(1000 x 1000 px, 8 MB, 1000 frames, 50 fps, between 1:3 tall and 4:1 wide; ADR 0031), so delete any old
`CYEX_TV_LIMIT_EMOTE_*` or `CYEX_TV_LIMIT_ROLE_EMOTE_*` line (they are ignored now). `GET /v1/limits`
and the GraphQL `limits` query show what a running api enforces, so check them after a change.

## Done (2026/11/17)
- Twitch and Kick apps registered, redirect URLs as above.
- Cloudflare: the cyex.tv zone; R2 bucket `cyex-tv-cdn` (location automatic, Eastern Europe;
  Standard class); custom domain `cdn.cyex.tv` active with minimum TLS 1.2; r2.dev off; CORS;
  the WAF rule and the cache rule; the storage token; the purge token (rolled once after it was
  shown in a screenshot).
- Checked from outside: `cdn.cyex.tv/emotes/…` reaches R2 (404 for a missing file), `/originals/…`
  and other paths answer 403, and CORS sends `Access-Control-Allow-Origin: *`.


# Owner steps 2026/11/17: security headers at Cloudflare for cyex.tv

The website's Node server sets its security headers and a Content-Security-Policy on every page
it renders. Prerendered pages are files the server sends as they are, without that code: today
`/` (the front page), `/developers` (the API docs), `/help`, `/guidelines`, `/changelog`, `/terms`, `/privacy` and `/takedowns`. They carry their script policy in a `<meta>` tag, but a
`<meta>` policy can't say `frame-ancestors`, and the other headers aren't there at all. These two
rules add them at Cloudflare. Nothing here touches cyex.app, api.cyex.tv or cdn.cyex.tv.

Where: the `cyex.tv` zone → Rules → Overview → Create rule → **Response Header Transform Rule**
(older dashboards: Rules → Transform Rules → Modify Response Header → Create rule).

## 1. Rule "cyex.tv security headers"
- If incoming requests match: **Custom filter expression**, Edit expression:
  ```
  (http.host eq "cyex.tv")
  ```
- Then, one row per header, operation **Set static**:

  | Header name | Value |
  |---|---|
  | `X-Frame-Options` | `DENY` |
  | `X-Content-Type-Options` | `nosniff` |
  | `Referrer-Policy` | `strict-origin-when-cross-origin` |
  | `Permissions-Policy` | `camera=(), microphone=(), geolocation=()` |
  | `Strict-Transport-Security` | `max-age=31536000` |

  These are the values the server already sends, so on server-rendered pages nothing changes.
- Deploy.

## 2. Rule "cyex.tv CSP for prerendered pages"
Only for the prerendered paths: **Set** replaces a header, and on every other page it would
replace the server's full policy (with its per-request nonce) with this short one.
- Custom filter expression:
  ```
  (http.host eq "cyex.tv" and http.request.uri.path in {"/" "/developers" "/developers/" "/help" "/help/" "/guidelines" "/guidelines/" "/changelog" "/changelog/" "/terms" "/terms/" "/privacy" "/privacy/" "/takedowns" "/takedowns/"})
  ```
- Then, operation **Set static**:

  | Header name | Value |
  |---|---|
  | `Content-Security-Policy` | `frame-ancestors 'none'; base-uri 'self'; object-src 'none'; form-action 'self'` |

  The page's own `<meta>` policy (scripts by hash, styles, images, connections) still applies;
  the browser enforces both.
- Deploy. If a later release prerenders another page, add its path (and the trailing-slash form) to this expression; a test (`src/prerender-doc.test.ts`) fails until you do (the
  build lists them under `apps/web/build/prerendered/`).

## 3. Check
```
curl -sI https://cyex.tv/developers | grep -iE "content-security|x-frame|nosniff|referrer|permissions|strict-transport"
curl -sI https://cyex.tv/search | grep -i content-security
```
The first shows all six headers. The second still shows the long policy with
`script-src 'self' 'sha256-…' … 'nonce-…'` and `frame-ancestors 'none'` at the end, which means
rule 2 didn't catch it.

# Owner steps 2026/12/03: Polar for the cyex.tv shop

New payments go through Stripe now ("Owner steps for Stripe" at the end); what follows stays set up for
everyone who still renews through Polar.

ADR 0049. Polar becomes the main payment provider. There is no Polar
sandbox account in use, so the first purchase is real: make a cheap item and refund it yourself.

1. Polar dashboard (https://polar.sh): create an organisation for cyex.tv and finish its payout and
   tax setup.
2. **Settings → Embedding**: add `cyex.tv` (the overlay only opens on listed sites). For Apple Pay
   and Google Pay, also add the domain under **Settings → Domains**.
3. **Products**: one product per shop item, a one-time price in the item's currency. Copy each
   product's ID (a UUID) into the item's "Polar product ID" on the cyex.tv admin page.
4. **Settings → Developers → New access token** with only `checkouts:write`, `refunds:write`,
   `subscriptions:write` and `customer_sessions:write`.
5. **Settings → Webhooks → Add endpoint**: URL `https://api.cyex.tv/v1/shop/polar/webhook`, format
   Raw, API version `2027-01` (the api sends the same `Polar-Version` header), and subscribe to exactly: `order.paid`, `order.refunded`, `refund.created`,
   `refund.updated`, `checkout.expired`, `subscription.created`, `subscription.active`,
   `subscription.updated`, `subscription.canceled`, `subscription.uncanceled`,
   `subscription.revoked`, `dispute.created`, `dispute.updated`. Copy the secret.
   (`subscription.created` and `subscription.active` are what start a redeem code's free trial,
   ADR 0055: without them a trial code's days are never given. The two `dispute` events are how a
   chargeback takes back what was bought: without them the buyer keeps it.)
6. Cloudflare: make sure no WAF or bot rule challenges `POST api.cyex.tv/v1/shop/polar/webhook`.
7. On the server, in `/srv/cyex-tv/infra/env/api.env`:
```
CYEX_TV_PAYMENT_PROVIDER=polar
CYEX_TV_POLAR_ACCESS_TOKEN=<the access token>
CYEX_TV_POLAR_WEBHOOK_SECRET=<the endpoint's secret>
```
   and in `worker.env` next to it the same access token:
```
CYEX_TV_POLAR_ACCESS_TOKEN=<the access token>
```
   The api only queues the end of a subscription, the worker carries it out at Polar. Without the token
   there, trials that were promised to end by themselves and subscriptions of deleted accounts renew.
   Then, in `/srv/cyex-tv/infra`: `scripts/preflight.sh && scripts/compose.sh up -d api worker`.
   `CYEX_TV_POLAR_ENV` stays unset (production). The logs say `polar` and which provider new
   checkouts go to.
8. Check: buy the cheap item, see the order turn paid, refund it from the admin orders page, and
   see Polar's webhook deliveries answer `200`.

## The monthly subscription (ADR 0049)

Optional; without these steps nothing else changes.

1. Polar → **Products**: create the monthly subscription product (recurring, monthly, in the
   currency you sell in). Copy its ID (a UUID).
2. In `api.env` (then `scripts/compose.sh up -d api`):
```
CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID=<the product's ID>
```
   The access token needs the four scopes of step 4 and the webhook endpoint the four
   `subscription.*` events of step 5 (the endpoint of the shop steps above, no second one).
   The worker needs the access token too (step 7 above): it ends the subscription of an erased
   account at Polar, trials that must not renew, and what the webhook couldn't finish. Without the
   token there, all of these renew until it has one.
3. Check: Account → Billing shows "Subscribe". Subscribe once, see "Active" and the renewal date, cancel
   (it says when it ends, and Resume appears), then resume. Refund that order in Polar's dashboard: the
   subscription must end at once. Polar's portal link ("Manage payment and invoices") opens from the same
   page.
4. A refund done in Polar's dashboard ends the subscription (the `order.refunded` event); there is no
   refund button for subscription orders on the site.

## The yearly plan and gifted subscriptions (ADR 0053)

Optional, each on its own; a product left unset is simply not offered.

1. Polar → **Products**: create three products, each in USD, and copy each ID (a UUID):
   - the yearly subscription: recurring, yearly, 39.90 USD;
   - a gifted month: one-time, 3.99 USD;
   - a gifted year: one-time, 39.90 USD.
   Use four different products: the API refuses to start when two of the IDs are the same. Turn
   discount codes off for the two gift products (checkouts ask for none either).
2. Polar → **Settings → Developers**: add `products:read` to the access token of step 4, so the
   site can show each product's price (without it the prices read "at checkout").
3. In `api.env`, next to `CYEX_TV_POLAR_SUBSCRIPTION_PRODUCT_ID` (then
   `scripts/compose.sh up -d api`):
```
CYEX_TV_POLAR_SUBSCRIPTION_YEARLY_PRODUCT_ID=<the yearly subscription's ID>
CYEX_TV_POLAR_GIFT_MONTH_PRODUCT_ID=<the gifted month's ID>
CYEX_TV_POLAR_GIFT_YEAR_PRODUCT_ID=<the gifted year's ID>
```
   The webhook endpoint stays the same: gifts use `order.paid`, `order.refunded` and
   `checkout.expired`, already subscribed in step 5.
   Polar → **Settings → Customer portal**: turn **off** changing plans for now. A switch there
   charges a prorated amount the site gives time for, but how Polar prorates hasn't been tested
   against the live API; turn it on only after one test switch shows the right time.
4. Check: Account → Subscription offers monthly and yearly with their prices. Gift a month to a
   second test account: after paying, that account has 30 more days and a notification. Refund
   that gift in Polar's dashboard: the 30 days go again.


# Hardening checks 2026/11

Checks and rules for the Cloudflare dashboard, the first three from the security assessment
(`docs/security/assessment-2026-11.md`). Do them in order. Nothing here touches cyex.app, and
none of it needs a secret, an account ID or the server's IP address in a chat or a repo. In the
`curl` checks, `<origin-ip>` stands for the server's public address, which you look up yourself.

## 1. The origin is reachable only through the tunnel

Goal: the server answers no request that did not come through Cloudflare. Check each layer.

**a. No public DNS record points at the server.**
Cloudflare → `cyex.tv` zone → DNS → Records. For `cyex.tv`, `api`, `cdn` and `www` the only
records must be `CNAME` records whose target ends in `.cfargotunnel.com` (made by the tunnel's
public hostnames), proxied (orange cloud). Delete any `A` or `AAAA` record for these names that
holds the server's address, and any record named like `origin`, `direct`, `ssh` or `ftp` that
does. Also look at MX and TXT records: they must not reveal the server's address.
Check from any machine:
```
dig +short A cyex.tv api.cyex.tv cdn.cyex.tv www.cyex.tv
dig +short AAAA cyex.tv api.cyex.tv cdn.cyex.tv www.cyex.tv
```
Every address printed must be a Cloudflare one (104.16.0.0/13, 172.64.0.0/13, 2606:4700::/32),
never the server's own.

**b. The tunnel's ingress names only the three hostnames and ends in a 404.**
Zero Trust → Networks → Tunnels → the tunnel → Public Hostnames (or the `ingress:` block of
`config.yml`; the expected content is in the infra repo's `docs/tunnel.md`). The order must be:
`api.cyex.tv` (path `^/v1/events$` first), `api.cyex.tv`, `cyex.tv`, `cdn.cyex.tv`, then the
existing cyex.app rules, and last the catch-all `http_status:404`. Each service URL names a
container (`http://cyex-tv-web-1:3000`, and so on) or `127.0.0.1`, never a public address. A
rule without a `hostname` anywhere but last would send unknown hosts to a service.
Check: `cloudflared tunnel ingress validate` on the server says the file is valid, and
`cloudflared tunnel ingress rule https://unrouted.cyex.tv/` prints the catch-all
(`http_status:404`), not one of our services.

**c. The host's firewall and Docker publish nothing.**
On the server (as the admin user):
```
sudo ufw status verbose
ss -ltnp | grep -E ':(80|443|3000|7070|808[0-3])\b'
```
`ufw` must say `Default: deny (incoming)` with only the SSH rule you use, nothing on 80, 443,
8080-8083 or 7070. Every listener the `ss` line prints must show `127.0.0.1:` (or `[::1]:`),
never `0.0.0.0:` or `*:`. The compose already publishes `127.0.0.1:...` only. Docker bypasses
`ufw` for published ports, so the listener check is the one that counts; if a port shows
`0.0.0.0`, fix the compose line instead of adding a firewall rule. If the provider has a cloud
firewall, set inbound to deny-all except SSH from your own address; `cloudflared` only makes
outbound connections.

**d. Verify from outside: a direct request to the origin fails.**
From a machine that is not the server:
```
curl -m 8 -sS -o /dev/null -w "%{http_code}\n" http://<origin-ip>/
curl -m 8 -sS -o /dev/null -w "%{http_code}\n" -k https://<origin-ip>/
curl -m 8 -sS -o /dev/null -w "%{http_code}\n" http://<origin-ip>:8080/
curl -m 8 -sS -o /dev/null -w "%{http_code}\n" -H "Host: cyex.tv" http://<origin-ip>/
```
Every line must fail (`Connection refused`, `Connection timed out`, or an empty `000`). Any
`200`, `301` or `404` printed means something answers on the public address: find the listener
with the `ss` command above. The public name still works:
```
curl -sI https://cyex.tv/ | head -1
```
which prints `HTTP/2 200`.

## 2. `nosniff` on cdn.cyex.tv

The CDN server (Caddy) already sends `X-Content-Type-Options: nosniff` on `/emotes/` and
`/cosmetics/` and on its errors. This rule adds it at the edge for the whole host, so it also
holds for `originals/` paths (they answer 404 or 403, never a file, but an error page must not
be sniffed either) and if the origin is ever changed or replaced. Emote, badge and paint files
are images with a Content-Type set from the sniffed format, so no `Content-Disposition` is
needed; leave that header alone (a forced `attachment` would break `<img>` use of the same URL
in some clients).

Where: `cyex.tv` zone → Rules → Overview → Create rule → **Response Header Transform Rule**
(older dashboards: Rules → Transform Rules → Modify Response Header → Create rule).
- Rule name: `cdn.cyex.tv nosniff`
- If incoming requests match: **Custom filter expression**, Edit expression:
  ```
  (http.host eq "cdn.cyex.tv")
  ```
- Then: operation **Set static**, header name `X-Content-Type-Options`, value `nosniff`.
- Order: any. It is the only response-header rule for this host (the 2026/11/17 "cyex.tv
  security headers" rule matches `cyex.tv` only). Deploy.

Check (a file that exists, and an originals path):
```
curl -sI https://cdn.cyex.tv/emotes/<a-known-hash>/2x.webp | grep -iE "^(HTTP|content-type|x-content-type-options)"
curl -sI https://cdn.cyex.tv/originals/anything | grep -iE "^(HTTP|x-content-type-options)"
```
The first shows `200`, `content-type: image/webp` and `x-content-type-options: nosniff`; the
second shows `404` or `403` and `x-content-type-options: nosniff` (one header line: Cloudflare
replaces the value, it does not add a second one).

## 3. CSP and frame rule: every prerendered page

Prerendered pages are static files the website's Node server sends without its header code, so
the rule "cyex.tv CSP for prerendered pages" from the 2026/11/17 steps must list every one of
them. The web app prerenders exactly these pages today (`export const prerender = true` in
`apps/web/src/routes/`): `/`, `/developers`, `/help`, `/guidelines`, `/changelog`, `/terms`, `/privacy`, `/takedowns`.
(`/developers/groups/<id>.json` is prerendered too, but it is JSON, not a page; it gets
`nosniff` and the other headers from the rule "cyex.tv security headers".) The test
`apps/web/src/prerender-doc.test.ts` reads the expression of rule 2 above and fails when a
prerendered page is missing from it.

Open the existing rule: `cyex.tv` zone → Rules → Overview → "cyex.tv CSP for prerendered pages"
→ Edit → Edit expression, and make the whole expression this:
```
(http.host eq "cyex.tv" and http.request.uri.path in {"/" "/developers" "/developers/" "/help" "/help/" "/guidelines" "/guidelines/" "/changelog" "/changelog/" "/terms" "/terms/" "/privacy" "/privacy/" "/takedowns" "/takedowns/"})
```
- Then (unchanged): operation **Set static**, header `Content-Security-Policy`, value
  `frame-ancestors 'none'; base-uri 'self'; object-src 'none'; form-action 'self'`.
- Order: it sets a different header from "cyex.tv security headers", so it can sit before or
  after it. Keep the path list: without it the rule would replace the server's full policy on
  every other page. Deploy.
- When a release prerenders another page, add its path and its trailing-slash form to the list
  in the dashboard and in the 2026/11/17 section of this file.

Check every page, and one that is not prerendered:
```
for p in developers help guidelines changelog download terms privacy takedowns; do
  printf "%s: " "$p"; curl -sI "https://cyex.tv/$p" | grep -ic "frame-ancestors 'none'"
done
curl -sI https://cyex.tv/help/ | grep -i "content-security-policy"
curl -sI https://cyex.tv/ | grep -ic "frame-ancestors 'none'"
curl -sI https://cyex.tv/search | grep -i "content-security-policy"
```
Each page prints `1`, and so does `/`. The last request (`/search`) shows the long policy with `nonce-…`, not the
short one above.

## 4. No cookies for the picture hosts

The session cookie is for all of `cyex.tv`, so a signed-in browser also sends it along with every
picture from `cdn.cyex.tv` and `media.cyex.tv`. Neither has any use for it. This rule takes it off at
the edge, before the request goes on to a server or a bucket.

Where: `cyex.tv` zone → Rules → Overview → Create rule → **Request Header Transform Rule** (older
dashboards: Rules → Transform Rules → Modify Request Header → Create rule).
- Rule name: `cdn and media: no cookies`
- If incoming requests match: **Custom filter expression**, Edit expression:
  ```
  (http.host eq "cdn.cyex.tv" or http.host eq "media.cyex.tv")
  ```
- Then: operation **Remove**, header name `Cookie`. Deploy.

Check: signed in on cyex.tv, open a page with emotes. They still load (the browser goes on sending the
cookie, as before; only Cloudflare no longer passes it on).

## 5. No resizing by address

`/cdn-cgi/image/...` makes any size of any picture for anyone who asks, on every host of the zone, and
Cloudflare bills each one. We don't use it: sizes come from the Worker below, which this rule doesn't
touch.

Where: `cyex.tv` zone → Security → Security rules → Create rule → **Custom rules**.
- Rule name: `cyex.tv: no resizing by address`
- Edit expression:
  ```
  (starts_with(http.request.uri.path, "/cdn-cgi/image/"))
  ```
- Action: **Block**. Deploy.

Check, with the hash from any emote's picture address. It has to answer `403`:
```
curl -s -o /dev/null -w "%{http_code}\n" "https://cyex.tv/cdn-cgi/image/width=32/https://cdn.cyex.tv/emotes/<a-known-hash>/2x.webp"
```

## 2026/11/26: Panchang is fetched at build time
The landing page's headline font, Panchang (Indian Type Foundry, ITF Free Font License), is not in this repository: section 02 of its licence forbids distribution through public repositories. The website image build runs `npm run fonts` (`apps/web/scripts/fetch-fonts.mjs`), which downloads Fontshare's official zip and checks the woff2's sha256, so every deploy serves its own copy from cyex.tv (section 01). The build needs network access to api.fontshare.com. Dev, tests and the CI `web` job run without it and show the Arial fallback; run `npm run fonts` locally to see the real font. If Fontshare changes the file the build fails with a message: check it, then update the pin in the script.

# Owner steps 2026/11/27: on-the-fly resizing at the CDN (ADR 0037)
Optional. Until this is done, a picture URL with `?w=` or `?format=` answers `404`: the CDN serves
each file under its plain address only. The Worker's code is in the infra repo,
`cloudflare/cdn-resize/`; it only touches `cdn.cyex.tv` in the `cyex.tv` zone. Nothing here touches
cyex.app. Do step 5 of the hardening checks above first, or anyone can order sizes on your bill.

## 1. Turn on transformations for the zone
Cloudflare dashboard (account level) → **Images** → **Transformations** → the row of the
**cyex.tv** zone → **Enable for zone**. Then open the zone's transformation settings and, under
**Sources**, choose **Specified origins** and add `cdn.cyex.tv` only (so no other host can be
resized through the zone). Don't turn on "Resize from any
origin". The URL format (`/cdn-cgi/image/...`) would stay available to everyone for `cdn.cyex.tv`
sources; the rule from the hardening checks blocks it, and the Worker is what clients use.

Billing: Images transformations are billed per unique transformation a month (check the
current free allowance on the Images page). The Worker makes every size of a picture from one of its
files, so there are at most 28 widths × 2 formats per picture, and as many again for still frames, and
only those actually asked for are made. On the Free plan nothing is billed past the allowance: from
then on the Worker answers with the file at its own size.

## 2. Deploy the Worker
From a checkout of cyex-tv/infra (Node 20 or later):
```bash
cd cloudflare/cdn-resize
npm test                                  # 19 tests, no packages
npx wrangler@4 login                      # opens the browser; your Cloudflare account
npx wrangler@4 deploy                     # name cyex-tv-cdn-resize, route cdn.cyex.tv/*
```
Or by hand: **Workers & Pages** → **Create** → **Create Worker** → name `cyex-tv-cdn-resize` →
Deploy → **Edit code**: paste `src/plan.js` and `src/index.js` as two files of the same names
(module syntax) → Deploy. Then **Settings** → **Variables and Secrets** → add the plain text
variable `CDN_HOST` = `cdn.cyex.tv` (no secrets are needed).

## 3. The route
If you deployed with wrangler, the route is already there; check it. Otherwise: the
**cyex.tv** zone → **Workers Routes** → **Add route**: route `cdn.cyex.tv/*`, Worker
`cyex-tv-cdn-resize`. Set **Request limit failure mode** to **Fail open (proceed)**, so if the
Worker's free request quota runs out, files are still served (without resizing). Don't add a
route for any other host.

Requests without a query pass straight through, so the existing cache rule for
`cdn.cyex.tv` and the worker's takedown purge keep working as before.

## 4. Check
```bash
H=<an emote hash>
curl -sI "https://cdn.cyex.tv/emotes/$H/4x.webp"                         # 200, as before
curl -sI "https://cdn.cyex.tv/emotes/$H/4x.webp?w=48"                    # 200, image/webp,
                                                                       # cache-control: public, max-age=31536000, immutable
curl -s -o /tmp/a.bin -w '%{content_type}\n' -H 'Accept: image/avif' \
     "https://cdn.cyex.tv/emotes/$H/4x.webp?w=48&format=auto"           # image/avif
curl -s -o /dev/null -w '%{http_code}\n' "https://cdn.cyex.tv/emotes/$H/4x.webp?w=49"        # 400
curl -s -o /dev/null -w '%{http_code}\n' "https://cdn.cyex.tv/originals/$H?w=48"            # 400
curl -s -o /dev/null -w '%{http_code}\n' "https://cdn.cyex.tv/emotes/$H/4x.webp?w=48&x=1"   # 400
curl -s -o /dev/null -w '%{http_code}\n' "https://cdn.cyex.tv/emotes/$H/4x.webp?x=1"        # 400
```
A second `?w=48` request comes from the Worker's edge cache (no new transformation is counted
on the Images page). Take down a test emote: its `?w=` URLs
answer 404 as soon as the original does (the Worker checks the original before serving a cached
variant).

To turn it off: remove the route (or the Worker). URLs with `?w=` then answer `404` again.

# Owner steps 2026/11/27: direct uploads of badge and paint pictures (ADR 0036)
Optional. Until this is done the website sends badge and paint pictures as a form, as now. Once
it is, large originals (a badge up to 24 MB, a paint up to the 16 MB a role may allow) go from the browser straight to
`tv-s3`, and the API only checks them. Nothing here touches cyex.app.

## 1. A narrow upload front for tv-s3
`tv-s3` stays private. A second site in the `tv-cdn` Caddy passes only presigned `PUT`s under
`/<bucket>/uploads/` to it. Append this to `cdn/Caddyfile` in the infra repo and commit it there: a
change made only on the server would stop the next `git pull`.
```
# upload.cyex.tv: presigned PUTs of direct uploads (ADR 0036) to tv-s3, nothing else.
http://{$UPLOAD_HOST:upload.cyex.tv} {
	log {
		output stdout
		format json
	}
	request_body {
		max_size {$UPLOAD_MAX_BODY:25MB}
	}
	@preflight {
		method OPTIONS
		path /{$CDN_BUCKET:cyex-tv-cdn}/uploads/*
	}
	handle @preflight {
		header Access-Control-Allow-Origin "{$UPLOAD_SITE:https://cyex.tv}"
		header Access-Control-Allow-Methods "PUT"
		header Access-Control-Allow-Headers "content-type"
		header Access-Control-Max-Age "600"
		respond 204
	}
	@put {
		method PUT
		path /{$CDN_BUCKET:cyex-tv-cdn}/uploads/*
		query X-Amz-Signature=*
	}
	handle @put {
		header Access-Control-Allow-Origin "{$UPLOAD_SITE:https://cyex.tv}"
		# The Host header is passed on unchanged, so tv-s3 checks the signature against
		# upload.cyex.tv, the host the API signed.
		reverse_proxy tv-s3:7070
	}
	respond "404 not found" 404
}
```
`tv-s3` is on a network that `tv-cdn` isn't on. The infra repo's `scripts/compose.sh` joins it to that
one as soon as `api.env` has the line from step 3, so set that first. The global
`read_body` timeout (`CDN_READ_TIMEOUT`, 10 s) also applies here: a 24 MB picture on a slow line
needs longer, so set `CDN_READ_TIMEOUT=120s` in `env/cdn.env` (it only matters for request bodies,
and the CDN takes none). Then build and start it:
```bash
cd /srv/cyex-tv/infra
scripts/compose.sh up -d --build tv-cdn
scripts/compose.sh exec tv-cdn caddy validate --config /etc/caddy/Caddyfile
```

## 2. The tunnel hostname
Cloudflare → Zero Trust → Networks → Tunnels → the cyex tunnel → **Public Hostnames** → Add a
public hostname: subdomain `upload`, domain `cyex.tv`, Service URL `http://cyex-tv-tv-cdn-1:80`
(the same container as `cdn.cyex.tv`; Caddy tells them apart by host). Save.

Then **Caching** → Cache Rules → Create rule "upload.cyex.tv: never cache": hostname equals
`upload.cyex.tv` → **Bypass cache**. Deploy. Uploads over 100 MB would hit Cloudflare's body
limit; ours are at most 24 MB.

## 3. The API's env
In `api.env` (not `worker.env`):
```
CYEX_TV_S3_UPLOAD_ENDPOINT=https://upload.cyex.tv
```
Restart the api: `scripts/compose.sh up -d api`. The api signs for
this host with the same keys and region (`us-east-1`) as before.

## 4. Check
```bash
curl -s -o /dev/null -w '%{http_code}\n' -X GET https://upload.cyex.tv/cyex-tv-cdn/uploads/x   # 404
curl -s -o /dev/null -w '%{http_code}\n' -X PUT https://upload.cyex.tv/cyex-tv-cdn/emotes/x    # 404
curl -s -o /dev/null -w '%{http_code}\n' -X PUT https://upload.cyex.tv/cyex-tv-cdn/uploads/x   # 404 (unsigned)
```
Then on cyex.tv, upload a badge picture on the admin badge page. In the browser's network panel
you see `POST /v1/cosmetics/images/uploads` (201), a `PUT` to `upload.cyex.tv` (200) and
`POST .../finalize` (202). An upload never finalized is deleted by the worker within an hour
and a clean-up round.

To turn it off again, remove `CYEX_TV_S3_UPLOAD_ENDPOINT` and restart the api: the presign then
answers `501 direct_upload_off` and the website goes back to the form by itself.

# Deploy note 2026/11/27: indexes built `CONCURRENTLY` that ended up INVALID

Some migrations build an index with `CREATE INDEX CONCURRENTLY IF NOT EXISTS` (for example
`20261227000101_keyset_popular`, `..102_keyset_top`, `..103_owner_newest`), so a live table
keeps taking writes while it builds. If such a build is interrupted (the api restarted, a
deadlock, a duplicate row for a unique index), Postgres keeps the half-built index marked
**INVALID**: it is never used for reads but still slows every write, and `IF NOT EXISTS` skips
it on the next run, so the migration counts as done.

The api repairs this itself on every start: after the migrations it drops each invalid index the
migrations create and builds it again from its own definition, concurrently
(`cyex_tv_db::repair_invalid_indexes`, logged as `rebuilt an invalid index`). Invalid indexes
the migrations don't create are only logged (`invalid index our migrations don't create`), never
touched. If a rebuild fails again the api refuses to start; the log names the index.

To check by hand (`psql` against the cyex.tv database):

```sql
SELECT c.relname AS index, t.relname AS table
FROM pg_index i
JOIN pg_class c ON c.oid = i.indexrelid
JOIN pg_class t ON t.oid = i.indrelid
WHERE NOT i.indisvalid;
```

No rows: all good. For a row, drop the index and build it again, each statement on its own (not
in a transaction), then check again:

```sql
DROP INDEX CONCURRENTLY IF EXISTS emotes_keyset_popular;
-- then the CREATE INDEX CONCURRENTLY line from its migration file, for example
-- crates/db/migrations/20261227000101_keyset_popular.sql
```

Restarting the api does the same for the indexes the migrations create.

# Upload checks at the same time

The API decodes every uploaded emote and cosmetic picture before it stores it. How many of those
checks run together is `CYEX_TV_UPLOAD_CHECKS` in the API's env (see `.env.example`). Unset, it is
the number of CPUs the container sees (at least 1), a safe default. A request waits up to 10 s for
a free slot, then gets `503 busy` with `Retry-After: 5` and nothing is stored; the website and
apps just send it again. Set a lower number on a small host (for example `2`) if uploads make
reads slow, a higher one if `busy` shows up in the logs while the CPU is idle. Needs an API
restart.

# Owner steps 2026/12/03: let Cloudflare cache the API's public reads, and Smart Tiered Cache

Optional, and safe to skip: nothing breaks without them, the API just answers every read itself.
Both are zone settings of `cyex.tv` and touch nothing of cyex.app. The API already marks what may
be shared: its public reads carry `Cache-Control: public, max-age=…, stale-while-revalidate=…,
stale-if-error=…` and a strong `ETag` (ADR 0008, ADR 0035). Cloudflare does not cache JSON by
itself, so the rule below only switches caching on for those paths and lets the origin's headers
decide everything else. It invents no TTL.

## What the rule covers, and what it leaves out

Cached (all `GET`, `api.cyex.tv` only, from `apps/api/src/routes/v1.rs`; the expression also names
`PURGE`, which is how Cloudflare looks up its rules when the api clears an address):

| Path | Origin `Cache-Control` (max-age) |
|---|---|
| `/v1/meta` | `public, max-age=60` |
| `/v1/channels/{platform}/{id}` | 10 s (+30 s stale) |
| `/v1/sets/{id}` and `?since=` | 30 s (+60 s stale) |
| `/v1/sets/{id}/emotes` | 30 s |
| `/v1/sets/global` | 300 s (+600 s stale) |
| `/v1/emotes/{id}` (and its `301` for a merged emote) | 30 s; the `301` 300 s |
| `GET /v1/gql?query=…` or `?extensions=…` (persisted queries, queries only) | 30 s (+60 s stale), only when signed out |

Never cached, by the rule's expression:
- Every method except `GET`: the `POST` lookups (`/v1/sets/lookup`, `/v1/channels/lookup`,
  `/v1/personal-sets/lookup`), GraphQL `POST`, uploads, sign-in and the payment webhooks. The
  two `GET`-shaped lookup paths are also named in the expression, so a stray `GET` there never
  matches.
- Any request that carries an `Authorization` header (a developer API key, an app token, a
  console token) or a `Cookie` header (the session). Those requests skip the cache lookup
  entirely.
- `/v1/gql/ws` (the live socket), `/health*`, `/metrics`, `/v1/auth/*`, `/v1/cosmetics/images*`,
  `/v1/shop/*`. Anything not in the table is outside the rule.

Left out on purpose, with the reason (found while reading the code; see the report on this
change): `GET /v1/limits`, `GET /v1/events/{slug}`, `GET /v1/cosmetics` and
`GET /v1/cosmetics/users`. The API's CORS layer (`apps/api/src/cors.rs`, `is_public_read`) does
not list them as public reads, so for them the answer depends on the request's `Origin`
(`Access-Control-Allow-Origin: https://cyex.tv` plus `Vary: origin` for the website, nothing for
another origin or for curl). Cloudflare ignores `Vary: origin`, so one stored copy would be
handed to everybody: the website could get a copy without the CORS header, or a chat client one
that names the site. Fix in the API first (add those paths to `is_public_read`, so they answer
the same for every origin as the other reads do), then add them to the rule's expression.

## Create the rule

Where: Cloudflare dashboard → the `cyex.tv` zone → **Caching** → **Cache Rules** (older
dashboards: Rules → Overview → Create rule → Cache Rule) → **Create rule**.
1. **Rule name:** `api.cyex.tv: cache public reads`.
2. **When incoming requests match:** choose **Custom filter expression**, then **Edit
   expression**, and replace the text with this (one expression, nothing here needs a Business
   plan: it uses `starts_with`, `eq` and `any`, no regular expression):
   ```
   (http.host eq "api.cyex.tv" and (http.request.method eq "GET" or http.request.method eq "PURGE") and (http.request.uri.path eq "/v1/meta" or http.request.uri.path eq "/v1/gql" or starts_with(http.request.uri.path, "/v1/channels/") or starts_with(http.request.uri.path, "/v1/sets/") or starts_with(http.request.uri.path, "/v1/emotes/")) and http.request.uri.path ne "/v1/channels/lookup" and http.request.uri.path ne "/v1/sets/lookup" and not any(lower(http.request.headers.names[*])[*] in {"authorization" "cookie"}))
   ```
   The dashboard checks the expression when you leave the box; an error there names the part.
   In the builder view the same rule reads: Hostname equals `api.cyex.tv` AND (Request Method
   equals `GET` OR equals `PURGE`) AND (URI Path equals … OR URI Path starts with …) AND the two
   `does not equal` rows AND no `authorization` or `cookie` request header name. Without `PURGE` the
   rule doesn't match Cloudflare's own purges: they answer "success" and clear nothing, so a changed
   set stays the old one for everybody until its time is up. If the box refuses the header
   part, use the fallback in "If the expression is refused" below rather than dropping it.
3. **Then → Cache eligibility:** **Eligible for cache**.
4. **Edge TTL:** **Use cache-control header if present, bypass cache if not**. This is the
   important one. The other two choices are wrong here: "use default Cloudflare caching behavior
   if not" would keep a header-less answer (an error, `429`, GraphiQL's page) for up to 120
   minutes, and "Ignore cache-control header and use this TTL" would replace the API's own
   TTLs. Leave **Status code TTL** empty (it overrides the origin, so a `404` or `5xx` would be
   kept longer than the API says).
5. **Browser TTL:** **Respect origin**.
6. Leave everything else at its default: **Cache key** untouched (the full URL, query string
   included, so each `?since=` and each persisted-query hash is its own entry), **Respect strong
   ETags** on, **Serve stale content while revalidating** on (it is what makes the API's
   `stale-while-revalidate` work), **Origin error page pass-through** off.
7. **Place at:** First (it is the only cache rule for this host; the older rules for
   `cdn.cyex.tv` and `upload.cyex.tv` match other hosts).
8. **Deploy.**

Plans: Free, Pro and Business all offer this exact rule. On those plans "Origin Cache Control" is
always on (it is what makes Cloudflare obey `private`, `no-store`, `max-age` and
`stale-while-revalidate`), and the minimum Edge TTL numbers only apply to the "ignore
cache-control" choice we do not use, so the API's 10 s and 30 s lifetimes are kept. Only
Enterprise can add custom cache keys (for example per header), which this rule does not need.
Cache Reserve is not needed and not wanted.

### If the expression is refused
Use two rules instead, and keep this order (later rules win when both match): first a rule
`api.cyex.tv: cache public reads` with the expression above minus the last line `and not
any(…)`, settings as above; second, below it, `api.cyex.tv: never cache signed-in requests`
with the expression `(http.host eq "api.cyex.tv" and (http.cookie ne "" or any(lower(http.request.headers.names[*])[*] in {"authorization"})))`
and **Cache eligibility: Bypass cache**. With two rules a wrong order silently caches signed-in
requests, so the first form (one rule that fails closed) is the one to use.

## What the origin's `Vary` means here

Cloudflare ignores `Vary` for caching decisions, except `Vary: Accept-Encoding`, which it handles
itself (it keeps one copy and serves the gzip or the plain form to each client). The API sends:
- `Vary: Accept-Encoding` on every public read: fine, nothing to do. (`/v1/meta` sends none.)
- `Vary: Authorization` on `GET /v1/gql`, and `Vary: Accept-Encoding, Cookie, Authorization` on
  `/v1/cosmetics`: Cloudflare would not separate those answers, so one stored copy would be
  served to everyone. That is why the rule's last condition drops every request that has an
  `Authorization` or a `Cookie` header before any cache lookup (`cf-cache-status: DYNAMIC`):
  a request that names an account can neither fill the cache nor be answered from it, so the
  ignored `Vary` can never mix two audiences. This covers developer API keys too: a key is only
  ever sent as `Authorization: Bearer cyex_live_…` (`apps/api/src/developers.rs`), there is no
  second key header.
- `Vary: origin` (`cors.rs`): the API sends it only to a request that has a cookie or an
  `Authorization` (those are the `Site` and `Public` cases, and are bypassed), or to the four
  paths left out above. Every public read in the table, asked without those headers, gets the
  same `Access-Control-Allow-Origin: *` whatever its `Origin`, with no `Vary: origin`; that is
  what makes one stored copy correct for every site.
- Other answers the API itself marks `private` (signed-in `cosmetics`) or `no-store` (GraphQL
  errors, refused methods) are not stored by Cloudflare even if the request got through.
- The public reads are run signed out whoever asks (`GET /v1/gql` never reads the session
  cookie, ADR 0035; the REST reads pass no caller), so even a leaked copy would hold only public
  data. The bypass is a second layer, not the only one.

## Things to know
- `404` answers for a missing set, channel or emote carry a short `public` lifetime (at most
  30 s), so a typo'd ID is answered by the edge for a moment. Other errors (`400`, `429`, `5xx`)
  carry no `Cache-Control`, so with "bypass cache if not" they are never stored.
- `stale-if-error` is honoured by Cloudflare for `5xx` only, and `stale-while-revalidate` shows as
  `cf-cache-status: UPDATING`.
- A copy lives at the edge for the origin's `max-age` (10 s for a channel, 300 s for the global
  set) and may be served stale for the `stale-while-revalidate` time after that, per
  Cloudflare data centre. After a takedown or an urgent edit that is the delay a client can see
  from the edge, on top of its own cache; live events push sooner. To clear it now: Caching →
  Configuration → **Purge Cache** → **Custom Purge** → **Hostname** → `api.cyex.tv` → Purge.
- Cached answers do not reach the API, so they do not count against a client's per-IP read limit
  either; a client that polls through the edge gets the same answers with fewer `429`s. A hit
  has no `RateLimit-*` headers (the API removes them from shared answers).

## How to check it works
Use `-D -` with `-o /dev/null`: a plain `curl -I` sends `HEAD`, which Cloudflare does not store.
```
U=https://api.cyex.tv
# 1. Same URL twice: MISS (or EXPIRED), then HIT. Look at `age` rising on the second.
curl -s -o /dev/null -D - $U/v1/sets/global | grep -iE "^(HTTP|cache-control|vary|cf-cache-status|age|etag)"
curl -s -o /dev/null -D - $U/v1/sets/global | grep -iE "^(HTTP|cf-cache-status|age)"
# 2. Persisted-query shaped GET (any query works for the check).
curl -s -o /dev/null -D - "$U/v1/gql?query=%7B__typename%7D" | grep -iE "^(HTTP|cache-control|cf-cache-status)"
curl -s -o /dev/null -D - "$U/v1/gql?query=%7B__typename%7D" | grep -iE "^(HTTP|cf-cache-status|age)"
# 3. Requests that name an account are never stored or served from the cache:
curl -s -o /dev/null -D - -H "Cookie: x=1"             $U/v1/sets/global | grep -iE "^(HTTP|cf-cache-status)"
curl -s -o /dev/null -D - -H "Authorization: Bearer x" $U/v1/sets/global | grep -iE "^(HTTP|cf-cache-status)"
# 4. A write-shaped or excluded request is not cached:
curl -s -o /dev/null -D - -X POST -H "content-type: application/json" -d '{"ids":[]}' $U/v1/sets/lookup | grep -iE "^(HTTP|cf-cache-status)"
```
Expected: 1 prints `public, max-age=300, stale-while-revalidate=600, stale-if-error=86400`,
`vary: Accept-Encoding`, then `cf-cache-status: MISS` and, the second time, `HIT` with an `age`.
2 does the same with `public, max-age=30, …`. In 3 both print `cf-cache-status: DYNAMIC` (no cache
lookup at all; the origin's answer is the same data, just uncached). 4 shows `DYNAMIC`. If 1 keeps
printing `MISS`, check the rule is deployed and that the response has no `set-cookie`; if it
prints `BYPASS`, the origin's answer carried `private` or `no-store` (see its `cache-control`).
`/v1/limits` and `/v1/cosmetics` are expected to stay `DYNAMIC` for now (left out above).

## How to undo
Caching → Cache Rules → the rule `api.cyex.tv: cache public reads` → toggle it **off** (or the
three-dot menu → **Delete**) → then Caching → Configuration → Purge Cache → Custom Purge →
Hostname `api.cyex.tv`, so no copy outlives the rule. The API goes back to answering every read
itself at once; nothing else changes. Re-run check 1: it prints `DYNAMIC` again.

## Smart Tiered Cache

Cloudflare's lower data centres ask one upper-tier data centre (chosen by its latency to your
origin) before asking the origin, so a popular answer is fetched from the API once per upper tier,
not once per data centre. It helps the rule above and `cdn.cyex.tv`. Free, Pro, Business and
Enterprise all have the Smart topology; the other topologies (generic global, regional, custom)
are Enterprise only and not needed. Cloudflare now describes it as part of Smart Shield; the
setting keeps its place on the Tiered Cache page.
1. Dashboard → the `cyex.tv` zone → **Caching** → **Tiered Cache**.
2. Switch Tiered Cache to **enabled**. If the page asks for a topology, under **Upper Tier
   Cache** choose **Smart** (not Generic Global, which is Enterprise only).
3. Nothing else needs saving. It is zone-wide, so it also applies to `cdn.cyex.tv` (good: those
   files are immutable) and to cached pages of `cyex.tv`.
4. Optional: the origin is behind a Cloudflare Tunnel, which Cloudflare's page does not cover, and
   Smart picks its upper tier from measured latency to the origin. If the server is at AWS,
   GCP, Azure or Oracle Cloud, set **Caching** → **Tiered Cache** → **Origin Configuration** →
   **Set Region Hint** to its region (all plans). Otherwise leave it.

Check: nothing in a response header names the tier. Over a day, the share of `MISS` for
`api.cyex.tv` on the zone's **Analytics & Logs** → **Cache** page should fall and the `Origin requests` count
for the same traffic should drop; a first request after a change of origin or DNS records may
be a `MISS` again while Cloudflare re-picks the tier. Undo: **Caching** → **Tiered Cache** →
**Disable Tiered Cache**.

# Owner steps for the Discord subscriber role (ADR 0099)

1. In your Discord server, create the role subscribers get (Server Settings → Roles), without any special permissions.
2. At https://discord.com/developers/applications open the cyex.tv application (the one used for sign-in) → **Bot**. Turn **Public Bot** off if you like, and turn **Server Members Intent** on. Save.
3. On the same page choose **Reset Token** and keep the token in your password manager. It goes only into the server's `worker.env`.
4. **OAuth2 → URL Generator**: tick `bot`, then only **Manage Roles**. Open the link it makes and add the bot to your server.
5. Server Settings → Roles: drag the bot's own role **directly above** the subscriber role, and keep it **below every staff role**. It can give any role below its own, so at the top whoever got hold of its token could hand out moderator rights.
6. User Settings → Advanced → turn on **Developer Mode**. Right-click the server → Copy Server ID, and right-click the subscriber role → Copy Role ID.
7. Put the three values into `worker.env` on the server and redeploy:

```
CYEX_TV_DISCORD_BOT_TOKEN=<token>
CYEX_TV_DISCORD_GUILD_ID=<server id>
CYEX_TV_DISCORD_SUBSCRIBER_ROLE_ID=<role id>
```

From then on cyex.tv alone decides who has the role: someone who got it by hand and doesn't subscribe loses it at the next hourly check.

# Owner steps 2026/12/28: once, after the update of the server's scripts

In this order. Steps 1 to 6 are on the server, as the user you deploy with. Plan an hour at a quiet time, but not around 03:30 server time (step 5 says why): step 5 restarts every service and the database, so the site is away for about a minute (chat keeps the emotes it has). Paste the commands one line at a time. After signing in again, paste the first one of step 1 again: all of them run in that folder.

1. **Get the new scripts.** By hand this one time, because `deploy.sh` would finish with its old version. The second command has to print nothing. The next two let git replace the examples in `env/`, where only root could write until now; without them the pull stops half-way:
   ```bash
   true; cd /srv/cyex-tv/infra
   true; git status --short
   true; sudo chown root:docker env
   true; sudo chmod 770 env
   true; git pull --ff-only
   ```
   If `git status` lists a file you changed on the server (`cdn/Caddyfile` for direct uploads, say), commit that change to the repo first. Nothing restarts yet, but the nightly backup and the checks are the new ones from here on, so do step 4 today.
2. **See what is missing.** Every line that starts with `MISSING` has to be gone before step 5; the others are worth reading:
   ```bash
   true; scripts/preflight.sh
   ```
3. **The worker's tokens,** where step 2 names them:
   - Polar's is in `api.env` already. This copies the line without showing it:
     ```bash
     true; sudo sh -c 'echo >> env/worker.env; grep "^CYEX_TV_POLAR_ACCESS_TOKEN=" env/api.env | tail -n 1 >> env/worker.env'
     ```
     It stays needed while anyone renews through Polar, although new payments go through Stripe.
   - Stripe's key is in `api.env` too, once Stripe is set up ("Owner steps for Stripe" below). Without it here, Stripe subscriptions that should end renew:
     ```bash
     true; sudo sh -c 'echo >> env/worker.env; grep "^CYEX_TV_STRIPE_SECRET_KEY=" env/api.env | tail -n 1 >> env/worker.env'
     ```
   - Cloudflare's, with the zone ID: "6. The purge token" above says how to make it and into which files both lines go. Leave out the restart there: step 5 does it. Where it was missing until now, pictures you removed can still be in Cloudflare's cache; step 7 clears them.
     ```bash
     true; sudo nano env/worker.env
     ```

   Then step 2's command once more, until it says `ok`.
4. **The backup.** The same command for both kinds:
   ```bash
   true; sudo scripts/finish-setup.sh
   ```
   At the very end it has to say `everything it set out to do worked`; without an alert webhook, that stays open. Above that it runs the launch check; step 11 looks at that again.
   - **With an off-site backup of your own,** which covers the database and the pictures with their originals: press Enter when it asks for the S3 endpoint, and type `yes` when it asks whether a backup of your own copies them. It remembers that, and the alerts leave the backup out. These lines are then expected:
     - `nothing leaves this server, so none are needed` and `yours runs elsewhere, so none is made or restored here`.
     - Under `== Backups` one `WARN` line: the launch check can't see a backup of your own.
   - **With this repo's backup:** have your password manager open. When it asks for a key or password from before, press Enter. It then shows two new ones and asks for the end of each. Until both are saved, no dump and no picture leaves the server. After that it makes a backup and restores it once into a throwaway database. The first encrypted copy of the pictures takes a while.
5. **Deploy.** Not around 03:30 server time, and not while your own backup runs: a dump and the changes to the database wait for each other, and the site is away for that long. This shows the server's time:
   ```bash
   true; date
   ```
   - **Who owns the files.** The database and the CDN run with fewer rights from now on. Both commands only read, and have to print nothing:
     ```bash
     true; docker exec cyextv-db sh -c 'find "$PGDATA" ! -user postgres'
     true; docker exec cyex-tv-tv-cdn-1 find /srv/cdn -mindepth 2 \( -name originals -o -name .sgwtmp \) -prune -o ! -user root \( ! -perm -004 -o -type d ! -perm -001 \) -print
     ```
     If the first prints something, the database wouldn't start: don't deploy yet, and ask. If the second does, these pictures would stop loading. This makes the public ones readable (another folder if `CDN_DATA_DIR` in `env/compose.env` names one); then look again:
     ```bash
     true; sudo chmod -R o+rX /srv/cyex-tv/cdn/data/cyex-tv-cdn/emotes /srv/cyex-tv/cdn/data/cyex-tv-cdn/cosmetics /srv/cyex-tv/cdn/data/cyex-tv-cdn/avatars
     ```
   - **What removing Paddle (ADR 0108) changes.** Both questions only read, and only work before the deploy:
     ```bash
     true; docker exec -i cyextv-db psql -U cyextv -d cyextv -c "SELECT provider, status, count(*) FROM shop_orders GROUP BY 1, 2 ORDER BY 1, 2;"
     true; docker exec -i cyextv-db psql -U cyextv -d cyextv -c "SELECT id, name FROM code_batches WHERE requires_checkout AND disabled_at IS NULL;"
     ```
     - First answer, no `paddle` rows: nothing to do. `paddle` rows: they stay and show as "Closed provider", and the admin page can't refund them. Before going on, look in Paddle whether any of them was real money (`paid`, `refunded`) or may still be paid (`pending`, which gives nothing after the deploy), and refund or cancel there.
     - Second answer, no rows: nothing to do. Rows: the deploy turns these code batches off and their codes stop working. Don't turn them on again; make new codes if people still need them.
   - **The provider.** `CYEX_TV_PAYMENT_PROVIDER` in `env/api.env` and `env/worker.env` is `polar` or `stripe`.
   - **A fresh backup.** With a backup of your own, run it now, right before the deploy, and wait until it is done. `scripts/deploy.sh --back` can't undo this one deploy.
   - **Go:**
     ```bash
     true; scripts/deploy.sh
     ```
     After the build it dumps the database into `/var/backups/cyextv`, and may ask for your password for that. If it can't, it stops, and the site runs on as before. Put right what it says and run it again, or, with the fresh backup of your own, go on without the dump:
     ```bash
     true; scripts/deploy.sh --no-dump
     ```
     At the end it names every service, with `tv-s3` and `tv-cdn`.

   **Then your own backup.** `tv-db` is now only on the Docker network `cyextv-database`, and `tv-s3` only on `cyextv-storage`. If your backup is a container on the network `cyextv`, it has to join both, or it reaches neither. Put its name in place of `<container>`, and add both networks to its own compose file too, or it loses them when it is made again:
   ```bash
   true; docker network connect cyextv-database <container>
   true; docker network connect cyextv-storage <container>
   ```
   Whatever kind it is, run it once now and see that it brings today's database and pictures.

   **If something doesn't come up,** look at its log (`tv-db`, `api` or another name at the end):
   ```bash
   true; scripts/compose.sh logs --tail 50 api
   ```
   - `Operation not permitted`, `Permission denied` or `Read-only file system`: the new compose file took a right away that this server needs. Go back to the old file until that is fixed:
     ```bash
     true; git show 65deaf8:compose/docker-compose.yaml > compose/docker-compose.yaml
     true; scripts/compose.sh up -d --no-build
     ```
     With the old file `tv-db` and `tv-s3` are on `cyextv` again. This undoes it, before the next deploy:
     ```bash
     true; git restore compose/docker-compose.yaml
     ```
   - The api doesn't answer and its log shows no error: `scripts/deploy.sh` waits about 2 minutes for each service, and the api may still be changing the database. That takes minutes when the audit log is very large. Don't restart anything. The first command shows what the database works on, and `Lock` in the second column means that it waits for something else, a backup for example. The second prints `ok` once the api is there:
     ```bash
     true; docker exec -i cyextv-db psql -U cyextv -d cyextv -c "SELECT now() - query_start AS since, wait_event_type, left(query, 60) AS query FROM pg_stat_activity WHERE datname = 'cyextv' AND state <> 'idle' AND pid <> pg_backend_pid() ORDER BY 1 DESC;"
     true; curl -fsS http://127.0.0.1:8080/health/ready
     ```
     Once it answers, run `true; scripts/deploy.sh --no-pull` to have every service looked at again.
   - Anything else in our own services: fix it forward. `scripts/deploy.sh --back` can't help this one time, because the api from before doesn't start on a database the new one has changed. From the next deploy on it does. The worst case, back to the dump: infra `docs/deploy.md`, "Rolling back".
6. **Remove what earlier versions left:** the unencrypted off-host copies (infra `docs/backups.md`, "Plain copies from before") and the database copies of old restore tests (infra `docs/restores.md`). After the deploy, also delete every `CYEX_TV_PADDLE_` line from `env/api.env` and `env/worker.env`:
   ```bash
   true; sudo nano env/api.env
   true; sudo nano env/worker.env
   ```
   Where this repo's nightly backup doesn't run, nothing removes the dump that step 5 made: delete it within 14 days. The first command shows its name:
   ```bash
   true; sudo ls -l /var/backups/cyextv
   true; sudo rm /var/backups/cyextv/<the name>
   ```
7. **In Cloudflare:**
   - Caching → Cache Rules → `api.cyex.tv: cache public reads`, if you made it: replace the expression by the one in "Create the rule" above. It now names `PURGE`.
   - The rules 4 and 5 of the hardening checks above: no cookies for the picture hosts, no resizing by address.
   - Security rules → `media.cyex.tv only finished screens`, with offline screens set up: the expression from step 2 in infra `docs/offline-screens.md`. It now also blocks addresses with a `?`.
   - Caching → Configuration → **Purge Cache** → **Custom Purge** → **Hostname**: `cdn.cyex.tv`, then `media.cyex.tv`. Once, and after the points above: it clears the copies Cloudflare kept under addresses with a `?`, those of pictures that were removed included. Pictures load a little slower until it has them again.
   - With this repo's backup, the lock on the off-host dumps: infra `docs/backups.md`.
   - An email when the tunnel goes down: infra `docs/monitoring.md`, "When the server itself is gone".
8. **At both payment providers.** Without the dispute events somebody who gets the money back through their bank keeps what they bought.
   - **Stripe,** which takes the new payments: Developers → Webhooks, the cyex.tv destination has every event of step 4 in "Owner steps for Stripe" below, the three `charge.dispute` ones included. Settings → Billing → Customer portal: switching plans stays off.
   - **Polar,** for those who still renew there: Settings → Webhooks, the cyex.tv endpoint: add the events `dispute.created` and `dispute.updated` if they aren't ticked. Settings → Customer portal: changing plans stays off.
   - **Paddle,** which is no longer used: delete the webhook destination and close the account.
9. **Discord:** the bot's role sits directly above the subscriber role and below every staff role (step 5 of the Discord section above).
10. **On GitHub,** in `platform` and in `infra`. `scripts/deploy.sh` runs what is on `main`, so whoever can change `main` controls the server.
    - Settings → Collaborators and teams: only people you would give the server to have write access.
    - Settings → Rulesets → New ruleset → New branch ruleset. Name `main`, enforcement status **Active**, target the default branch, and tick **Restrict deletions**, **Require a pull request before merging** (no required approvals if you merge alone) and **Block force pushes**. Create.
11. **Look once more,** on the server:
    ```bash
    true; scripts/smoke.sh
    true; scripts/prelaunch.sh --send-test-alert
    true; cat /sys/kernel/security/lsm
    ```
    With a backup of your own, `== Backups` has the one line from step 4. The last command has to name `landlock`: with it, the programs that open uploaded files see no others. If it doesn't, the server's Linux is too old for that; uploads still work, so update it when you can (6.2 or newer has all of it).
12. **Was anybody charged by mistake?** At `/admin/audit` look for `shop.subscription_revoke` with the outcome `failed`, `polar_not_set_up` or `stripe_not_set_up`. Each is a subscription that should have ended and didn't. The worker now ends them by itself within a few hours; look the person up at the provider they pay through (Stripe, or Polar for older subscriptions) and refund what was charged since.

    A blocked or deleted account whose last payment failed before this deploy is the one case that isn't ended by itself. This lists them, and `(0 rows)` is what you want. End any it names at once at the provider it names:
    ```bash
    true; docker exec -i cyextv-db psql -U cyextv -d cyextv -c "SELECT p.provider, p.polar_subscription_id, p.status FROM polar_subscriptions p JOIN accounts a ON a.id = p.account_id WHERE p.status IN ('past_due', 'unpaid') AND (a.deleted_at IS NOT NULL OR (a.blocked_at IS NOT NULL AND a.blocked_until IS NULL));"
    ```

# Owner steps for Stripe (ADR 0104)

Polar keeps selling until step 6. Do the steps once in Stripe's **sandbox** with a local or test
copy of the api, then again in the live account. IDs, keys and secrets of the two are separate.

1. **Products**: the live account has the four cyexTV products. The sandbox needs its own four: two
   recurring prices (month 3.99, year 39.90) and two one-time prices (3.99, 39.90), all USD, tax not
   included, tax code `txcd_10103000`. Shop items need no product.
2. **Settings → Billing → Customer portal**: save a configuration once, or "Manage billing" can't
   open. Allow changing the payment method, invoices and cancelling. Leave switching plans and
   changing the quantity off, also in the default configuration if other products use it: the
   site switches plans at the next renewal, and one switched there isn't a price it sells.
3. **Developers → API keys → Create restricted key**. Write: Checkout Sessions, Subscriptions,
   Charges and Refunds, Customer portal. Read: PaymentIntents, Invoices, Prices, Products,
   Customers. Where the list has them on their own: Subscription schedules (write, for switching
   plans) and Invoice payments (read, for refunds and disputes). Everything else: none. A call that
   lacks a permission names it in Stripe's log.
4. **Developers → Webhooks → Add destination**: `https://api.cyex.tv/v1/shop/stripe/webhook`, with
   exactly these events: `checkout.session.completed`, `checkout.session.async_payment_succeeded`,
   `checkout.session.async_payment_failed`, `checkout.session.expired`, `invoice.paid`,
   `customer.subscription.updated`, `customer.subscription.deleted`, `charge.refunded`,
   `refund.created`, `refund.updated`, `refund.failed`, `charge.dispute.created`,
   `charge.dispute.updated`, `charge.dispute.closed`. Cloudflare must not challenge that address.
   Choose your own account's events (not connected accounts), snapshot payloads and your own API
   version, and keep the mails about failing webhooks on: Stripe gives up after three days.
5. The server's settings of **both** the api and the worker, then redeploy. The key and the secret
   go nowhere else:

```
CYEX_TV_STRIPE_SECRET_KEY=<the restricted key>
CYEX_TV_STRIPE_WEBHOOK_SECRET=<the endpoint's signing secret>
CYEX_TV_STRIPE_MONTHLY_PRICE_ID=price_1UrhBW1TSu8tzEtNFz7l2YOC
CYEX_TV_STRIPE_YEARLY_PRICE_ID=price_1UrhCo1TSu8tzEtNmXYxJGkh
CYEX_TV_STRIPE_GIFT_MONTH_PRICE_ID=price_1UrhDa1TSu8tzEtNovOqPQsM
CYEX_TV_STRIPE_GIFT_YEAR_PRICE_ID=price_1UrhEB1TSu8tzEtN15qOc0xP
```

6. To switch, set `CYEX_TV_PAYMENT_PROVIDER=stripe` for both and redeploy (the api
   doesn't start without the key and the webhook secret from step 5). Keep every
   `CYEX_TV_POLAR_…` line for as long as anyone renews there. To switch back, set `polar`.

After the switch, people who still pay through Polar see "Move my subscription" on their
subscription page (ADR 0105). To see who is left: `SELECT count(*) FROM polar_subscriptions WHERE
provider = 'polar' AND status IN ('active', 'trialing', 'past_due', 'unpaid', 'incomplete')`.
Close Polar only when that is 0 and its last payout has arrived.

Try each of these in the sandbox before the live switch. The first three aren't promised by
Stripe's documentation and were only tested against a fake Stripe:

- a shop item (its price is sent with the checkout, not read from the catalogue),
- switching a subscription from monthly to yearly, and taking the switch back,
- a trial from a code with days,
- subscription days from a shop item for someone who already pays (ADR 0117): give an item 7 days
  on `/admin/shop/items`, buy it with a subscribed account, wait a few minutes. The subscription in
  Stripe has to show a trial that ends 7 days after the old payment date, with no payment taken, and
  the site the same date. Refund the order: the date goes back. If Stripe refuses, `/admin/audit`
  has `shop.charge_move_refused` with the reason; nobody loses days, they come after the payment.
  Look at the mail Link sends about it, too. No new webhook event is needed,
- subscribing, cancelling, resuming and "Manage billing",
- a gift, a cart, a refund of one cart line, and a full refund from the admin pages,
- the look of the checkout page: dark, readable, with the icon,
- the receipt: check which name and address it shows.
