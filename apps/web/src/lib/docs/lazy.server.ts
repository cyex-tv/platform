// Builds the /developers index and each group's JSON from openapi.json and schema.graphql, at
// build time (the page and the group endpoints are prerendered). Server only: it uses the GraphQL parser.
import { eventTypes, subscriptionFrames } from './events';
import { graphqlReference, type GqlOp, type GqlType } from './graphql';
import { restGroupId } from './groups';
import type { Segment } from './example';
import { gqlChip, gqlChipClass, isLazy, typeChip, type GroupPayload, type NavGroup } from './lazy';
import { restGroups, type RestOp } from './rest';

let built: { rest: ReturnType<typeof restGroups>; gql: ReturnType<typeof graphqlReference> } | undefined;
const sources = () => (built ??= { rest: restGroups(), gql: graphqlReference() });

const gqlGroups = (g: ReturnType<typeof graphqlReference>) => [
  { id: 'gql-queries', title: 'GraphQL queries', ops: g.queries },
  { id: 'gql-mutations', title: 'GraphQL mutations', ops: g.mutations },
  { id: 'gql-subscriptions', title: 'GraphQL subscriptions', ops: g.subscriptions },
];
// Estimated heights of the GraphQL sections, for the sized stubs that stand in for them until their
// group is drawn (content box, without the section's 26px padding). Close is enough: a drawn section
// keeps its estimate (contain-intrinsic-size) until it nears the screen, so drawing moves nothing.
const CODE_LINE = 20.5; // .775rem at 1.65
const codeBlock = (code: string) => 69 + code.split('\n').length * CODE_LINE; // head 39, padding 26, borders
const lines = (paras: Segment[][], perLine: number, h: number) =>
  paras.reduce((n, p) => n + Math.max(1, Math.ceil(p.reduce((c, x) => c + x.text.length, 0) / perLine)), 0) * h;
const field = (desc: Segment[][]) => 43 + (desc.length ? lines(desc, 90, 21.5) : 0);
function opHeight(op: GqlOp): [number, number] {
  let main = 38 + 51 + (op.description.length ? lines(op.description, 85, 24.5) + 18 : 0);
  if (op.args.length) main += 49 + op.args.reduce((n, a) => n + field(a.description), 0);
  main += 49 + 38;
  const aside =
    op.kind === 'subscription'
      ? codeBlock(op.document) + 12 + codeBlock(op.document) + 40
      : codeBlock(op.samples[0]?.code ?? '') + 12 + codeBlock(op.response);
  return [Math.round(Math.max(main, aside)), Math.round(main + 18 + aside)];
}
function typeHeight(t: GqlType): [number, number] {
  const rows = t.members.map((m) => field(m.description));
  const head = 38 + (t.description.length ? lines(t.description, 160, 24.5) + 18 : 0) + 31;
  const half = Math.ceil(rows.length / 2);
  const wide = rows.slice(0, half).reduce((a, b) => a + b, 0);
  return [Math.round(head + wide), Math.round(head + rows.reduce((a, b) => a + b, 0))];
}
const gqlEntry = (op: GqlOp) => ({ id: op.id, chip: gqlChip[op.kind], cls: gqlChipClass[op.kind], label: op.name, search: `graphql ${op.kind}`, h: opHeight(op) });

/** The index, in page order: REST groups, the event socket, GraphQL operations, GraphQL types. */
export function navGroups(): NavGroup[] {
  const { rest, gql } = sources();
  return [
    ...rest.map((g) => ({
      id: restGroupId(g.tag),
      title: g.title,
      entries: g.ops.map((o) => ({ id: o.id, chip: o.method, cls: `m-${o.method.toLowerCase()}`, label: o.title, search: `${o.path} rest` })),
    })),
    { id: 'live', title: 'Live events', entries: [{ id: 'ws-events', chip: 'WS', cls: 'm-ws', label: 'Event socket', search: '/v1/events websocket socket' }] },
    ...gqlGroups(gql).map((g) => ({ id: g.id, title: g.title, entries: g.ops.map(gqlEntry) })),
    {
      id: 'gql-types',
      title: 'GraphQL types',
      entries: gql.types.map((t) => ({ id: t.id, chip: typeChip(t), cls: 'm-get', label: t.name, search: `graphql type ${t.kind}`, h: typeHeight(t) })),
    },
  ];
}

/** What the page itself needs besides the index. */
export function pageFacts() {
  const { rest, gql } = sources();
  return {
    restCount: rest.reduce((n, g) => n + g.ops.length, 0),
    gqlCount: gql.queries.length + gql.mutations.length + gql.subscriptions.length,
    known: gql.types.map((t) => t.name),
    events: eventTypes(gql),
  };
}

/** The ids of every group drawn on the client (with a JSON body), for prerendering. */
export const lazyGroupIds = (): string[] => navGroups().map((g) => g.id).filter(isLazy);

/** The REST endpoints, by group id: rendered with the page. */
export function restBodies(): Record<string, RestOp[]> {
  return Object.fromEntries(sources().rest.map((g) => [restGroupId(g.tag), g.ops]));
}

export function groupPayload(id: string): GroupPayload | undefined {
  const { rest, gql } = sources();
  const r = rest.find((g) => restGroupId(g.tag) === id);
  if (r) return { kind: 'rest', ops: r.ops };
  if (id === 'gql-types') return { kind: 'types', types: gql.types };
  const g = gqlGroups(gql).find((x) => x.id === id);
  if (!g) return undefined;
  return { kind: 'ops', ops: g.ops.map((op) => (op.kind === 'subscription' ? { ...op, frames: subscriptionFrames(op, gql.socket) } : op)) };
}
