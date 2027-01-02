// The dev mock (dev/mock-api.mjs) must answer the site's GraphQL operations in the real API's shape.
// The schema is the committed schema/schema.graphql (generated from the Rust API; CI checks it is
// current) and the REST answers are checked against openapi/openapi.json. The operations are read
// from the site's own query files, not copied. One assertion at the end lists everything that differs.
import { spawn, type ChildProcess } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  buildSchema,
  execute,
  getNamedType,
  isEnumType,
  isInputObjectType,
  isListType,
  isNonNullType,
  parse,
  validate,
  Kind,
  type DocumentNode,
  type GraphQLInputType,
  type GraphQLSchema,
  type SelectionSetNode,
  type VariableDefinitionNode,
  typeFromAST,
} from 'graphql';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = resolve(HERE, '../..');
const ROOT = resolve(WEB, '../..');
const schema: GraphQLSchema = buildSchema(readFileSync(resolve(ROOT, 'schema/schema.graphql'), 'utf8'));
const openapi = JSON.parse(readFileSync(resolve(ROOT, 'openapi/openapi.json'), 'utf8'));

// ---- The site's operations, read from its source ------------------------------------------------
const SOURCES = [
  ...readdirSync(resolve(WEB, 'src/lib/queries')).filter((f) => f !== 'index.ts').sort().map((f) => `src/lib/queries/${f}`),
  'src/lib/paint-studio/queries.ts',
];
const fragments = new Map<string, string>();
const operations: { name: string; kind: string; text: string; file: string }[] = [];
for (const file of SOURCES) {
  const src = readFileSync(resolve(WEB, file), 'utf8');
  for (const m of src.matchAll(/graphql\(`([\s\S]*?)`\)/g)) {
    const head = m[1].match(/^\s*(query|mutation|subscription|fragment)\s+(\w+)/);
    if (!head) throw new Error(`${file}: a graphql() call is not a named operation or fragment`);
    if (head[1] === 'fragment') fragments.set(head[2], m[1]);
    else operations.push({ name: head[2], kind: head[1], text: m[1], file });
  }
}
function withFragments(text: string): string {
  const used = new Set<string>();
  const queue = [text];
  while (queue.length) {
    for (const f of queue.pop()!.matchAll(/\.\.\.\s*(\w+)/g)) {
      if (f[1] === 'on' || used.has(f[1])) continue;
      used.add(f[1]);
      const body = fragments.get(f[1]);
      if (body) queue.push(body);
    }
  }
  return [text, ...[...used].map((n) => fragments.get(n) ?? `# missing fragment ${n}`)].join('\n');
}

// ---- Mock process ---------------------------------------------------------------------------------
let child: ChildProcess | null = null;
let base = '';
const COOKIE = 'mock_session=1; mock_admin=1';

