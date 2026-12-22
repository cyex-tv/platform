import { describe, expect, it } from 'vitest';
import { SUPERSEDED, graphqlReference } from './graphql';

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
});
