import { buildSchema } from 'graphql';
import { describe, expect, it } from 'vitest';
import spec from '../../../../../openapi/openapi.json';
import sdl from '../../../../../schema/schema.graphql?raw';
import { eventTypes, socketFrames, socketTopics } from './events';
import { documented, graphqlReference } from './graphql';
import { guides } from './guides';
import { CUTS, LEFT_OUT, PRIVATE_CODES, PRIVATE_MEMBERS, PRIVATE_PROPERTIES, PRIVATE_REST, PUBLIC_GQL, STAFF_PERMISSIONS } from './public';
import { restGroups } from './rest';

// The owner, 2027/01/02: the public docs don't describe calls regular users can't make (staff
// tools, payments). These tests look for them everywhere the docs say something.
const schema = buildSchema(sdl);
const roots = { query: schema.getQueryType()!, mutation: schema.getMutationType()!, subscription: schema.getSubscriptionType()! };
const kinds = ['query', 'mutation', 'subscription'] as const;
const ref = graphqlReference();
const docs = { rest: restGroups(), ref, guides, events: [eventTypes(ref), socketFrames, socketTopics] };

/** Every text of the docs, with the runs of a paragraph joined, so a name can't hide between two. */
const texts: [string, string][] = [];
const collect = (value: unknown, at: string) => {
  if (typeof value === 'string') texts.push([at, value]);
  else if (Array.isArray(value)) {
    if (value.length && value.every((v) => v && typeof v === 'object' && 'text' in v)) texts.push([at, value.map((v) => v.text).join('')]);
    value.forEach((v, i) => collect(v, `${at}.${(v as { name?: string; id?: string })?.name ?? (v as { id?: string })?.id ?? i}`));
  } else if (value && typeof value === 'object') for (const [k, v] of Object.entries(value)) collect(v, `${at}.${k}`);
};
collect(docs, 'docs');
const mentions = (pattern: RegExp) => texts.filter(([, t]) => pattern.test(t)).map(([at, t]) => `${at}: ${pattern.exec(t)![0]}`);

