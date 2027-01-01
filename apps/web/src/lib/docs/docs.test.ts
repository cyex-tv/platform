import { describe, expect, it, vi } from 'vitest';
import spec from '../../../../../openapi/openapi.json';
import { graphqlReference } from './graphql';
import { errorCodes, guides } from './guides';
import { PRIVATE_CODES, PRIVATE_REST } from './public';
import { restGroupId } from './groups';
import { restGroups, restOperations } from './rest';

describe('REST reference', () => {
  const ops = restOperations();

  it('lists every path and method in openapi.json that public.ts does not leave out', () => {
    const expected = Object.entries(spec.paths).flatMap(([path, item]) =>
      Object.entries(item).filter(([, op]) => !PRIVATE_REST.has(op.operationId)).map(([method]) => `${method.toUpperCase()} ${path}`),
    );
    expect(expected.length).toBeGreaterThan(0);
    expect(ops.map((o) => `${o.method} ${o.path}`).sort()).toEqual(expected.sort());
  });

  it('has unique anchors, a sample in each language and the responses of the spec', () => {
    expect(new Set(ops.map((o) => o.id)).size).toBe(ops.length);
    for (const o of ops) {
      expect(o.samples.map((s) => s.lang)).toEqual(['curl', 'js', 'py']);
      expect(o.samples[0].code).toContain('https://api.cyex.tv');
      expect(o.responses.length).toBeGreaterThan(0);
    }
    expect(restGroups().flatMap((g) => g.ops)).toHaveLength(ops.length);
  });

  it('gives every operation a short title of its own, that fits the index', () => {
    for (const o of ops) {
      expect(o.title.length, `${o.method} ${o.path}: add a title to TITLES`).toBeLessThanOrEqual(24);
      expect(o.title).not.toMatch(/[.,;:()]/);
    }
    expect(new Set(ops.map((o) => o.title)).size).toBe(ops.length);
  });

  it('leaves our decision numbers out of the text', () => {
    const shown = JSON.stringify(ops.map((o) => [o.summaryRest, o.description, o.responses, o.bodyFields, o.queryParams]));
    expect(shown).not.toMatch(/ADR/);
    expect(shown).toContain('Every cyex.tv chat badge and name paint, also those');
  });

  it('puts path parameters into the sample URL', () => {
    const channel = ops.find((o) => o.path === '/v1/channels/{platform}/{id}')!;
    expect(channel.samples[0].code).toContain('/v1/channels/twitch/12345678');
    expect(channel.samples[2].code).toContain('requests.get("https://api.cyex.tv/v1/channels/twitch/12345678")');
  });

  it('builds the samples as the logs docs do: one URL with its query string, GET left implicit', () => {
    const emotes = ops.find((o) => o.path === '/v1/sets/{id}/emotes')!;
    expect(emotes.samples[0].code).toBe('curl "https://api.cyex.tv/v1/sets/99908371611660330/emotes?per_page=20"');
    expect(emotes.samples[1].code).toBe('const res = await fetch("https://api.cyex.tv/v1/sets/99908371611660330/emotes?per_page=20");\nconst data = await res.json();');
    const avatars = ops.find((o) => o.path === '/v1/avatars/users')!;
    expect(avatars.samples[0].code).toContain('?platform=twitch&ids=12345678%2C87654321');
    const authorize = ops.find((o) => o.path === '/v1/auth/app/authorize')!;
    expect(authorize.samples[0].code).toContain('client_id=cyex-deck');
    expect(authorize.samples[0].code).toContain('code_challenge_method=S256');
    const lookup = ops.find((o) => o.path === '/v1/channels/lookup')!;
    expect(lookup.samples[0].code).toMatch(/^curl -X POST "https:\/\/api\.cyex\.tv\/v1\/channels\/lookup" \\\n  -H "Content-Type: application\/json" \\\n  -d '/);
    // Nothing falls back to a placeholder word where a real value belongs.
    for (const o of ops) expect(/"(https:[^"]+)"/.exec(o.samples[0].code)![1].split('?')[1] ?? '', o.id).not.toContain('foxwave');
  });
});

describe('guides', () => {
  const ids = new Set([...restOperations().map((o) => o.id), ...graphqlReference().queries.map((o) => o.id), ...graphqlReference().mutations.map((o) => o.id), ...guides.map((g) => g.id), 'ws-events', 'gql-subscription-events']);

  it('link only to sections that exist', () => {
    for (const g of guides)
      for (const b of g.blocks) {
        const runs = 'text' in b ? [b.text] : 'items' in b ? b.items : 'rows' in b && b.t === 'fmt' ? b.rows.map((r) => r[1]) : [];
        for (const para of runs.flat(2)) if (para.href?.startsWith('#')) expect(ids, para.href).toContain(para.href.slice(1));
      }
  });

  it('list the error codes of the spec in a table, but for the ones of undocumented calls', () => {
    const block = guides.find((g) => g.id === 'error-codes')?.blocks.find((b) => b.t === 'codes');
    const all = spec.components.schemas.ErrorCode['x-codes'].map((c) => c.code);
    expect(errorCodes.map((c) => c.code)).toEqual(all.filter((c) => !PRIVATE_CODES.has(c)));
    expect(block && 'rows' in block ? block.rows : []).toEqual(errorCodes);
    expect(errorCodes.map((c) => c.code)).toContain('rate_limited');
    for (const c of errorCodes) expect(c.meaning && c.when, c.code).toBeTruthy();
    expect(JSON.stringify(errorCodes)).not.toContain('ADR');
  });

  it('show bot examples that only call endpoints the spec has', () => {
    const g = guides.find((x) => x.id === 'bot-commands');
    const code = (g?.blocks ?? []).flatMap((b) => (b.t === 'pre' ? [b.code] : [])).join('\n');
    expect(code).toContain('curl');
    expect(code).toContain('fetch(');
    const paths = restOperations().map((o) => o.path);
    expect(paths).toContain('/v1/channels/{platform}/{id}');
    expect(paths).toContain('/v1/sets/{id}/emotes');
    expect(code).toContain('/v1/channels/twitch/');
    expect(code).toMatch(/\/v1\/sets\/\d+\/emotes/);
    expect(graphqlReference().queries.map((o) => o.name)).toContain('searchEmotes');
  });

  it('never use the owner IDs as examples', () => {
    const text = JSON.stringify({ guides, rest: restOperations(), gql: graphqlReference() });
    for (const id of ['9285' + '4357', '3169' + '440']) expect(text).not.toContain(id);
  });
});

