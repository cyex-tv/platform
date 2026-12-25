import { describe, expect, it } from 'vitest';
import { SUPERSEDED, graphqlReference } from './graphql';
import * as guides from './guides';

// The owner, 2026/12/22: the old per-account queries keep working until the old schema is switched
// off, but the docs show only the user graph (ADR 0087).
describe('GraphQL reference', () => {
  const ref = graphqlReference();
  const queries = ref.queries.map((q) => q.name);

  it('shows the user graph', () => {
    expect(queries).toEqual(expect.arrayContaining(['user', 'userByConnection', 'me']));
  });

  it('leaves out the queries the user graph replaces, and anything deprecated', () => {
    for (const name of SUPERSEDED) expect(queries).not.toContain(name);
    const all = [...ref.queries, ...ref.mutations, ...ref.subscriptions];
    expect(all.filter((o) => o.deprecated)).toEqual([]);
  });

  it('names no old query in a description, a sample or a guide', () => {
    // These two are also fields of `User`, and `account` is an ordinary field.
    const old = [...SUPERSEDED].filter((n) => !['account', 'cosmeticCollection', 'staffNotes'].includes(n));
    const named = new RegExp(`\\b(${old.join('|')})\\b`);
    const found: string[] = [];
    const walk = (value: unknown, at: string) => {
      if (typeof value === 'string') {
        const hit = named.exec(value);
        if (hit) found.push(`${at}: ${hit[0]}`);
      } else if (value && typeof value === 'object') {
        for (const [key, inner] of Object.entries(value)) walk(inner, `${at}.${key}`);
      }
    };
    walk(ref, 'reference');
    walk({ ...guides }, 'guides');
    expect(found).toEqual([]);
  });
});