describe('what the docs leave out', () => {
  it('sorts every call: public, or left out on purpose', () => {
    const unsorted = kinds.flatMap((kind) =>
      Object.values(roots[kind].getFields())
        .filter((f) => documented(f) && !PUBLIC_GQL[kind].has(f.name) && !LEFT_OUT.has(f.name))
        // A call whose own text asks for a staff permission needs no entry.
        .filter((f) => !STAFF_PERMISSIONS.some((p) => f.description?.includes(p)))
        .map((f) => f.name),
    );
    expect(unsorted, 'add it to PUBLIC_GQL or LEFT_OUT in public.ts').toEqual([]);
  });

  it('shows exactly the public calls', () => {
    expect(new Set(ref.queries.map((o) => o.name))).toEqual(PUBLIC_GQL.query);
    expect(new Set(ref.mutations.map((o) => o.name))).toEqual(PUBLIC_GQL.mutation);
    expect(new Set(ref.subscriptions.map((o) => o.name))).toEqual(PUBLIC_GQL.subscription);
  });

  it('names only things that exist', () => {
    const fields = new Set(kinds.flatMap((k) => Object.keys(roots[k].getFields())));
    expect([...LEFT_OUT].filter((n) => !fields.has(n))).toEqual([]);
    const ids = Object.values(spec.paths).flatMap((item) => Object.values(item).map((op) => op.operationId));
    expect([...PRIVATE_REST].filter((n) => !ids.includes(n))).toEqual([]);
    const codes = spec.components.schemas.ErrorCode['x-codes'].map((c) => c.code);
    expect([...PRIVATE_CODES].filter((c) => !codes.includes(c))).toEqual([]);
    for (const name of PRIVATE_MEMBERS) {
      const [type, member] = name.split('.');
      const t = schema.getType(type) as unknown as { getFields?: () => object; getValues?: () => { name: string }[] };
      expect(t.getFields ? Object.keys(t.getFields()) : t.getValues!().map((v) => v.name), name).toContain(member);
    }
    const schemas = spec.components.schemas as unknown as Record<string, { properties: object }>;
    for (const name of PRIVATE_PROPERTIES) expect(Object.keys(schemas[name.split('.')[0]].properties), name).toContain(name.split('.')[1]);
  });

  it('still finds every staff aside it cuts', () => {
    const flat = (s: string) => s.replace(/\s+/g, ' ');
    const source = flat(`${sdl.replace(/\\"/g, '"')} ${Object.values(JSON.parse(JSON.stringify(spec), (_, v) => v)).map((v) => JSON.stringify(v).replace(/\\n/g, ' ').replace(/\\"/g, '"')).join(' ')}`);
    expect(CUTS.map(([from]) => from).filter((from) => !source.includes(flat(from)))).toEqual([]);
  });

  it('names no left-out call anywhere', () => {
    const hidden = kinds.flatMap((kind) => Object.keys(roots[kind].getFields()).filter((n) => !PUBLIC_GQL[kind].has(n) && /[A-Z]/.test(n)));
    const members = new Set(ref.types.flatMap((t) => t.members.map((m) => m.name)));
    const names = hidden.filter((n) => !members.has(n) && !kinds.some((k) => PUBLIC_GQL[k].has(n)));
    expect(names.length).toBeGreaterThan(200);
    expect(mentions(new RegExp(`\\b(${names.join('|')})\\b`))).toEqual([]);
  });

  it('names no staff permission, left-out path or code, and no payment provider', () => {
    expect(mentions(new RegExp(`(?<![\\w.])(${STAFF_PERMISSIONS.join('|').replaceAll('.', '\\.')})(?![\\w.])`))).toEqual([]);
    expect(mentions(/\/v1\/(shop|visit|cosmetics\/images)|\/health\/ready|\/admin\b/)).toEqual([]);
    expect(mentions(/stripe|polar|paddle|refund_|checkout/i)).toEqual([]);
    expect(mentions(new RegExp(`\\b(${[...PRIVATE_CODES].filter((c) => c.includes('_')).join('|')})\\b`))).toEqual([]);
  });

  it('keeps what apps, bots and chat clients need', () => {
    for (const name of ['user', 'userByConnection', 'channel', 'set', 'searchEmotes', 'personalSets', 'cosmetics', 'nameRules', 'channelEditAccess'])
      expect(PUBLIC_GQL.query).toContain(name);
    for (const name of ['addSetEmote', 'removeSetEmote', 'setActiveSet', 'selectCosmetics', 'createWebhook', 'createApiKey', 'createApp'])
      expect(PUBLIC_GQL.mutation).toContain(name);
    const members = (type: string) => ref.types.find((t) => t.name === type)!.members.map((m) => m.name);
    expect(members('User')).toEqual(expect.arrayContaining(['activity', 'cosmetics', 'allRoles', 'permissions', 'allEmotes', 'editorGrants']));
    expect(members('SetCapacityRange')).toContain('ownerMax');
  });
});

describe('the page script', () => {
  it('never pulls in the spec, the schema or the list of left-out calls', () => {
    const sources = import.meta.glob(['/src/**/*.svelte', '/src/**/*.ts', '!/src/**/*.test.ts'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
    const built = /from '(?:\$lib\/docs|\.)\/(public|graphql|rest|guides|events|lazy\.server)'/;
    const found = Object.entries(sources).flatMap(([file, code]) =>
      file.includes('.server.') || /\/\+server\.ts$/.test(file) || /\/docs\/(public|graphql|rest|guides|events)\.ts$/.test(file)
        ? []
        : code.split('\n').filter((l) => /^\s*(import|export)\b/.test(l) && !/^\s*(import|export) type/.test(l) && built.test(l) && (l.includes('$lib/docs/') || file.startsWith('/src/lib/docs/'))).map((l) => `${file}: ${l.trim()}`),
    );
    expect(found).toEqual([]);
  });
});