describe('GraphQL reference', () => {
  const ref = graphqlReference();

  it('covers queries, mutations and subscriptions', () => {
    expect(ref.queries.map((o) => o.name)).toContain('channel');
    expect(ref.mutations.map((o) => o.name)).toContain('addSetEmote');
    expect(ref.subscriptions.map((o) => o.name)).toEqual(['events']);
  });

  it('documents the types the operations use', () => {
    const names = ref.types.map((t) => t.name);
    expect(names).toEqual(expect.arrayContaining(['Emote', 'Platform', 'EventType', 'UpdateSetInput']));
    expect(names).not.toContain('String');
    expect(names).not.toContain('Query');
  });

  it('writes valid sample requests', () => {
    const channel = ref.queries.find((o) => o.name === 'channel')!;
    expect(channel.document).toContain('query Channel($platform: Platform!, $id: String!)');
    expect(channel.samples[0].code).toContain('https://api.cyex.tv/v1/gql');
    expect(JSON.parse(channel.response).data.channel.login).toBeTruthy();
    expect(channel.document && JSON.parse(channel.variables)).toEqual({ platform: 'TWITCH', id: '12345678' });
    expect(channel.access).toBe('public');
  });

  it('marks what needs a session', () => {
    expect(ref.mutations.find((o) => o.name === 'addSetEmote')!.access).toBe('signed-in');
    expect(ref.mutations.filter((o) => o.access === 'restricted')).toEqual([]);
    expect(ref.mutations.find((o) => o.name === 'addSetEmote')!.samples[0].code).toContain("origin: https://cyex.tv");
  });
});

describe('groups', () => {
  it('gives each REST tag a distinct, anchor-safe id', () => {
    const ids = restGroups().map((g) => restGroupId(g.tag));
    expect(new Set(ids).size).toBe(ids.length);
    for (const id of ids) expect(id).toMatch(/^rest-[a-z0-9-]+$/);
    expect(restGroupId('Live Events!')).toBe('rest-live-events');
  });
});

describe('events socket sample', () => {
  it('waits retry_in_ms (none: at once) before it reconnects, and says so in the frame table', async () => {
    const { socketClient, socketFrames } = await import('./events');
    expect(socketClient).toContain('setTimeout(connect, d.retry_in_ms ?? 0)');
    expect(() => new Function(`const WebSocket = class {}; ${socketClient.replace(/connect\(\);$/, '')}`)).not.toThrow();
    expect(socketFrames.find(([, op]) => op === 'reconnect')?.[2]).toContain('retry_in_ms');
  });

  it('asks again for what the service was too full for, and subscribes anew when its session is gone', async () => {
    const { socketClient } = await import('./events');
    type Frame = { op: string; d: Record<string, unknown> };
    const sockets: FakeSocket[] = [];
    class FakeSocket {
      readyState = 1;
      sent: Frame[] = [];
      onmessage?: (e: { data: string }) => void;
      onclose?: () => void;
      constructor() {
        sockets.push(this);
      }
      send(text: string) {
        this.sent.push(JSON.parse(text));
      }
      close() {
        this.readyState = 3;
        this.onclose?.();
      }
      say(op: string, d: Record<string, unknown> = {}) {
        this.onmessage?.({ data: JSON.stringify({ op, d }) });
      }
    }
    vi.useFakeTimers();
    vi.spyOn(console, 'log').mockImplementation(() => {});
    try {
      new Function('WebSocket', socketClient)(FakeSocket);
      const [first] = sockets;
      first.say('hello', { session_id: 's1' });
      const [a, b] = first.sent[0].d.topics as string[];
      expect(first.sent).toEqual([{ op: 'subscribe', d: { topics: [a, b] } }]);
      first.say('ack', { op: 'subscribe', topics: [a], errors: { [b]: 'busy' } });
      vi.advanceTimersByTime(19_000);
      expect(first.sent).toHaveLength(1);
      vi.advanceTimersByTime(21_000);
      expect(first.sent[1]).toEqual({ op: 'subscribe', d: { topics: [b] } });
      first.say('ack', { op: 'subscribe', topics: [b], errors: {} });

      first.say('dispatch', { id: '7', type: 'set.emote_added', data: {} });
      first.say('reconnect');
      vi.advanceTimersByTime(0);
      const second = sockets[1];
      second.say('hello', { session_id: 's2' });
      expect(second.sent).toEqual([{ op: 'resume', d: { session_id: 's1', last_event_id: '7' } }]);
      second.say('ack', { op: 'resume', error: 'unknown_session' });
      expect(second.sent[1]).toEqual({ op: 'subscribe', d: { topics: [a, b] } });
    } finally {
      vi.restoreAllMocks();
      vi.useRealTimers();
    }
  });
});
