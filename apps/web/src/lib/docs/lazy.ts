// The /developers reference: guides, REST and the event socket come with the page; the GraphQL groups
// (about 1.7 MB) are drawn on the client as the reader nears them (lazy-groups.ts). The page holds
// an empty, sized stub per GraphQL section, so the index, the scroll-spy and deep links work before
// a group is drawn. This file is the part both sides share. It imports types only, so the GraphQL
// parser stays on the server.
import type { GqlOp, GqlType } from './graphql';
import type { RestOp } from './rest';

/** One line of the index. Everything the filter reads (`search`) comes from here, not from the body. */
export interface NavEntry {
  id: string;
  /** The chip text (GET, QUERY, TYPE) and its colour class (m-get, m-post, m-ws). */
  chip: string;
  cls: string;
  label: string;
  search: string;
  /** A drawn-later section's estimated height in px, wide (two columns) and stacked (<= 1180px). */
  h?: [number, number];
}
export interface NavGroup {
  id: string;
  title: string;
  entries: NavEntry[];
}

export type GqlOpPayload = GqlOp & { frames?: string };
/** What a group's JSON holds, by the kind of group. */
export type GroupPayload =
  | { kind: 'rest'; ops: RestOp[] }
  | { kind: 'ops'; ops: GqlOpPayload[] }
  | { kind: 'types'; types: GqlType[] };

export const typeId = (name: string) => `gql-type-${name}`;
export const typeChip = (t: Pick<GqlType, 'kind'>) => t.kind.toUpperCase().replace('OBJECT', 'TYPE');
export const gqlChip = { query: 'QUERY', mutation: 'MUT', subscription: 'SUB' } as const;
export const gqlChipLong = { query: 'QUERY', mutation: 'MUTATION', subscription: 'SUBSCRIPTION' } as const;
export const gqlChipClass = { query: 'm-get', mutation: 'm-post', subscription: 'm-ws' } as const;

/** Groups whose body is drawn on the client: the GraphQL ones. */
export const isLazy = (id: string): boolean => id.startsWith('gql-');

export const groupUrl = (id: string, base = ''): string => `${base}/developers/groups/${id}.json`;

export async function fetchGroup(id: string, base = '', f: typeof fetch = fetch): Promise<GroupPayload> {
  const res = await f(groupUrl(id, base));
  if (!res.ok) throw new Error(`${res.status} ${groupUrl(id, base)}`);
  return res.json();
}