function freePort(from: number, to: number): Promise<number> {
  return new Promise((ok, fail) => {
    const tryPort = (p: number) => {
      if (p > to) return fail(new Error('no free port'));
      const s = createServer();
      s.once('error', () => tryPort(p + 1));
      s.listen(p, '127.0.0.1', () => s.close(() => ok(p)));
    };
    tryPort(from);
  });
}
async function startMock(): Promise<{ base: string; proc: ChildProcess }> {
  const port = await freePort(9341, 9349);
  const proc = spawn(process.execPath, ['dev/mock-api.mjs'], {
    cwd: WEB,
    env: { ...process.env, PORT: String(port), MOCK_ADMIN: '1', SITE_ORIGIN: 'http://localhost:5173', MOCK_TWITCH_CHANNEL: '700000001', MOCK_TWITCH_USER: '700000002', MOCK_SUBSCRIPTION: 'active', MOCK_MOVE: '1', MOCK_RUN_MS: '1' },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  await new Promise<void>((ok, fail) => {
    const t = setTimeout(() => fail(new Error('the mock did not start')), 15000);
    proc.stdout!.on('data', (d) => {
      if (String(d).includes('mock api on')) {
        clearTimeout(t);
        ok();
      }
    });
    proc.once('exit', () => fail(new Error('the mock exited')));
  });
  return { base: `http://localhost:${port}`, proc };
}

async function gql(query: string, variables: Record<string, unknown>, cookie = COOKIE) {
  const res = await fetch(`${base}/v1/gql`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', cookie },
    body: JSON.stringify({ query, variables }),
  });
  return (await res.json()) as { data?: Record<string, unknown> | null; errors?: { message: string; extensions?: { code?: string } }[] };
}

// ---- Variables ------------------------------------------------------------------------------------
type Ctx = Record<string, any>;
const ctx: Ctx = {};
const GOAL_INPUT = (badgeId: string, needed: number) => ({ giftsNeeded: needed, countsFrom: '2026-11-25T00:00:00.000Z', countsUntil: '2026-12-20T00:00:00.000Z', note: 'Conformance', items: [{ kind: 'BADGE', id: badgeId }] });

function pick(obj: any, path: string): any {
  return path.split('.').reduce((o, k) => (o == null ? o : o[k]), obj);
}

function stringFor(name: string): string {
  const n = name.toLowerCase();
  if (/(^|_)(since|until|before)$|at$/.test(n)) return '2026-11-10T12:00:00.000Z';
  if (n === 'login') return 'lumen_fox';
  if (n === 'query' || n === 'q') return 'cat';
  if (n === 'code') return 'MOCK-0000-0000';
  if (n === 'confirm') return 'delete my account';
  if (n === 'color') return '#336699';
  if (n === 'name' || n === 'title') return 'MockName';
  if (n === 'tooltip') return 'A mock tooltip';
  if (n === 'host') return 'https://cdn.example.test/x';
  if (n === 'reason' || n === 'note' || n === 'body' || n === 'description') return 'A mock reason';
  if (n === 'owner') return ctx.otherAccount ?? '01JD8X0000000000000000OAK1';
  if (n === 'targetkind') return 'emote';
  if (n === 'action') return 'emote.approved';
  if (n === 'currency') return 'USD';
  if (n === 'email') return 'mock@example.test';
  if (n === 'sha256') return 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';
  return 'mock';
}
function idFor(name: string): string | undefined {
  const n = name.toLowerCase();
  const map: Record<string, string | undefined> = {
    emoteid: ctx.emoteId,
    setid: ctx.setId,
    accountid: ctx.otherAccount,
    toaccountid: ctx.otherAccount,
    ownerid: undefined,
    roleid: ctx.roleId,
    badgeid: ctx.badgeId,
    paintid: ctx.paintId,
    imageid: ctx.imageId,
    itemid: ctx.itemId,
    cosmeticid: ctx.badgeId,
    owner: ctx.otherAccount,
  };
  if (n in map) return map[n];
  return undefined;
}

function valueFor(type: GraphQLInputType, name: string, depth = 0): unknown {
  if (isNonNullType(type)) return valueFor(type.ofType, name, depth);
  if (isListType(type)) return [valueFor(type.ofType, name, depth)];
  const named = getNamedType(type);
  if (isEnumType(named)) return named.getValues()[0].name;
  if (isInputObjectType(named)) {
    if (depth > 3) return {};
    const out: Record<string, unknown> = {};
    for (const [k, f] of Object.entries(named.getFields())) {
      if (isNonNullType(f.type)) out[k] = valueFor(f.type, k, depth + 1);
    }
    return out;
  }
  switch (named.name) {
    case 'Int':
      return /per_?page|limit/i.test(name) ? 5 : /page/i.test(name) ? 1 : /price|amount|cents|count|max|uses|days/i.test(name) ? 100 : 1;
    case 'Float':
      return 0.5;
    case 'Boolean':
      return false;
    default: {
      const id = idFor(name);
      return id ?? stringFor(name);
    }
  }
}

// The mock's seeded webhooks (dev/mock/signed-in/developers.mjs): one to use, one to delete.
// Per-operation variables where the generic guess is not enough (the mock is a stateful fake).
const OVERRIDES: Record<string, (c: Ctx) => Record<string, unknown>> = {
  Search: () => ({ query: 'cat' }),
  // The defaults (ADR 0070): every number has its own range, and some hang on others.
  EmoteSlotPreview: () => ({ input: { base: 1500, step: 100, max: 3000 } }),
  SetEmoteSlotSettings: () => ({ input: { base: 1000, step: 50, max: 2500 } }),
  SetStandingSettings: () => ({
    input: { threshold: 100, floor: -50, decayFloor: 0, deniedPenalty: 3, removedPenalty: 10, decayPoints: 10, decayDays: 30, step1Points: 1, step1UpTo: 10, step2Points: 2, step2UpTo: 20, step3Points: 3, seasonalMinPoints: 0 },
  }),
  // A real script id (ADR 0071): switching one off, the rest stay on.
  SetNameScripts: () => ({ blocked: ['arabic'] }),
  SavePlannerTask: () => ({ input: { title: 'Release notes', notes: '', status: 'todo', milestone: 'Launch', assigneeName: 'Alex' } }),
  DeletePlannerTask: () => ({ id: 'sample', revision: 1 }),
  SetActiveGlobalSet: (c) => ({ id: c.globalSetId }),
  ScheduleGlobalSet: (c) => ({ id: c.globalSetId, startsAt: '2099-01-01T12:00:00.000Z', endsAt: '2099-01-02T12:00:00.000Z' }),
  FindPeople: () => ({ query: 'lumen' }),
  Emote: (c) => ({ id: c.emoteId }),
  EmoteTrending: (c) => ({ id: c.emoteId }),
  EmoteChannels: (c) => ({ id: c.emoteId }),
  EmoteChannelUses: (c) => ({ id: c.emoteId }),
  EmoteLifecycle: (c) => ({ emoteId: c.emoteId }),
  RestoreEmote: () => ({ id: '01JDDE7E7ED00000000000000A' }),
  PublicAccount: (c) => ({ id: c.otherAccount }),
  Set: (c) => ({ id: c.setId }),
  PublicSet: (c) => ({ id: c.setId }),
  EditSet: (c) => ({ id: c.setId }),
  SetEditors: (c) => ({ id: c.setId }),
  SetNameClashes: (c) => ({ id: c.setId }),
  ClaimEvent: () => ({ eventId: '01JD8XEVT000000000000000001' }),
  // The staff events (dev/mock/admin-events.mjs): the live one with holders, and the draft to delete.
  AdminEvent: () => ({ slug: '01JD8XEVA00000000000000001' }),
  CreateEvent: () => ({ input: { title: 'Conformance event', slug: 'conformance-event', capacity: 10 } }),
  UpdateEvent: () => ({ id: '01JD8XEVA00000000000000001', input: { title: 'Winter fest renamed', description: 'Changed.' } }),
  DeleteEvent: () => ({ id: '01JD8XEVA00000000000000002' }),
  GrantEventSet: (c) => ({ eventId: '01JD8XEVA00000000000000001', accountId: c.otherAccount }),
  GrantEventSetList: () => ({ eventId: '01JD8XEVA00000000000000001', input: { platform: 'TWITCH', users: ['pixelmoth', 'nobody_here'] } }),
  RevokeEventSet: (c) => ({ eventId: '01JD8XEVA00000000000000001', accountId: c.otherAccount }),
  RevokeEventEverything: (c) => ({ eventId: '01JD8XEVA00000000000000001', accountId: c.otherAccount }),
  EventHolders: () => ({ eventId: '01JD8XEVA00000000000000001', page: 1, perPage: 5 }),
  CloneSet: (c) => ({ id: c.setId, name: 'Cloned mock set', visibility: 'LISTED' }),
  UpdateEmote: (c) => ({ id: c.myEmoteId, input: { name: 'MockRenamed', tags: ['cat'], zeroWidth: false } }),
  SetEmoteFlags: (c) => ({ id: c.emoteId, input: { visibility: 'PUBLIC', zeroWidth: false } }),
  DeleteEmote: (c) => ({ id: c.deletableEmoteId }),
  CreateSet: () => ({ input: { name: 'Mock set', kind: 'CHANNEL', visibility: 'UNLISTED' } }),
  UpdateSet: (c) => ({ id: c.setId, input: { name: 'Mock set renamed' } }),
  DeleteSet: (c) => ({ id: c.deletableSetId }),
  AddSetEmote: (c) => ({ setId: c.setId, emoteId: c.emoteId, input: { name: 'MockAlias' } }),
  UpdateSetEmote: (c) => ({ setId: c.setId, emoteId: c.emoteId, input: { name: 'MockAlias2' } }),
  RemoveSetEmote: (c) => ({ setId: c.setId, emoteId: c.emoteId }),
  RemoveSetEditor: (c) => ({ setId: c.setId, accountId: c.otherAccount }),
  ChannelWebhooks: (c) => ({ platform: c.channelPlatform, id: c.channelId }),
  ChannelSetSchedules: (c) => ({ platform: c.channelPlatform, id: c.channelId }),
  AddSetSchedule: (c) => ({ platform: c.channelPlatform, id: c.channelId, input: { setId: c.setId, kind: 'WEEKLY', timeZone: 'Europe/Berlin', days: [1, 2, 3, 4, 5, 6, 7], startTime: '23:00', endTime: '07:00' } }),
  // The Main set's two themes (dev/mock/set-themes.mjs): Christmas, and one of the owner's own to delete.
  SetThemes: (c) => ({ setId: c.setId }),
  SetThemeSlots: () => ({ themeId: '01JD8XTHM00000000000000001' }),
  CreateSetTheme: (c) => ({ setId: c.setId, name: 'Mock theme' }),
  UpdateSetTheme: () => ({ id: '01JD8XTHM00000000000000001', automatic: false, timeZone: 'Europe/Berlin' }),
  SwitchSetTheme: (c) => ({ setId: c.setId, themeId: '01JD8XTHM00000000000000001', untilSeasonEnds: false }),
  PickSetThemeVersion: (c) => ({ themeId: '01JD8XTHM00000000000000001', name: c.themeSlot, emoteId: null }),
  DeleteSetTheme: () => ({ id: '01JD8XTHM00000000000000002' }),
  RemoveSetSchedule: (c) => ({ platform: c.channelPlatform, id: c.channelId, scheduleId: '01JDSCHED00000000000000000Z' }),
  CreateWebhook: (c) => ({ platform: c.channelPlatform, id: c.channelId, input: { url: 'https://hooks.example.com/mock', events: ['SET_EMOTE_ADDED'] } }),
  UpdateWebhook: () => ({ id: '01JDEVH00K00000000000000A1', input: { enabled: true } }),
  RotateWebhookSecret: () => ({ id: '01JDEVH00K00000000000000A1' }),
  TestWebhook: () => ({ id: '01JDEVH00K00000000000000A1' }),
  WebhookDeliveries: () => ({ id: '01JDEVH00K00000000000000A1' }),
  DeleteWebhook: () => ({ id: '01JDEVH00K00000000000000A2' }),
  CreateApiKey: () => ({ name: 'mock bot' }),
  RevealIssuedToken: () => ({ id: '952978523096800002' }),
  RevokeIssuedToken: () => ({ id: '952978523096800002' }),
  AccountIssuedTokens: (c) => ({ accountId: c.otherAccount }),
  CreateIssuedToken: (c) => ({ accountId: c.otherAccount, input: { name: 'Mock bot' } }),
  DeleteIssuedToken: () => ({ id: '952978523096800003' }),
  CreateApp: () => ({ input: { name: 'Mock app', scopes: ['sets.emotes'], deviceSignIn: true } }),
  UpdateApp: () => ({ id: '01JDEV00000000000000000002', input: { name: 'Mock app', scopes: ['sets.emotes'], deviceSignIn: true } }),
  UpdateChannel: (c) => ({ platform: c.channelPlatform, id: c.channelId, input: { allowPersonalEmotes: true } }),
  AddAccountEditor: (c) => ({ input: { accountId: c.otherAccount, permissions: ['EMOTE_UPLOAD'] } }),
  UpdateAccountEditor: (c) => ({ accountId: c.otherAccount, permissions: ['EMOTE_UPLOAD'] }),
  RemoveAccountEditor: (c) => ({ accountId: c.otherAccount }),
  SetDisplayPlatform: () => ({ platform: 'TWITCH' }),
  Unlink: () => ({ platform: 'KICK' }),
  MarkRead: (c) => ({ ids: c.noteId ? [c.noteId] : [] }),
  RevokeSession: (c) => ({ id: c.otherSessionId }),
  DeleteAccount: () => ({ confirm: 'lumen_fox' }),
  Approve: (c) => ({ id: c.pendingEmoteId, visibility: 'PUBLIC' }),
  RequeueEmotes: (c) => ({ ids: [c.pendingEmoteId] }),
  // The queues' call (only what is still pending) and the edit dialog's (changes a decision made).
  ReviewApprovals: (c) => ({ ids: [c.pendingEmoteId3], input: { publicListing: 'APPROVE', personalUse: 'APPROVE' } }),
  EmoteReviewApprovals: (c) => ({ ids: [c.emoteId], input: { personalUse: 'APPROVE', onlyPending: false } }),
  Reject: (c) => ({ id: c.pendingEmoteId2, reason: 'A mock reason' }),
  EmoteHistory: (c) => ({ emoteId: c.emoteId }),
  EmoteNotes: (c) => ({ emoteId: c.emoteId }),
  AddEmoteNote: (c) => ({ emoteId: c.emoteId, body: 'A mock note' }),
  DeleteEmoteNote: (c) => ({ id: c.emoteNoteId }),
  ResolveReport: (c) => ({ id: c.reportId, action: 'DISMISS', note: 'A mock note' }),
  CreateRole: () => ({ input: { name: 'Mock role', position: 5, permissions: [] } }),
  UpdateRole: (c) => ({ id: c.newRoleId, input: { name: 'Mock role 2' } }),
  SetRoleLocked: (c) => ({ id: c.newRoleId, locked: true }),
  DeleteRole: (c) => ({ id: c.newRoleId }),
  RoleLimits: (c) => ({ id: c.roleId }),
  SetRoleLimits: (c) => ({ id: c.roleId, limits: [{ key: 'pending_emotes', value: 40 }] }),
  User: () => ({ platform: 'TWITCH', login: 'quietoak' }),
  Channel: () => ({ platform: 'TWITCH', login: 'quietoak' }),
  UserDetails: (c) => ({ accountId: c.otherAccount, status: true, roles: true }),
  PlaceRestriction: (c) => ({ accountId: c.otherAccount, input: { kind: 'UPLOADS', reason: 'A mock reason' } }),
  LiftRestriction: (c) => ({ accountId: c.otherAccount, kind: 'UPLOADS', reason: 'A mock reason' }),
  AssignRole: (c) => ({ accountId: c.otherAccount, roleId: c.roleId }),
  UnassignRole: (c) => ({ accountId: c.otherAccount, roleId: c.roleId }),
  Audit: () => ({ limit: 5 }),
  ReportEmote: (c) => ({ id: c.emoteId, reason: 'A mock reason' }),
  // An account that shows a custom picture and that no other operation here removes it from.
  ReportPicture: () => ({ accountId: '01JD8X0000000000000000NORA', reason: 'A mock reason' }),
  SearchByOwner: (c) => ({ owner: c.otherAccount, page: 1, perPage: 5, sort: 'NEW' }),
  EmoteMergePreview: (c) => ({ id: c.mergeSourceId, intoId: c.emoteId }),
  MergeEmote: (c) => ({ id: c.mergeSourceId, intoId: c.emoteId }),
  RequestEmoteListing: (c) => ({ id: c.keptEmoteId }),
  TransferEmote: (c) => ({ id: c.myEmoteId, toAccountId: c.editorAccount ?? c.meId }),
  EmoteTransferRequests: () => ({}),
  AcceptEmoteTransfer: (c) => ({ id: c.transferId }),
  DeclineEmoteTransfer: (c) => ({ id: c.transferId }),
  CancelEmoteTransfer: (c) => ({ id: c.transferId }),
  UserCosmetics: (c) => ({ platform: 'TWITCH', userIds: [c.otherPlatformId ?? '1'] }),
  AccountCosmetics: (c) => ({ accountIds: [c.otherAccount] }),
  MyCosmetics: () => ({}),
  SelectBadge: (c) => ({ badgeId: c.badgeId }),
  SelectPaint: (c) => ({ paintId: c.paintId }),
  SelectFont: () => ({ fontId: '' }),
  // cyex deck cosmetics (ADR 0064): the mock account's own Twitch ID (dev/mock/account.mjs).
  MyDeckCosmetics: () => ({ twitchId: '141981764' }),
  PickDeckBadge: () => ({ twitchId: '141981764', badge: 'supporter' }),
  CosmeticImage: (c) => ({ id: c.imageId }),
  RemakeCosmeticImage: (c) => ({ id: c.imageId }),
  StudioCosmeticImage: (c) => ({ id: c.imageId }),
  StudioSaveHistory: () => ({ history: '[{"seed":1}]' }),
  Entitlements: () => ({ kind: 'BADGE', page: 1, perPage: 5 }),
  // Profile pictures (ADR 0051): switch to the second, delete the oldest.
  SetAvatar: (c) => ({ id: c.avatarIds?.[1] ?? null }),
  DeleteAvatar: (c) => ({ id: c.avatarIds?.at(-1) }),
  // Offline screens (ADR 0093): the same.
  SetOfflineScreen: (c) => ({ id: c.offlineIds?.[1] ?? null }),
  DeleteOfflineScreen: (c) => ({ id: c.offlineIds?.at(-1) }),
  RestrictOfflineScreenUploads: (c) => ({ accountId: c.otherAccount, reason: 'A mock reason', until: '2099-01-01T12:00:00.000Z', removeCurrent: false }),
  RestrictAvatarUploads: (c) => ({ accountId: c.otherAccount, reason: 'A mock reason', until: '2099-01-01T12:00:00.000Z', removeCurrent: false }),
  CreateBadge: (c) => ({ input: { name: 'Conformance badge', tooltip: 'A mock tooltip', imageId: c.imageId } }),
  UpdateBadge: (c) => ({ id: c.newBadgeId, input: { name: 'Conformance badge 2' } }),
  DeleteBadge: (c) => ({ id: c.newBadgeId }),
  DeletePaint: (c) => ({ id: c.newPaintId }),
  StudioCreatePaint: () => ({ input: PAINT_INPUT('Conformance paint') }),
  StudioUpdatePaint: (c) => ({ id: c.newPaintId, input: PAINT_INPUT('Conformance paint 2') }),
  GrantCosmetic: (c) => ({ input: { accountId: c.otherAccount, kind: 'BADGE', cosmeticId: c.badgeId, reason: 'A mock reason' } }),
  RevokeCosmetic: (c) => ({ accountId: c.otherAccount, kind: 'BADGE', cosmeticId: c.badgeId, reason: 'A mock reason' }),
  AccountRoles: (c) => ({ accountId: c.otherAccount }),
  AccountEditors: () => ({}),
  AccountSets: (c) => ({ accountId: c.otherAccount }),
  AccountActivity: (c) => ({ accountId: c.otherAccount, limit: 5 }),
  EmoteActivity: (c) => ({ emoteId: c.emoteId, limit: 5 }),
  ActivityTopActors: (c) => ({ accountId: c.otherAccount, limit: 5 }),
  AuditTopPeople: () => ({ by: 'ACTOR', limit: 5 }),
  OrderTopBuyers: () => ({ limit: 5 }),
  ReviewTopUploaders: () => ({ limit: 5 }),
  EntitlementTopHolders: () => ({ limit: 5 }),
  ShopItem: (c) => ({ id: c.itemId }),
  StartCheckout: (c) => ({ itemId: c.lastItemId }),
  StartCartCheckout: (c) => ({ lines: [...(c.cartItemIds as string[]).map((itemId) => ({ itemId })), { itemId: (c.cartItemIds as string[])[1], recipientId: c.editorAccount ?? c.otherAccount }] }),
  CartGiftCheck: (c) => ({ lines: [{ itemId: (c.cartItemIds as string[])[1], recipientId: c.editorAccount ?? c.otherAccount }] }),
  Order: (c) => ({ id: c.orderId }),
  RedeemCode: (c) => ({ code: c.code ?? 'MOCK-0000-0000' }),
  CreateShopItem: (c) => ({ input: { name: 'Conformance item', priceCents: 500, badgeIds: [c.badgeId] } }),
  // Pause and the shop banner (ADR 0076): left open, so the checkouts above and below still run.
  SetShopPaused: () => ({ paused: false }),
  SetShopBanner: () => ({ input: { text: 'Conformance banner', linkUrl: '/shop', tone: 'WARNING' } }),
  UpdateShopItem: (c) => ({ id: c.newItemId, input: { name: 'Conformance item 2', priceCents: 600, badgeIds: [c.badgeId] } }),
  ArrangeShopItems: (c) => ({ ids: [c.newItemId] }),
  SaveShopLayout: (c) => ({ input: { version: 0, rest: 'GRID', order: [c.newItemId], rows: [{ height: 'MEDIUM', blocks: [{ width: 100, columns: 1, itemIds: [c.newItemId] }] }] } }),
  DeleteShopItem: (c) => ({ id: c.newItemId }),
  AdminOrders: () => ({ page: 1, perPage: 5 }),
  RefundOrder: (c) => ({ id: c.orderId, reason: 'A mock reason' }),
  RefundOrderLine: (c) => ({ orderId: c.cartOrderId, lineId: c.cartLineId, reason: 'A mock reason' }),
  CodeBatches: () => ({ page: 1, perPage: 5 }),
  CreateCodeBatch: (c) => ({ input: { count: 2, prefix: 'TEST', usesPerCode: 1, badgeIds: [c.newBadgeId], name: 'Conformance batch' } }),
  DisableCodeBatch: (c) => ({ id: c.batchId }),
  DeleteCodeBatch: (c) => ({ id: c.disabledBatchId }),
  EnableCodeBatch: (c) => ({ id: c.batchId }),
  CodeBatch: (c) => ({ id: c.batchId }),
  RedeemCodes: (c) => ({ batchId: c.batchId, page: 1, perPage: 5 }),
  CodeRedemptions: (c) => ({ batchId: c.batchId, page: 1, perPage: 5 }),
  RevealRedeemCodes: (c) => ({ batchId: c.batchId, page: 1, perPage: 5 }),
  SetRedeemCodeDisabled: (c) => ({ id: c.redeemCodeId, disabled: false }),
  // Subscriber rewards (ADR 0050): a step over the badge the earlier operations made.
  // Event gift goals (dev/mock/admin-events.mjs): the live staff event has two goals already (3 and 10 gifts).
  EventGiftGoals: () => ({ eventId: '01JD8XEVA00000000000000001' }),
  CreateEventGiftGoal: (c) => ({ eventId: '01JD8XEVA00000000000000001', input: GOAL_INPUT(c.badgeId, 5) }),
  UpdateEventGiftGoal: (c) => ({ id: c.newGoalId, input: GOAL_INPUT(c.badgeId, 6) }),
  DeleteEventGiftGoal: (c) => ({ id: c.newGoalId }),
  MyEventGiftProgress: () => ({ eventId: '01JD8XEVT000000000000000001' }),
  SubscriberRewardPreview: (c) => ({ minMonths: 3, items: [{ kind: 'BADGE', id: c.badgeId }] }),
  CreateSubscriberReward: (c) => ({ input: { minMonths: 7, items: [{ kind: 'BADGE', id: c.newBadgeId }], launch: 'DRAFT' } }),
  UpdateSubscriberReward: (c) => ({ id: c.newRewardId, input: { minMonths: 7, note: 'Conformance', items: [{ kind: 'BADGE', id: c.newBadgeId }] } }),
  PushSubscriberReward: (c) => ({ id: c.newRewardId }),
  DeleteSubscriberReward: (c) => ({ id: c.newRewardId }),
  // Drop windows and campaigns (ADR 0056): end the sample welcome step; campaigns made here or seeded.
  EndSubscriberReward: () => ({ id: '01JD8XSRW00000000000000001' }),
  SetSubscriberRewardItemHidden: () => ({ rewardId: '01JD8XSRW00000000000000001', kind: 'BADGE', cosmeticId: '01JD8XBDG000000000000000001', hidden: false }),
  CreateCampaign: () => ({ input: { name: 'Conformance campaign', title: 'A mock title', trigger: 'EMOTE_IMPORT', trialDays: 30, autoRenew: false, enabled: false } }),
  UpdateCampaign: (c) => ({ id: c.newCampaignId, input: { name: 'Conformance campaign 2', title: 'A mock title', trigger: 'EMOTE_IMPORT', trialDays: 14 } }),
  DeleteCampaign: (c) => ({ id: c.newCampaignId }),
  ClaimCampaignOffer: (c) => ({ campaignId: c.campaignId }),
  DismissCampaignOffer: (c) => ({ campaignId: c.campaignId }),
  // Campaign trigger rules (ADR 0060): one rule imported, switched and deleted here; the seeded one is checked.
  ValidateCampaignRule: () => ({ json: RULE_JSON }),
  ImportCampaignRule: () => ({ json: RULE_JSON }),
  SetCampaignRuleEnabled: () => ({ id: 'conformance', enabled: true }),
  DeleteCampaignRule: () => ({ id: 'conformance' }),
  SetCosmeticRequiresSubscription: (c) => ({ kind: 'PAINT', id: c.paintId, required: false }),
  CreateAnnouncement: () => ({ input: { kind: 'CAMPAIGN', text: 'Conformance announcement', linkUrl: '/shop' } }),
  UpdateAnnouncement: (c) => ({ id: c.announcementId, input: { kind: 'INFO', text: 'Conformance announcement 2' } }),
  EndAnnouncement: (c) => ({ id: c.announcementId }),
  SendStaffMessage: (c) => ({ input: { accountIds: ['01JD8X0000000000000000MEME'], tone: 'INFO', types: ['BANNER', 'POPUP'], title: 'Conformance message', text: 'Conformance text', showSender: true } }),
  StaffMessages: () => ({}),
  StaffMessageRecipients: (c) => ({ id: c.staffMessageId }),
  CloseStaffMessage: (c) => ({ id: c.staffMessageId, place: 'BANNER' }),
  WithdrawStaffMessage: (c) => ({ id: c.staffMessageId }),
  PublicRestriction: (c) => ({ accountId: c.otherAccount }),
  SetNotificationPrefs: () => ({ prefs: [{ kind: 'cosmetic.granted', notify: true, toast: false }] }),
  QuickSearch: () => ({ query: 'cat' }),
  StaffNotes: (c) => ({ accountId: c.otherAccount }),
  AddStaffNote: (c) => ({ accountId: c.otherAccount, body: 'A mock note' }),
  DeleteStaffNote: (c) => ({ id: c.staffNoteId }),
  AccountSessions: (c) => ({ accountId: c.otherAccount }),
  AccountSubscriptions: (c) => ({ accountId: c.otherAccount }),
  AccountSubscriptionPayments: (c) => ({ accountId: c.otherAccount }),
  // Gifts (ADR 0053): a buyer who is someone else; the refund names a paid gift the mock seeds for that account.
  StartGiftCheckout: (c) => ({ recipientId: c.otherAccount, kind: 'MONTH', anonymous: true }),
  RefundSubscriptionPayment: (c) => ({ polarOrderId: `mockord-${c.otherAccount}-2`, reason: 'A mock reason' }),
  GrantSubscription: (c) => ({ accountId: c.otherAccount, days: 30, reason: 'A mock reason' }),
  AccountSubscriptionGifts: (c) => ({ accountId: c.otherAccount }),
  RefundSubscriptionGift: (c) => ({ giftId: `mockgift-${c.otherAccount}-1`, reason: 'A mock reason' }),
  EntitlementGraph: (c) => ({ accountId: c.otherAccount }),
  EntitlementHolders: (c) => ({ kind: 'BADGE', id: c.badgeId }),
  AccountProfile: (c) => ({ accountId: c.otherAccount }),
  AccountEmotes: (c) => ({ accountId: c.otherAccount, page: 1, perPage: 5 }),
  AccountReports: (c) => ({ accountId: c.otherAccount }),
  AdminAccount: (c) => ({ accountId: c.otherAccount }),
  AccountKarma: (c) => ({ accountId: c.otherAccount }),
  AccountKarmaHistory: (c) => ({ accountId: c.otherAccount, first: 20 }),
  MyKarmaHistory: () => ({ first: 20 }),
  ResetAccountKarma: (c) => ({ accountId: c.otherAccount }),
  AccountRestrictions: (c) => ({ accountId: c.otherAccount }),
  AdminCounts: () => ({ review: true, reports: true, personal: true, bugs: true, screens: true }),
  // Bug reports (ADR 0062): the mock seeds eleven; one is filed (once: a second would be too soon) and one is changed.
  ReportBug: () => ({ input: { summary: 'Conformance bug', details: 'A mock reason', page: '/', client: 'Chrome 131 · Windows · 1920×1080 · dark · mouse' } }),
  BugReports: () => ({ page: 1, perPage: 5, filter: { statuses: ['OPEN', 'IN_PROGRESS'], assignee: 'me' } }),
  BugReport: () => ({ id: '9100000000000000001' }),
  RevokeDeveloperApp: () => ({ id: '9200000000000000003', reason: 'Conformance' }),
  RestoreDeveloperApp: () => ({ id: '9200000000000000003' }),
  SetDeveloperAppScopes: () => ({ id: '9200000000000000003', scopes: ['cosmetics.select'] }),
  UpdateBugReport: () => ({ id: '9100000000000000001', input: { status: 'IN_PROGRESS', priority: 'HIGH', assigneeId: '01JD8X0000000000000000MEME' } }),
  // Seasonal emotes (ADR 0063): the seeds are fixed (dev/mock/seasonal.mjs): links 1 to 3 are served, 4 (score 88) and 5 (52, two
  // moderators) wait, 9 is reported; seasons 1 and 2 are Christmas and Halloween (2026 is set for Halloween); emotes 30 to 44 are theirs.
  EmoteSeasonal: () => ({ id: seedEmote(30) }),
  SuggestSeasonalVersion: () => ({ input: { versionId: seedEmote(44), originalId: seedEmote(34), season: 'christmas' } }),
  ReportSeasonalLink: () => ({ id: seedLink(1), reason: 'A mock reason' }),
  SeasonalLink: () => ({ id: seedLink(4) }),
  ApproveSeasonalLink: () => ({ id: seedLink(4) }),
  RejectSeasonalLink: () => ({ id: seedLink(5), reason: 'A mock reason' }),
  UpdateSeasonalLink: () => ({ id: seedLink(7), input: { season: 'christmas' } }),
  KeepSeasonalLink: () => ({ id: seedLink(9) }),
  EmoteFamily: () => ({ emoteId: seedEmote(30) }),
  EmoteFamilySuggestions: () => ({ emoteId: seedEmote(30) }),
  AddEmoteFamilyMember: () => ({ emoteId: seedEmote(34), memberId: seedEmote(25) }),
  RemoveEmoteFamilyMember: () => ({ emoteId: seedEmote(25) }),
  MergeEmoteFamilies: () => ({ intoEmoteId: seedEmote(30), fromEmoteId: seedEmote(36) }),
  CreateSeason: () => ({ input: { key: 'conformance_day', name: 'Conformance day', defaultStart: '03-01', defaultEnd: '03-05' } }),
  UpdateSeason: () => ({ id: seedSeason(1), input: { name: 'Christmas time' } }),
  SetSeasonYear: () => ({ id: seedSeason(1), year: 2026, startsOn: '2026-12-01', endsOn: '2026-12-26' }),
  ClearSeasonYear: () => ({ id: seedSeason(2), year: 2026 }),
  DeleteSeason: () => ({ id: seedSeason(4) }),
  ShopCounts: () => ({ items: true, orders: true, codes: true }),
  ReviewQueue: () => ({ page: 1, perPage: 5 }),
  ReportQueue: () => ({ page: 1, perPage: 5 }),
  MyOrders: () => ({ page: 1, perPage: 5 }),
  ImportPreview: () => ({ provider: 'SEVEN_TV' }),
  StartImport: () => ({ input: { provider: 'FFZ' } }),
  ImportJob: () => ({ id: '01JDIMPORTJOB0000000000000' }),
  HideEmote: (c) => ({ id: c.emoteId }),
  UnhideEmote: (c) => ({ id: c.emoteId }),
  HideCreator: (c) => ({ accountId: c.otherAccount }),
  UnhideCreator: (c) => ({ accountId: c.otherAccount }),
};
const seedEmote = (n: number) => `01JD8X${String(n).padStart(20, '0')}`;
const seedLink = (n: number) => `01JD8XLNK${String(n).padStart(17, '0')}`;
const seedSeason = (n: number) => `01JD8XSSN${String(n).padStart(17, '0')}`;
const RULE_JSON = JSON.stringify({
  version: 1, id: 'conformance', name: 'Conformance rule', event: 'emotes.uploaded',
  when: [{ field: 'uploads_total', op: 'gte', value: 1 }], gives: { campaigns_with_trigger: 'emote_import' }, enabled: false,
});
const PAINT_INPUT = (name: string) => ({
  name,
  kind: 'LINEAR_GRADIENT',
  angle: 90,
  repeat: false,
  shape: 'CIRCLE',
  color: '#336699',
  stops: [
    { at: 0, color: '#336699' },
    { at: 1, color: '#993366' },
  ],
  shadows: [],
});

// Allowed to answer a GraphQL error, with the reason. Everything else must answer data.
const EXPECTED_ERRORS: Record<string, string> = {
  CancelEmoteTransfer: 'retired with transfer requests (ADR 0039): always 410 transfer_requests_retired, as the API',
  AcceptEmoteTransfer: 'retired with transfer requests (ADR 0039): always 410 transfer_requests_retired, as the API',
  DeclineEmoteTransfer: 'retired with transfer requests (ADR 0039): always 410 transfer_requests_retired, as the API',
  StartSubscriptionCheckout: 'the mock account already has a subscription (MOCK_SUBSCRIPTION=active): already_subscribed, as the API',
  ClaimCampaignOffer: 'the mock account imported nothing: campaign_not_eligible, as the API',
  RemoveSetSchedule: 'the placeholder names no schedule of the channel: not_found, as the API',
};

// ---- Checks ---------------------------------------------------------------------------------------
function responseKeys(set: SelectionSetNode, doc: DocumentNode, into = new Set<string>()): Set<string> {
  for (const s of set.selections) {
    if (s.kind === Kind.FIELD) into.add(s.alias?.value ?? s.name.value);
    else if (s.kind === Kind.INLINE_FRAGMENT) responseKeys(s.selectionSet, doc, into);
    else {
      const f = doc.definitions.find((d) => d.kind === Kind.FRAGMENT_DEFINITION && d.name.value === s.name.value);
      if (f && f.kind === Kind.FRAGMENT_DEFINITION) responseKeys(f.selectionSet, doc, into);
    }
  }
  return into;
}
function fieldSelections(set: SelectionSetNode, doc: DocumentNode, key: string): SelectionSetNode[] {
  const out: SelectionSetNode[] = [];
  for (const s of set.selections) {
    if (s.kind === Kind.FIELD) {
      if ((s.alias?.value ?? s.name.value) === key && s.selectionSet) out.push(s.selectionSet);
    } else if (s.kind === Kind.INLINE_FRAGMENT) out.push(...fieldSelections(s.selectionSet, doc, key));
    else {
      const f = doc.definitions.find((d) => d.kind === Kind.FRAGMENT_DEFINITION && d.name.value === s.name.value);
      if (f && f.kind === Kind.FRAGMENT_DEFINITION) out.push(...fieldSelections(f.selectionSet, doc, key));
    }
  }
  return out;
}
function extraKeys(value: unknown, sets: SelectionSetNode[], doc: DocumentNode, path: string, out: string[]) {
  if (Array.isArray(value)) {
    for (const v of value) extraKeys(v, sets, doc, `${path}[]`, out);
    return;
  }
  if (value === null || typeof value !== 'object' || !sets.length) return;
  const allowed = new Set<string>();
  for (const s of sets) responseKeys(s, doc, allowed);
  for (const [k, v] of Object.entries(value as object)) {
    if (k === '__typename') continue;
    if (!allowed.has(k)) {
      out.push(`${path}.${k}`);
      continue;
    }
    extraKeys(v, sets.flatMap((s) => fieldSelections(s, doc, k)), doc, `${path}.${k}`, out);
  }
}

function conformance(doc: DocumentNode, data: Record<string, unknown>, opName: string, vars: Record<string, unknown>): string[] {
  const problems: string[] = [];
  const result = execute({
    schema,
    document: doc,
    rootValue: data,
    contextValue: {},
    variableValues: vars,
    fieldResolver: (source: any, _args, _ctx, info) => (source == null ? null : source[info.path.key as string] ?? null),
  });
  const res = result as { errors?: readonly { message: string; path?: readonly (string | number)[] }[] };
  for (const e of res.errors ?? []) {
    // Variables are not needed to execute against fixed data; arguments are ignored by the resolver.
    problems.push(`${opName}: ${e.path?.join('.') ?? ''} ${e.message}`);
  }
  const op = doc.definitions.find((d) => d.kind === Kind.OPERATION_DEFINITION);
  if (op && op.kind === Kind.OPERATION_DEFINITION) {
    const extras: string[] = [];
    for (const [k, v] of Object.entries(data)) {
      const sets = fieldSelections(op.selectionSet, doc, k);
      if (!responseKeys(op.selectionSet, doc).has(k)) extras.push(k);
      else extraKeys(v, sets, doc, k, extras);
    }
    for (const x of extras) problems.push(`${opName}: mock-only key ${x}`);
  }
  return problems;
}

// ---- A small OpenAPI response checker --------------------------------------------------------------
function resolveRef(s: any): any {
  if (s?.$ref) {
    const name = s.$ref.replace('#/components/schemas/', '');
    return { ...openapi.components.schemas[name], __name: name };
  }
  return s;
}
function checkSchema(value: unknown, schemaIn: any, path: string, out: string[]) {
  const s = resolveRef(schemaIn);
  if (!s) return;
  if (s.allOf) {
    // Objects joined by allOf (a flattened `#[serde(flatten)]`, like the upload answers) are one object.
    const parts = s.allOf.map(resolveRef);
    if (parts.every((x: any) => x?.properties))
      return checkSchema(value, { type: 'object', properties: Object.assign({}, ...parts.map((x: any) => x.properties)), required: parts.flatMap((x: any) => x.required ?? []) }, path, out);
    return s.allOf.forEach((x: any) => checkSchema(value, x, path, out));
  }
  if (s.oneOf || s.anyOf) {
    const alts: any[] = s.oneOf ?? s.anyOf;
    const tries = alts.map((a) => {
      const errs: string[] = [];
      checkSchema(value, a, path, errs);
      return errs;
    });
    if (!tries.some((t) => !t.length)) out.push(`${path}: matches none of the alternatives (${tries[0]?.[0] ?? ''})`);
    return;
  }
  const types: string[] = Array.isArray(s.type) ? s.type : s.type ? [s.type] : [];
  if (value === null) {
    if (s.nullable || types.includes('null') || !types.length) return;
    return void out.push(`${path}: null where ${types.join('|')} is required`);
  }
  if (s.enum && !s.enum.includes(value)) out.push(`${path}: ${JSON.stringify(value)} is not one of ${s.enum.join(', ')}`);
  const kind = Array.isArray(value) ? 'array' : typeof value === 'number' ? (Number.isInteger(value) ? 'integer' : 'number') : typeof value;
  if (types.length && !types.some((t) => t === kind || (t === 'number' && kind === 'integer'))) {
    return void out.push(`${path}: is ${kind}, the API says ${types.join('|')}`);
  }
  if (Array.isArray(value)) value.forEach((v, i) => checkSchema(v, s.items, `${path}[${i}]`, out));
  else if (value && typeof value === 'object') {
    const props = s.properties ?? {};
    for (const r of s.required ?? []) if (!(r in (value as object))) out.push(`${path}.${r}: required, missing`);
    for (const [k, v] of Object.entries(value as object)) {
      if (k in props) checkSchema(v, props[k], `${path}.${k}`, out);
      else if (s.additionalProperties && typeof s.additionalProperties === 'object') checkSchema(v, s.additionalProperties, `${path}.${k}`, out);
      else if (s.additionalProperties !== true) out.push(`${path}.${k}: not in the API's schema`);
    }
  }
}
function checkResponse(method: string, p: string, status: number, body: unknown, label: string, out: string[]) {
  const op = openapi.paths[p]?.[method];
  const r = op?.responses?.[String(status)];
  if (!r) return void out.push(`${label}: the API documents no ${status} for ${method.toUpperCase()} ${p}`);
  const js = r.content?.['application/json']?.schema;
  if (js) checkSchema(body, js, label, out);
  else if (body !== undefined && body !== null && body !== '') out.push(`${label}: the API documents no body for ${status}`);
}

// ---- The run ---------------------------------------------------------------------------------------
const failures: string[] = [];
const stats = { validated: 0, executed: 0, rest: 0 };

beforeAll(async () => {
  const m = await startMock();
  base = m.base;
  child = m.proc;
}, 30000);
afterAll(() => {
  if (child && !child.killed) child.kill();
});

function varsFor(op: { name: string; text: string }, doc: DocumentNode): Record<string, unknown> {
  if (OVERRIDES[op.name]) return OVERRIDES[op.name](ctx);
  const def = doc.definitions.find((d) => d.kind === Kind.OPERATION_DEFINITION);
  const out: Record<string, unknown> = {};
  const defs = (def && def.kind === Kind.OPERATION_DEFINITION ? def.variableDefinitions : []) as readonly VariableDefinitionNode[] | undefined;
  for (const v of defs ?? []) {
    const t = typeFromAST(schema, v.type as any) as GraphQLInputType | undefined;
    if (!t) continue;
    if (isNonNullType(t)) out[v.variable.name.value] = valueFor(t, v.variable.name.value);
  }
  return out;
}

// Where the ids come from: the mock's own earlier answers.
const SEEDS: { op: string; take: (d: any, c: Ctx) => void }[] = [
  {
    op: 'Search',
    take: (d, c) => {
      const items = d.searchEmotes.items;
      c.emoteId = items[0]?.id;
      c.otherAccount = items.find((i: any) => i.owner?.id && i.owner.id !== c.meId)?.owner?.id;
    },
  },
  { op: 'EditorOf', take: (d, c) => (c.editorAccount = d.editorOf?.[0]?.account?.id) },
  { op: 'Me', take: (d, c) => (c.meId = d.me.id) },
  { op: 'MyOfflineScreens', take: (d, c) => (c.offlineIds = d.myOfflineScreens.history.map((p: { id: string }) => p.id)) },
  { op: 'MyAvatars', take: (d, c) => (c.avatarIds = d.myAvatars.pictures.map((p: { id: string }) => p.id)) },
  { op: 'MyEmotes', take: (d, c) => { c.myEmoteId = d.myEmotes.items[0]?.id; c.deletableEmoteId = d.myEmotes.items.at(-1)?.id; c.mergeSourceId = d.myEmotes.items[1]?.id; c.keptEmoteId = d.myEmotes.items.find((e: { approvals?: { listingRequested?: boolean } }) => e.approvals?.listingRequested === false)?.id; } },
  { op: 'MySets', take: (d, c) => { const s = pick(d, 'mySets') ?? pick(d, 'me.sets') ?? []; c.setId = s[0]?.id; c.deletableSetId = s.at(-1)?.id; } },
  { op: 'MyChannels', take: (d, c) => { const ch = pick(d, 'myChannels') ?? []; c.channelId = ch[0]?.platformChannelId; c.channelPlatform = ch[0]?.platform; } },
  { op: 'Cosmetics', take: (d, c) => { c.badgeId = d.cosmetics.badges[0]?.id; c.paintId = d.cosmetics.paints[0]?.id; } },
  { op: 'ShopItems', take: (d, c) => { const it = pick(d, 'shopItems') ?? []; c.itemId = it[0]?.id; c.lastItemId = it.at(-1)?.id; c.cartItemIds = it.filter((x: any) => x.available && !x.owned && x.id !== c.lastItemId).slice(0, 2).map((x: any) => x.id); } },
  { op: 'Roles', take: (d, c) => { const r = pick(d, 'roles') ?? []; c.roleId = r.find((x: any) => !x.builtIn)?.id ?? r[0]?.id; } },
  { op: 'ReviewQueue', take: (d, c) => { const it = pick(d, 'reviewQueue.items') ?? []; c.pendingEmoteId = it[0]?.id; c.pendingEmoteId2 = it[1]?.id ?? it[0]?.id; c.pendingEmoteId3 = it[2]?.id ?? it[0]?.id; } },
  { op: 'ReportQueue', take: (d, c) => { const it = pick(d, 'reportQueue.items') ?? pick(d, 'reports.items') ?? []; c.reportId = it[0]?.id; } },
  { op: 'MyNotifications', take: (d, c) => { const it = pick(d, 'myNotifications.items') ?? pick(d, 'notifications.items') ?? []; c.noteId = it[0]?.id; } },
  { op: 'MySessions', take: (d, c) => { const it = pick(d, 'mySessions') ?? []; c.otherSessionId = it.find((s: any) => !s.current)?.id ?? it[0]?.id; } },
  { op: 'SetThemeSlots', take: (d, c) => { c.themeSlot = d.setThemeSlots?.[0]?.name; } },
  { op: 'MyOrders', take: (d, c) => { const it = pick(d, 'myOrders.items') ?? []; c.orderId = it[0]?.id; } },
  { op: 'GlobalSets', take: (d, c) => (c.globalSetId = d.globalSets.sets.find((x: any) => !x.active)?.id) },
  { op: 'CodeBatches', take: (d, c) => { const it = pick(d, 'codeBatches.items') ?? []; c.batchId = it[0]?.id; c.disabledBatchId = it.find((b: { disabledAt?: string | null }) => b.disabledAt)?.id; } },
  { op: 'RedeemCodes', take: (d, c) => { const it = pick(d, 'redeemCodes.items') ?? []; c.redeemCodeId = it[0]?.id; } },
  { op: 'Cosmetics', take: (d, c) => (c.imageId ??= d.cosmetics.badges[0]?.image?.id) },
  { op: 'Campaigns', take: (d, c) => (c.campaignId = d.campaigns.find((x: any) => x.active)?.id ?? d.campaigns[0]?.id) },
];
// Mutations that make something the next ones use.
const CREATES: Record<string, (d: any, c: Ctx) => void> = {
  CreateCodeBatch: (d, c) => (c.code = d.createCodeBatch.codes[0]),
  CreateRole: (d, c) => (c.newRoleId = d.createRole.id),
  CreateBadge: (d, c) => (c.newBadgeId = d.createBadge.id),
  CreateSubscriberReward: (d, c) => (c.newRewardId = d.createSubscriberReward.id),
  CreateCampaign: (d, c) => (c.newCampaignId = d.createCampaign.id),
  CreateEventGiftGoal: (d, c) => (c.newGoalId = d.createEventGiftGoal.id),
  StudioCreatePaint: (d, c) => (c.newPaintId = d.createPaint.id),
  CreateShopItem: (d, c) => (c.newItemId = d.createShopItem.id),
  StartCartCheckout: (d, c) => { c.cartOrderId = d.startCartCheckout.order.id; c.cartLineId = d.startCartCheckout.order.lines[0]?.id; },
  CreateAnnouncement: (d, c) => (c.announcementId = d.createAnnouncement.id),
  SendStaffMessage: (d, c) => (c.staffMessageId = d.sendStaffMessage.id),
  AddEmoteNote: (d, c) => (c.emoteNoteId = d.addEmoteNote?.id),
  AddStaffNote: (d, c) => (c.staffNoteId = d.addStaffNote?.id),
  EmoteTransferRequests: (d, c) => (c.transferId = d.emoteTransferRequests?.[0]?.id),
};
// Order matters for state: the ones that make things first, the destructive ones last.
const FIRST = ['Me', 'EditorOf', 'Search', 'MyEmotes', 'MySets', 'MyChannels', 'Cosmetics', 'ShopItems', 'Roles', 'ReviewQueue', 'ReportQueue', 'MyNotifications', 'MySessions', 'MyOrders', 'CodeBatches', 'GlobalSets', 'Campaigns', 'SetThemeSlots', 'PickSetThemeVersion'];
const LAST = ['EndAnnouncement', 'WithdrawStaffMessage', 'DeleteEmote', 'DeleteSet', 'SignOutEverywhere', 'RevokeOtherSessions', 'Unlink', 'DeleteAccount', 'RestoreAccount'];
const AFTER_CREATE = ['StaffMessageRecipients', 'CloseStaffMessage', 'RunSubscriberRewards', 'RedeemCode', 'EmoteMergePreview', 'MergeEmote', 'TransferEmote', 'EmoteTransferRequests', 'DeclineEmoteTransfer', 'AcceptEmoteTransfer', 'CancelEmoteTransfer'];

describe('mock-api conformance with the real schema', () => {
  it('every website operation is valid against schema/schema.graphql', () => {
    const bad: string[] = [];
    for (const op of operations) {
      const text = withFragments(op.text);
      let doc: DocumentNode;
      try {
        doc = parse(text);
      } catch (e) {
        bad.push(`${op.name} (${op.file}): does not parse: ${(e as Error).message}`);
        continue;
      }
      stats.validated += 1;
      for (const err of validate(schema, doc)) bad.push(`${op.name} (${op.file}): ${err.message}`);
    }
    expect(operations.length).toBeGreaterThan(100);
    expect(bad, `invalid against the real schema:\n${bad.join('\n')}`).toEqual([]);
  });

  it('the mock answers every operation in the real schema shape', async () => {
    // Seeds first (they feed ids), then the rest in file order, the state-destroying ones last.
    const rank = (n: string) => (FIRST.includes(n) ? FIRST.indexOf(n) : LAST.includes(n) ? 1000 + LAST.indexOf(n) : AFTER_CREATE.includes(n) ? 500 + AFTER_CREATE.indexOf(n) : /^(Create|StudioCreate|Add)/.test(n) ? 50 : /^Delete/.test(n) ? 700 : 100);
    const ordered = [...operations].sort((a, b) => rank(a.name) - rank(b.name));
    const cache = new Map<string, any>();
    await fetch(`${base}/v1/auth/kick/login?link=true`, { redirect: 'manual' }); // a second identity, so Unlink can run
    for (const op of ordered) {
      const text = withFragments(op.text);
      const doc = parse(text);
      const vars = varsFor(op, doc);
      if (op.name === 'RestoreSetSnapshot') {
        const result = await gql('query SetHistory($setId: String!) { setHistory(setId: $setId) { version snapshots { at } } }', { setId: vars.setId });
        const history = result.data?.setHistory as { version: string; snapshots: { at: string }[] };
        vars.at = history.snapshots[0].at;
        vars.expectedVersion = history.version;
      }
      let answer: Awaited<ReturnType<typeof gql>>;
      try {
        answer = await gql(text, vars, op.name === 'RestoreAccount' ? 'mock_restore=1; mock_admin=1' : COOKIE);
      } catch (e) {
        failures.push(`${op.name}: request failed: ${(e as Error).message}`);
        continue;
      }
      stats.executed += 1;
      if (answer.errors?.length || !answer.data) {
        if (!(op.name in EXPECTED_ERRORS)) {
          failures.push(`${op.name}: the mock answered an error (${answer.errors?.map((e) => `${e.extensions?.code ?? ''} ${e.message}`).join('; ') ?? 'no data'}) for ${JSON.stringify(vars)}`);
        }
        continue;
      }
      cache.set(op.name, answer.data);
      for (const s of SEEDS) if (s.op === op.name) try { s.take(answer.data, ctx); } catch { /* shape problems are reported below */ }
      CREATES[op.name]?.(answer.data, ctx);
      failures.push(...conformance(doc, answer.data, op.name, vars));
    }
  }, 120000);

  it('badge and paint names are unique per kind (as the real API does)', async () => {
    const mk = (kind: 'Badge' | 'Paint', name: string) =>
      kind === 'Badge'
        ? gql('mutation M($input: CreateBadgeInput!) { createBadge(input: $input) { id } }', { input: { name, tooltip: 'x', imageId: ctx.imageId } })
        : gql('mutation M($input: PaintInput!) { createPaint(input: $input) { id } }', { input: PAINT_INPUT(name) });
    const a = await mk('Badge', 'Per kind probe');
    const b = await mk('Paint', 'Per kind probe');
    const c = await mk('Badge', 'per kind PROBE');
    const d = await mk('Paint', 'per kind PROBE');
    if (a.errors) failures.push(`name per kind: first badge failed: ${a.errors[0].message}`);
    if (b.errors) failures.push(`name per kind: a paint named like a badge was refused (${b.errors[0].extensions?.code}); the real API checks per kind`);
    if (c.errors?.[0]?.extensions?.code !== 'name_taken') failures.push('name per kind: a second badge with the same name (any case) was not refused with name_taken');
    if (d.errors?.[0]?.extensions?.code !== 'name_taken') failures.push('name per kind: a second paint with the same name (any case) was not refused with name_taken');
  });

  it('REST answers match openapi/openapi.json', async () => {
    const out: string[] = [];
    // 72 × 72: the smallest badge picture the API takes (a smaller one is refused with bad_dimensions).
    const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAEgAAABICAYAAABV7bNHAAAAcklEQVR42u3QIQEAAAgDMEKQjv49TgI8YmIFVj0Jt5IgSJAgQYIECRKEIEGCBAkSJEgQggQJEiRIkCBBCBIkSJAgQYIECUKQIEGCBAkSJAhBggQJEiRIkCAECRIkSJAgQYIEIUiQIEGCBAkShCBBggR9scJjDeAk4TZIAAAAAElFTkSuQmCC', 'base64');
    const form = (fields: Record<string, string>, bytes = png) => {
      const f = new FormData();
      for (const [k, v] of Object.entries(fields)) f.set(k, v);
      f.set('file', new Blob([bytes], { type: 'image/png' }), 'x.png');
      return f;
    };
    const post = (path: string, body: FormData, cookie = COOKIE) => fetch(`${base}${path}`, { method: 'POST', body, headers: { cookie } });

    // A profile picture (ADR 0051): the upload answers your pictures; the public lookup is cacheable.
    const pic = await post('/v1/me/avatar', form({}));
    stats.rest += 1;
    checkResponse('post', '/v1/me/avatar', pic.status, await pic.json(), 'POST /v1/me/avatar', out);
    if (pic.status !== 202) out.push(`POST /v1/me/avatar: status ${pic.status}, the API answers 202`);
    const look = await fetch(`${base}/v1/avatars/users?platform=twitch&ids=141981764,1`);
    stats.rest += 1;
    checkResponse('get', '/v1/avatars/users', look.status, await look.json(), 'GET /v1/avatars/users', out);
    if (!/max-age=30/.test(look.headers.get('cache-control') ?? '')) out.push('GET /v1/avatars/users: not cacheable as the API (max-age=30)');

    // An offline screen (ADR 0093): open the upload, send the bytes, finalize, and what a viewer reads.
    const sendJson = (path: string, body?: unknown) =>
      fetch(`${base}${path}`, { method: 'POST', headers: { cookie: COOKIE, 'content-type': 'application/json' }, ...(body ? { body: JSON.stringify(body) } : {}) });
    await fetch(`${base}/mock/offline-screens?s=ready`);
    const up = await sendJson('/v1/me/offline-screen/uploads', { size: png.length, content_type: 'image/png' });
    stats.rest += 1;
    const upBody = await up.json();
    checkResponse('post', '/v1/me/offline-screen/uploads', up.status, upBody, 'POST /v1/me/offline-screen/uploads', out);
    if (up.status !== 201) out.push(`POST /v1/me/offline-screen/uploads: status ${up.status}, the API answers 201`);
    const put = await fetch(upBody.url, { method: 'PUT', body: png, headers: { 'content-type': 'image/png' } });
    if (!put.ok) out.push(`PUT of an offline screen: status ${put.status}`);
    const fin = await sendJson(`/v1/me/offline-screen/uploads/${upBody.id}/finalize`);
    stats.rest += 1;
    checkResponse('post', '/v1/me/offline-screen/uploads/{id}/finalize', fin.status, await fin.json(), 'POST finalize', out);
    if (fin.status !== 202) out.push(`POST finalize: status ${fin.status}, the API answers 202`);
    const seen = await fetch(`${base}/v1/offline-screens/twitch/141981764`);
    stats.rest += 1;
    checkResponse('get', '/v1/offline-screens/{platform}/{channel_id}', seen.status, await seen.json(), 'GET /v1/offline-screens', out);
    if (seen.status !== 200) out.push(`GET /v1/offline-screens: status ${seen.status}, the API answers 200`);

    // Cosmetic image upload, twice with the same bytes: the same picture again.
    const first = await post('/v1/cosmetics/images', form({ kind: 'badge' }));
    stats.rest += 1;
    const firstBody = await first.json();
    checkResponse('post', '/v1/cosmetics/images', first.status, firstBody, 'POST /v1/cosmetics/images', out);
    const again = await post('/v1/cosmetics/images', form({ kind: 'badge' }));
    stats.rest += 1;
    const againBody = await again.json();
    checkResponse('post', '/v1/cosmetics/images', again.status, againBody, 'POST /v1/cosmetics/images (same bytes again)', out);
    if (againBody?.id !== firstBody?.id) out.push('POST /v1/cosmetics/images: the same bytes gave a different picture id (the API gives the same picture again)');
    const other = await post('/v1/cosmetics/images', form({ kind: 'badge' }, Buffer.concat([png, Buffer.from('x')])));
    const otherBody = await other.json();
    if (otherBody?.id === firstBody?.id) out.push('POST /v1/cosmetics/images: different bytes gave the same picture id');
    stats.rest += 1;
    for (const [label, res, status] of [
      ['signed out', await post('/v1/cosmetics/images', form({ kind: 'badge' }), ''), 401],
      ['bad kind', await post('/v1/cosmetics/images', form({ kind: 'nope' })), 400],
    ] as const) {
      stats.rest += 1;
      if (res.status !== status) out.push(`POST /v1/cosmetics/images (${label}): status ${res.status}, the API answers ${status}`);
      else checkResponse('post', '/v1/cosmetics/images', res.status, await res.json(), `POST /v1/cosmetics/images (${label})`, out);
    }

    // Emote upload.
    const em = await post('/v1/emotes', form({ name: 'ConformanceEmote', tags: 'cat,mock', zero_width: 'false', private: 'false' }));
    stats.rest += 1;
    const emBody = await em.json();
    checkResponse('post', '/v1/emotes', em.status, emBody, 'POST /v1/emotes', out);
    // Both upload routes answer with the fields of the one UploadResult schema.
    for (const [label, body] of [['POST /v1/emotes', emBody], ['POST /v1/cosmetics/images', firstBody]] as const)
      for (const field of openapi.components.schemas.UploadResult.required) if (!(field in (body ?? {}))) out.push(`${label}: the answer has no \`${field}\` (UploadResult)`);
    if (firstBody?.state !== 'processing' || emBody?.state !== 'pending') out.push('uploads: states are processing (picture) and pending (emote)');
    for (const [name, status] of [['blocked', 422], ['ratelimited', 429], ['toobig', 413], ['broken', 422], ['lookalike', 409], ['duplicate', 409]] as const) {
      const r = await post('/v1/emotes', form({ name }));
      stats.rest += 1;
      checkResponse('post', '/v1/emotes', r.status, await r.json(), `POST /v1/emotes (${name})`, out);
      if (r.status !== status) out.push(`POST /v1/emotes (${name}): status ${r.status}, expected ${status}`);
    }
    // A lookalike goes through once the upload is confirmed.
    const anyway = await post('/v1/emotes', form({ name: 'lookalike', upload_anyway: 'true' }));
    stats.rest += 1;
    checkResponse('post', '/v1/emotes', anyway.status, await anyway.json(), 'POST /v1/emotes (upload_anyway)', out);
    if (anyway.status !== 202) out.push(`POST /v1/emotes (upload_anyway): status ${anyway.status}, expected 202`);
    // NSFW emotes aren't allowed (ADR 0020, amendment 2026/11/22). (Unlisted is staff-only; this
    // mock runs as staff, so that refusal is the API's flow tests' to check.)
    for (const [label, fields, code] of [['nsfw', { name: 'nsfwTry', nsfw: 'true' }, 'nsfw_not_allowed']] as const) {
      const r = await post('/v1/emotes', form(fields), 'mock_session=1');
      stats.rest += 1;
      const body = await r.json();
      checkResponse('post', '/v1/emotes', r.status, body, `POST /v1/emotes (${label})`, out);
      if (r.status !== 400 || body?.error !== code) out.push(`POST /v1/emotes (${label}): ${r.status} ${body?.error}, the API answers 400 ${code}`);
    }
    const so = await post('/v1/emotes', form({ name: 'x' }), '');
    stats.rest += 1;
    checkResponse('post', '/v1/emotes', so.status, await so.json(), 'POST /v1/emotes (signed out)', out);

    // Version, build and deprecations.
    const meta = await fetch(`${base}/v1/meta`);
    stats.rest += 1;
    checkResponse('get', '/v1/meta', meta.status, await meta.json(), 'GET /v1/meta', out);
    if (!meta.headers.get('x-cyex-api-version')) out.push('GET /v1/meta: no X-Cyex-Api-Version header');

    // Sign-in redirect and sign-out.
    for (const platform of ['twitch', 'kick', 'discord']) {
      const r = await fetch(`${base}/v1/auth/${platform}/login?return_to=/x`, { redirect: 'manual' });
      stats.rest += 1;
      const known = openapi.paths['/v1/auth/{platform}/login'].get.responses['302'];
      if (r.status !== 302 || !known) out.push(`GET /v1/auth/${platform}/login: status ${r.status}, the API answers 302`);
      if (!r.headers.get('location')) out.push(`GET /v1/auth/${platform}/login: no Location header`);
    }
    // The console's API token (cyextv.token(), ADR 0028), signed in and out.
    const tok = await fetch(`${base}/v1/auth/token/export`, { method: 'POST', headers: { cookie: COOKIE } });
    stats.rest += 1;
    checkResponse('post', '/v1/auth/token/export', tok.status, await tok.json(), 'POST /v1/auth/token/export', out);
    const tokOut = await fetch(`${base}/v1/auth/token/export`, { method: 'POST' });
    stats.rest += 1;
    if (tokOut.status !== 401) out.push(`POST /v1/auth/token/export (signed out): status ${tokOut.status}, the API answers 401`);
    else checkResponse('post', '/v1/auth/token/export', tokOut.status, await tokOut.json(), 'POST /v1/auth/token/export (signed out)', out);
    const lo = await fetch(`${base}/v1/auth/logout`, { method: 'POST', headers: { cookie: COOKIE } });
    stats.rest += 1;
    checkResponse('post', '/v1/auth/logout', lo.status, (await lo.text()) || undefined, 'POST /v1/auth/logout', out);

    // The public limits list (GET /v1/limits), and a created emote's files with `url` and `mime`.
    const lim = await fetch(`${base}/v1/limits`);
    stats.rest += 1;
    checkResponse('get', '/v1/limits', lim.status, await lim.json(), 'GET /v1/limits', out);

    // The extension's reads (mock/extension.mjs), with a linked channel and chatter.
    const glob = await fetch(`${base}/v1/sets/global`);
    checkResponse('get', '/v1/sets/global', glob.status, await glob.json(), 'GET /v1/sets/global', out);
    const ch = await fetch(`${base}/v1/channels/twitch/700000001`);
    const chBody = await ch.json();
    checkResponse('get', '/v1/channels/{platform}/{id}', ch.status, chBody, 'GET /v1/channels/twitch/{linked}', out);
    const st = await fetch(`${base}/v1/sets/${chBody?.active_set_id}`);
    checkResponse('get', '/v1/sets/{id}', st.status, await st.json(), 'GET /v1/sets/{active}', out);
    const pl = await fetch(`${base}/v1/personal-sets/lookup`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ platform: 'twitch', user_ids: ['700000002', '1'] }) });
    const plBody = await pl.json();
    checkResponse('post', '/v1/personal-sets/lookup', pl.status, plBody, 'POST /v1/personal-sets/lookup', out);
    if (plBody?.sets?.length !== 1) out.push('POST /v1/personal-sets/lookup: the linked chatter should have exactly one personal set');
    stats.rest += 4;

    // Bulk reads and delta sync (ADR 0035).
    const json = (body: unknown) => ({ method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    const sl = await fetch(`${base}/v1/sets/lookup`, json({ ids: [chBody?.active_set_id, '1'] }));
    const slBody = await sl.json();
    checkResponse('post', '/v1/sets/lookup', sl.status, slBody, 'POST /v1/sets/lookup', out);
    if (slBody?.sets?.length !== 1) out.push('POST /v1/sets/lookup: the active set should be found, the unknown one left out');
    const cl = await fetch(`${base}/v1/channels/lookup`, json({ platform: 'twitch', ids: ['700000001', '1'] }));
    checkResponse('post', '/v1/channels/lookup', cl.status, await cl.json(), 'POST /v1/channels/lookup', out);
    // An account by a platform ID (ADR 0084): found by the linked chatter and by a Discord ID, 404 for an unknown one.
    const ub = await fetch(`${base}/v1/users/twitch/700000002`);
    const ubBody = await ub.json();
    checkResponse('get', '/v1/users/{platform}/{id}', ub.status, ubBody, 'GET /v1/users/twitch/{linked chatter}', out);
    if (ubBody?.connections?.[0]?.platform !== 'twitch') out.push('GET /v1/users/twitch/{id}: the platform asked comes first in connections');
    const ubd = await fetch(`${base}/v1/users/discord/80351110224678912`);
    checkResponse('get', '/v1/users/{platform}/{id}', ubd.status, await ubd.json(), 'GET /v1/users/discord/{id}', out);
    const ub404 = await fetch(`${base}/v1/users/kick/1`);
    checkResponse('get', '/v1/users/{platform}/{id}', ub404.status, await ub404.json(), 'GET /v1/users/kick/1', out);
    if (ub404.status !== 404) out.push('GET /v1/users/kick/1: an unknown ID answers 404');
    const ul = await fetch(`${base}/v1/users/lookup`, json({ users: [{ platform: 'twitch', id: '700000002' }, { platform: 'twitch', id: '1' }] }));
    const ulBody = await ul.json();
    checkResponse('post', '/v1/users/lookup', ul.status, ulBody, 'POST /v1/users/lookup', out);
    if (ulBody?.users?.length !== 1) out.push('POST /v1/users/lookup: the linked chatter is found, the unknown one left out');
    const tooMany = await fetch(`${base}/v1/sets/lookup`, json({ ids: Array.from({ length: 26 }, (_, i) => String(i + 1)) }));
    const tooManyBody = await tooMany.json();
    checkResponse('post', '/v1/sets/lookup', tooMany.status, tooManyBody, 'POST /v1/sets/lookup (26 ids)', out);
    if (tooMany.status !== 400 || tooManyBody?.error !== 'too_many') out.push('POST /v1/sets/lookup (26 ids): the API answers 400 too_many');
    for (const since of [0, 99]) {
      const d = await fetch(`${base}/v1/sets/${chBody?.active_set_id}?since=${since}`);
      checkResponse('get', '/v1/sets/{id}', d.status, await d.json(), `GET /v1/sets/{active}?since=${since}`, out);
    }
    // GraphQL over GET: a persisted query by hash, after one miss.
    const q = 'query ActiveAnnouncement { activeAnnouncement { id } }';
    const { createHash } = await import('node:crypto');
    const ext = JSON.stringify({ persistedQuery: { version: 1, sha256Hash: createHash('sha256').update(q).digest('hex') } });
    const miss = await (await fetch(`${base}/v1/gql?${new URLSearchParams({ extensions: ext })}`)).json();
    if (miss?.errors?.[0]?.message !== 'PersistedQueryNotFound') out.push('GET /v1/gql: an unknown hash should answer PersistedQueryNotFound');
    await fetch(`${base}/v1/gql?${new URLSearchParams({ query: q, extensions: ext })}`);
    const hit = await fetch(`${base}/v1/gql?${new URLSearchParams({ extensions: ext })}`);
    const hitBody = await hit.json();
    if (hitBody?.errors || !('activeAnnouncement' in (hitBody?.data ?? {}))) out.push(`GET /v1/gql: a stored hash should run its query, got ${JSON.stringify(hitBody)}`);
    if (!hit.headers.get('cache-control')?.startsWith('public')) out.push('GET /v1/gql: a public answer should be Cache-Control: public');
    const mut = await fetch(`${base}/v1/gql?${new URLSearchParams({ query: 'mutation { revokeOtherSessions }' })}`);
    if (mut.status !== 405) out.push(`GET /v1/gql with a mutation: status ${mut.status}, the API answers 405 post_required`);
    stats.rest += 9;

    failures.push(...out);
  }, 30000);

  it('collects every difference in one report', () => {
    // eslint-disable-next-line no-console
    console.log(`mock conformance: ${stats.validated} operations validated, ${stats.executed} executed against the mock, ${stats.rest} REST calls`);
    expect(failures, `\n${failures.join('\n')}\n`).toEqual([]);
  });
});
