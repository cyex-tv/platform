// The event socket (apps/events), for the reference's WS block. It has no OpenAPI entry, so its
// frames are written here; the event types come from the GraphQL schema's EventType.
import { EX } from './example';
import type { GqlOp, GqlReference } from './graphql';
import { baseUrl } from './rest';

export const socketUrl = `${baseUrl.replace(/^http/, 'ws')}/v1/events`;

export const socketFrames: [dir: string, op: string, d: string][] = [
  ['server → client', 'hello', '`session_id`, `heartbeat_interval` (ms), `max_subscriptions`.'],
  ['client → server', 'subscribe', '`topics`: topics to subscribe to.'],
  ['client → server', 'unsubscribe', '`topics`: topics to unsubscribe from.'],
  ['server → client', 'ack', '`op`, the `topics` taken, and `errors`: a code for each topic that wasn’t, by its name. `invalid_topic` and `too_many_topics` are final. `busy` means that the service is full: ask for that topic again after 20 to 40 seconds, then after twice as long each time, up to 5 minutes, and refetch what it shows once it is taken.'],
  ['server → client', 'dispatch', '`id` (the event ID), `type`, `data`.'],
  ['both', 'heartbeat', 'Empty payload. Sent every 20 s by both sides; clients silent for 60 s are disconnected.'],
  ['client → server', 'resume', '`session_id`, `last_event_id`. Refused with an `error` in its `ack`, such as `unknown_session`: the session is too old, or its connection was open for less than 30 seconds. Subscribe again then.'],
  ['server → client', 'reconnect', 'The server is restarting: reconnect and resume. `retry_in_ms` (optional): how long to wait before reconnecting; none means at once.'],
  ['server → client', 'error', '`code`, `message`; then the connection closes.'],
];

export const socketTopics: [topic: string, d: string][] = [
  ['channel:<platform>:<id>', 'A channel’s active set and its emotes. `platform` is `twitch` or `kick`.'],
  ['set:<id>', 'A single set.'],
  ['user:<platform>:<id>', 'A user’s personal set, and the badge, paint and name font they show (`user.cosmetics_updated`). Subscribe before you look a chatter up, and keep what an event says over an answer still on its way.'],
  ['cosmetics', 'The cosmetics catalog: `cosmetic.created` when a badge or paint is made, `cosmetic.updated`, `cosmetic.deleted`, and `cosmetic.released` once, the first time someone holds it or it goes on sale, with its `name` and usually the whole `cosmetic`, for announcing it on a site or in chat.'],
  ['global', 'The global set: `global.set_changed` when another one becomes active.'],
];

/** `SET_EMOTE_ADDED` is written `set.emote_added` on the socket. */
export function eventTypes(gql: GqlReference) {
  return (gql.types.find((t) => t.name === 'EventType')?.members ?? []).map((m) => ({
    wire: m.name.toLowerCase().replace('_', '.'),
    description: m.description,
  }));
}

export const socketClient = `const topics = ['channel:twitch:${EX.twitchId}', 'set:${EX.setId}'];
let sessionId = null;
let lastEventId = null;
let wait = 40_000;

function connect() {
  const ws = new WebSocket('${socketUrl}');
  const send = (op, d = {}) => ws.send(JSON.stringify({ op, d }));

  ws.onmessage = ({ data }) => {
    const { op, d } = JSON.parse(data);
    if (op === 'hello') {
      if (sessionId && lastEventId) {
        // A reconnect: replay what was missed on the old topics.
        send('resume', { session_id: sessionId, last_event_id: lastEventId });
      } else {
        send('subscribe', { topics });
      }
      sessionId = d.session_id;
    } else if (op === 'ack') {
      if (d.op === 'resume') {
        // That session is gone: subscribe again, and refetch what you show.
        if (d.error) send('subscribe', { topics });
        else sessionId = d.session_id;
      }
      // The service is full: ask for these again after 20 to 40 seconds, then after ever longer waits.
      const busy = Object.keys(d.errors ?? {}).filter((topic) => d.errors[topic] === 'busy');
      if (busy.length) {
        setTimeout(() => ws.readyState === 1 && send('subscribe', { topics: busy }), wait * (0.5 + Math.random() / 2));
        wait = Math.min(wait * 2, 300_000);
      } else {
        wait = 40_000;
      }
    } else if (op === 'dispatch') {
      lastEventId = d.id;
      console.log(d.type, d.data);
    } else if (op === 'heartbeat') {
      send('heartbeat');
    } else if (op === 'reconnect') {
      // The server is restarting: wait as long as it asks (at once if it says nothing), then connect again.
      ws.onclose = () => setTimeout(connect, d.retry_in_ms ?? 0);
      ws.close();
    }
  };
}

connect();`;

export const socketExample = `← { "op": "hello", "d": { "session_id": "s_8f2c41d0", "heartbeat_interval": 20000, "max_subscriptions": 500 } }
→ { "op": "subscribe", "d": { "topics": ["channel:twitch:${EX.twitchId}", "set:${EX.setId}"] } }
← { "op": "ack", "d": { "op": "subscribe", "topics": ["channel:twitch:${EX.twitchId}", "set:${EX.setId}"], "errors": {} } }
← { "op": "dispatch", "d": { "id": "1024", "type": "set.emote_added", "data": { "set_id": "${EX.setId}", "emote_id": "${EX.emoteId}", "name": "${EX.emoteName}" } } }
→ { "op": "resume", "d": { "session_id": "s_8f2c41d0", "last_event_id": "1024" } }`;

/** graphql-transport-ws frames for a subscription, as a client sends and receives them. */
export function subscriptionFrames(op: GqlOp, socket: string): string {
  const payload = { query: op.document.replace(/\s+/g, ' '), variables: op.variables ? JSON.parse(op.variables) : {} };
  const next = { type: 'next', id: '1', payload: JSON.parse(op.response) };
  return [
    `// ${socket}, subprotocol "graphql-transport-ws"`,
    `→ ${JSON.stringify({ type: 'connection_init' })}`,
    `← ${JSON.stringify({ type: 'connection_ack' })}`,
    `→ ${JSON.stringify({ type: 'subscribe', id: '1', payload })}`,
    `← ${JSON.stringify(next)}`,
  ].join('\n');
}
