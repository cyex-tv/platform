// The GraphQL reference, generated from schema/schema.graphql when the site is built.
import {
  buildSchema,
  getNamedType,
  isEnumType,
  isInputObjectType,
  isListType,
  isNonNullType,
  isObjectType,
  isScalarType,
  type GraphQLEnumValue,
  type GraphQLField,
  type GraphQLInputType,
  type GraphQLNamedType,
  type GraphQLOutputType,
  type GraphQLSchema,
} from 'graphql';
import { typeId } from './lazy';
import { PRIVATE_MEMBERS, PUBLIC_GQL, publicText, speaksOfStaff } from './public';
import sdl from '../../../../../schema/schema.graphql?raw';
import { EXAMPLE_TAGS, SESSION_ENV, exampleBool, exampleNumber, exampleString, paragraphs, py, shellQuote, type Segment } from './example';
import { COOKIE, SITE, baseUrl } from './rest';

export type OpKind = 'query' | 'mutation' | 'subscription';

export interface GqlArg {
  name: string;
  type: string;
  required: boolean;
  description: Segment[][];
  default?: string;
}
export interface GqlOp {
  id: string;
  kind: OpKind;
  name: string;
  description: Segment[][];
  args: GqlArg[];
  returns: string;
  deprecated?: string;
  /** Who may call it: anyone, a signed-in account, or one holding a permission. */
  access: 'public' | 'signed-in' | 'restricted';
  /** The document, pretty printed. */
  document: string;
  variables: string;
  samples: { lang: string; label: string; code: string }[];
  response: string;
}
export interface GqlMember {
  name: string;
  type: string;
  description: Segment[][];
  required: boolean;
}
export interface GqlType {
  id: string;
  name: string;
  kind: 'object' | 'input' | 'enum';
  description: Segment[][];
  members: GqlMember[];
}
export interface GqlReference {
  endpoint: string;
  socket: string;
  queries: GqlOp[];
  mutations: GqlOp[];
  subscriptions: GqlOp[];
  types: GqlType[];
}

const SCALARS = new Set(['String', 'Int', 'Float', 'Boolean', 'ID']);

export { typeId };

function inputExample(type: GraphQLInputType, name: string, seen: string[] = [], ctx = ''): unknown {
  if (isNonNullType(type)) return inputExample(type.ofType, name, seen, ctx);
  if (isListType(type)) return [inputExample(type.ofType, name, seen, ctx)];
  if (isEnumType(type)) return type.getValues()[0].name;
  if (isInputObjectType(type)) {
    if (seen.includes(type.name)) return {};
    const fields = Object.values(type.getFields());
    const picked = fields.filter((f) => isNonNullType(f.type));
    const use = picked.length ? picked : fields.slice(0, 1);
    return Object.fromEntries(use.map((f) => [f.name, inputExample(f.type, f.name, [...seen, type.name], type.name)]));
  }
  switch (type.name) {
    case 'Int':
    case 'Float':
      return exampleNumber(name);
    case 'Boolean':
      return exampleBool(name);
    default:
      return exampleString(name, ctx);
  }
}

/** A selection set and the matching data, from one walk: scalars always, objects two levels deep. */
function select(type: GraphQLOutputType, name: string, depth: number, indent: string, ctx = ''): { text: string; data: unknown } {
  if (isNonNullType(type)) return select(type.ofType, name, depth, indent, ctx);
  if (isListType(type)) {
    const inner = select(type.ofType, name, depth, indent, ctx);
    return { text: inner.text, data: name === 'tags' ? EXAMPLE_TAGS : [inner.data] };
  }
  if (isEnumType(type)) return { text: '', data: type.getValues()[0].name };
  if (isScalarType(type)) {
    if (type.name === 'Boolean') return { text: '', data: exampleBool(name) };
    if (type.name === 'Int' || type.name === 'Float') return { text: '', data: exampleNumber(name) };
    return { text: '', data: exampleString(name, ctx) };
  }
  if (!isObjectType(type)) return { text: '', data: null };
  const lines: string[] = [];
  const data: Record<string, unknown> = {};
  for (const f of Object.values(type.getFields())) {
    const named = getNamedType(f.type);
    const leaf = isScalarType(named) || isEnumType(named);
    if (!leaf && depth >= 2) continue;
    const inner = select(f.type, f.name, depth + 1, indent + '  ', type.name);
    data[f.name] = inner.data;
    lines.push(leaf ? `${indent}  ${f.name}` : `${indent}  ${f.name} {\n${inner.text}\n${indent}  }`);
  }
  return { text: lines.join('\n'), data };
}

