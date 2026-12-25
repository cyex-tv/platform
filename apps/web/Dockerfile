# The cyex.tv website (PLAN.md Phase 9): SvelteKit's Node build, run as a non-root user.
#   docker build -f apps/web/Dockerfile -t cyex-tv-web .   (from the repository root)
# Configuration at run time: PUBLIC_API_URL (default https://api.cyex.tv), ORIGIN (the site's own
# URL, https://cyex.tv in production), PORT (3000), API_INTERNAL_URL (where the pages rendered here
# reach the API, http://api:8080 in production; PUBLIC_API_URL when unset). No secrets; the site holds none.
# The Content-Security-Policy is fixed at build time and allows the API origin PUBLIC_API_URL has
# then: for an API other than https://api.cyex.tv, also pass --build-arg PUBLIC_API_URL=<origin>,
# and for pictures served from somewhere other than https://cdn.cyex.tv, --build-arg PUBLIC_CDN_URL=<url>
# (offline screens from somewhere other than https://media.cyex.tv: --build-arg PUBLIC_MEDIA_URL=<url>).

FROM node:22-bookworm-slim AS build
WORKDIR /repo/apps/web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN --mount=type=cache,id=cyextv-npm,target=/root/.npm npm ci --no-audit --no-fund
# Panchang (landing headlines) is fetched here, not stored in the repo: see scripts/fetch-fonts.mjs.
# Before the app's sources, so the download stays cached and a deploy doesn't fetch it again.
COPY apps/web/scripts/fetch-fonts.mjs scripts/fetch-fonts.mjs
RUN npm run fonts
# The API docs page is built from these two files (they sit two levels above the app).
COPY openapi /repo/openapi
COPY schema /repo/schema
COPY apps/web ./
ARG PUBLIC_API_URL=
ARG PUBLIC_CDN_URL=
ARG PUBLIC_MEDIA_URL=
RUN npm run build && npm prune --omit=dev --ignore-scripts --no-audit --no-fund

FROM node:22-bookworm-slim AS web
WORKDIR /app
ENV NODE_ENV=production PORT=3000 HOST=0.0.0.0
# adapter-node bundles the app's code; package.json says it's an ES module.
COPY --from=build /repo/apps/web/build ./build
COPY --from=build /repo/apps/web/package.json ./package.json
COPY --from=build /repo/apps/web/node_modules ./node_modules
COPY --from=build /repo/apps/web/cards ./cards
COPY --from=build /repo/apps/web/static/fonts/geist-latin-wght-normal.woff2 /repo/apps/web/static/fonts/Geist-OFL.txt ./static/fonts/
RUN install -d -o node -g node -m 700 /app/.card-cache
USER node
# Exercise the native renderer on the runtime image with no remote assets.
RUN node --input-type=module -e "import { compose } from './cards/render.mjs'; await compose({ kind:'profile', name:'cyex', roles:[], links:[], total:'0' }, {})"
EXPOSE 3000
# A page that needs no API call, so the check doesn't load the API every 15 s.
HEALTHCHECK --interval=15s --timeout=3s --retries=3 \
    CMD node -e "fetch('http://127.0.0.1:3000/developers').then(r => process.exit(r.ok ? 0 : 1), () => process.exit(1))"
CMD ["node", "build"]