function documentFor(kind: OpKind, field: GraphQLField<unknown, unknown>) {
  const vars = field.args.map((a) => `$${a.name}: ${a.type}`).join(', ');
  const use = field.args.map((a) => `${a.name}: $${a.name}`).join(', ');
  const named = getNamedType(field.type);
  const sel = isObjectType(named) ? select(field.type, field.name, 1, '  ') : { text: '', data: select(field.type, field.name, 1, '').data };
  const label = field.name[0].toUpperCase() + field.name.slice(1);
  const head = `${kind} ${label}${vars ? `(${vars})` : ''}`;
  const call = `${field.name}${use ? `(${use})` : ''}`;
  const document = isObjectType(named) ? `${head} {\n  ${call} {\n${sel.text}\n  }\n}` : `${head} {\n  ${call}\n}`;
  // An `id` next to a `platform` is a platform ID; otherwise the field says what it identifies.
  const argCtx = field.args.some((a) => a.name === 'platform') ? 'platform' : field.name;
  const variables = Object.fromEntries(field.args.map((a) => [a.name, inputExample(a.type, a.name, [], argCtx)]));
  return { document, variables, data: { [field.name]: sel.data } };
}

/** Operations for the signed-in account: `me`, `my…`, and the ones a set or account owner calls. */
const SIGNED_IN_QUERIES = new Set(['me', 'mySets', 'myEmotes', 'myChannels', 'myNotifications', 'setEditors', 'pendingDeletion']);

function accessOf(kind: OpKind, field: GraphQLField<unknown, unknown>): GqlOp['access'] {
  if (/Needs `/.test(field.description ?? '')) return 'restricted';
  if (kind === 'mutation' || SIGNED_IN_QUERIES.has(field.name)) return 'signed-in';
  return 'public';
}

function opFrom(kind: OpKind, field: GraphQLField<unknown, unknown>): GqlOp {
  const { document, variables, data } = documentFor(kind, field);
  const access = accessOf(kind, field);
  const session = access !== 'public';
  const hasVars = field.args.length > 0;
  const oneLine = document.replace(/\s+/g, ' ');
  const body = hasVars ? { query: oneLine, variables } : { query: oneLine };
  const endpoint = `${baseUrl}/v1/gql`;
  const curl = [
    `curl -s ${shellQuote(endpoint)}`,
    ...(session ? [`-b "${COOKIE}=$${SESSION_ENV}"`, `-H 'origin: ${SITE}'`] : []),
    `-H 'content-type: application/json'`,
    `-d ${shellQuote(JSON.stringify(body))}`,
  ].join(' \\\n  ');
  const fetchCode =
    `const res = await fetch('${endpoint}', {\n  method: 'POST',\n  headers: { 'content-type': 'application/json' },\n` +
    (session ? `  credentials: 'include',\n` : '') +
    `  body: JSON.stringify({\n    query: \`${document.replace(/\n/g, '\n    ')}\`,` +
    (hasVars ? `\n    variables: ${JSON.stringify(variables, null, 2).replace(/\n/g, '\n    ')},` : '') +
    `\n  }),\n});\nconst { data, errors } = await res.json();`;
  const pyArgs = [
    `json={"query": query${hasVars ? `, "variables": ${py(variables, 1)}` : ''}}`,
    ...(session ? [`cookies={"${COOKIE}": os.environ["${SESSION_ENV}"]}`, `headers={"origin": "${SITE}"}`] : []),
  ];
  const python =
    `${session ? 'import os\n' : ''}import requests\n\nquery = """\n${document}\n"""\n\n` +
    `res = requests.post(\n    "${endpoint}",\n${pyArgs.map((a) => `    ${a},`).join('\n')}\n)\ndata = res.json()["data"]`;
  return {
    id: `gql-${kind}-${field.name}`,
    kind,
    name: field.name,
    description: paragraphs(field.description),
    args: field.args.map((a) => ({
      name: a.name,
      type: String(a.type),
      required: isNonNullType(a.type) && a.defaultValue === undefined,
      description: paragraphs(a.description),
      default: a.defaultValue === undefined ? undefined : JSON.stringify(a.defaultValue),
    })),
    returns: String(field.type),
    deprecated: field.deprecationReason ?? undefined,
    access,
    document,
    variables: hasVars ? JSON.stringify(variables, null, 2) : '',
    samples:
      kind === 'subscription'
        ? []
        : [
            { lang: 'curl', label: 'cURL', code: curl },
            { lang: 'js', label: 'JavaScript', code: fetchCode },
            { lang: 'py', label: 'Python', code: python },
          ],
    response: JSON.stringify({ data }, null, 2),
  };
}

/** Every named type the operations touch, directly or through other types. */
function reachable(schema: GraphQLSchema, roots: GraphQLField<unknown, unknown>[]): GraphQLNamedType[] {
  const seen = new Map<string, GraphQLNamedType>();
  const visit = (t: GraphQLNamedType) => {
    if (SCALARS.has(t.name) || seen.has(t.name) || t.name.startsWith('__')) return;
    if (isScalarType(t)) return;
    seen.set(t.name, t);
    if (isObjectType(t) || isInputObjectType(t)) {
      for (const f of Object.values(t.getFields())) {
        if ('deprecationReason' in f && f.deprecationReason) continue;
        visit(getNamedType(f.type)!);
        if ('args' in f) for (const a of f.args) visit(getNamedType(a.type)!);
      }
    }
  };
  for (const r of roots) {
    visit(getNamedType(r.type) as GraphQLNamedType);
    for (const a of r.args) visit(getNamedType(a.type) as GraphQLNamedType);
  }
  void schema;
  return [...seen.values()].sort((a, b) => a.name.localeCompare(b.name));
}

function typeFrom(t: GraphQLNamedType): GqlType {
  const base = { id: typeId(t.name), name: t.name, description: paragraphs(t.description) };
  if (isEnumType(t)) {
    return {
      ...base,
      kind: 'enum',
      members: t.getValues().map((v) => ({ name: v.name, type: '', description: paragraphs(v.description), required: false })),
    };
  }
  const input = isInputObjectType(t);
  const fields = (isObjectType(t) || input ? Object.values(t.getFields()) : []).filter(
    (f) => !('deprecationReason' in f && f.deprecationReason),
  );
  return {
    ...base,
    kind: input ? 'input' : 'object',
    members: fields.map((f) => ({
      name: f.name,
      type: String(f.type),
      description: paragraphs(f.description),
      required: input && isNonNullType(f.type),
    })),
  };
}

/**
 * Per-account queries the user graph replaces (ADR 0087; the owner, 2026/12/22). They keep working
 * until the old schema is switched off, but the docs show only `user`, `userByConnection` and
 * `me { user }`. Anything deprecated in the schema is left out as well.
 */
export const SUPERSEDED = new Set([
  'account', 'accountProfile', 'accountByConnection', 'accountActivity', 'accountActivityPage',
  'accountSets', 'accountEventSets', 'subscriptionAge', 'accountKarma', 'accountKarmaHistory',
  'cosmeticCollection', 'accountCollection', 'myCosmetics', 'accountCosmetics', 'accountEditors', 'accountRoles',
  'accountPermissions', 'accountEmotes', 'adminAccount', 'accountStatus', 'accountRestrictions',
  'staffNotes', 'accountSessions', 'accountSubscriptions', 'accountSubscriptionBilling',
  'accountSubscriptionPayments', 'accountSubscriptionGifts', 'accountAllCosmetics', 'accountAvatar',
  'accountReports', 'accountInstantApproval',
]);

/** Whether a root field is in the docs: not deprecated and not replaced by the user graph. */
export const documented = (f: { name: string; deprecationReason?: string | null }) =>
  !f.deprecationReason && !SUPERSEDED.has(f.name);

/**
 * The schema as the docs show it: only the public calls, and nothing in their arguments, fields or
 * values that is for staff. Everything drawn from it (the samples and the types too) leaves the rest out.
 */
export function publicSchema(): GraphQLSchema {
  const schema = buildSchema(sdl);
  const say = (x: { description?: string | null }) => {
    if (x.description) x.description = publicText(x.description);
    return !speaksOfStaff(x.description);
  };
  for (const [kind, root] of [
    ['query', schema.getQueryType()],
    ['mutation', schema.getMutationType()],
    ['subscription', schema.getSubscriptionType()],
  ] as const) {
    const fields = root?.getFields() ?? {};
    for (const f of Object.values(fields)) if (!PUBLIC_GQL[kind].has(f.name) || !documented(f)) delete fields[f.name];
  }
  const roots = new Set<unknown>([schema.getQueryType(), schema.getMutationType(), schema.getSubscriptionType()]);
  for (const t of Object.values(schema.getTypeMap())) {
    if (t.name.startsWith('__')) continue;
    say(t);
    if (isObjectType(t) || isInputObjectType(t)) {
      const fields = t.getFields();
      for (const f of Object.values(fields)) {
        const shown = say(f) && !PRIVATE_MEMBERS.has(`${t.name}.${f.name}`);
        if (!shown && !roots.has(t)) delete fields[f.name];
        else if ('args' in f) f.args = f.args.filter(say);
      }
    } else if (isEnumType(t)) {
      const values = t.getValues() as GraphQLEnumValue[];
      values.splice(0, values.length, ...values.filter((v) => say(v) && !PRIVATE_MEMBERS.has(`${t.name}.${v.name}`)));
    }
  }
  return schema;
}

/** The whole GraphQL reference, as the docs show it. */
export function graphqlReference(): GqlReference {
  const schema = publicSchema();
  const fieldsOf = (root: ReturnType<GraphQLSchema['getQueryType']>) => Object.values(root?.getFields() ?? {});
  const q = fieldsOf(schema.getQueryType());
  const m = fieldsOf(schema.getMutationType());
  const s = fieldsOf(schema.getSubscriptionType());
  return {
    endpoint: `${baseUrl}/v1/gql`,
    socket: `${baseUrl.replace(/^http/, 'ws')}/v1/gql/ws`,
    queries: q.map((f) => opFrom('query', f)),
    mutations: m.map((f) => opFrom('mutation', f)),
    subscriptions: s.map((f) => opFrom('subscription', f)),
    types: reachable(schema, [...q, ...m, ...s]).map(typeFrom),
  };
}
