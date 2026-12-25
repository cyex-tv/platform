import { isIP } from 'node:net';

/** An address as limits count it: IPv4 as it is, IPv6 as its /64, the network one connection gets. */
export function network(address: string): string {
  const ip = address.trim().replace(/%.*$/, '');
  if (isIP(ip) !== 6) return isIP(ip) ? ip : 'unknown';
  const short = new URL(`http://[${ip}]`).hostname.slice(1, -1);
  const v4 = /^::ffff:([0-9a-f]+):([0-9a-f]+)$/.exec(short);
  if (v4) return v4.slice(1).flatMap(part => [parseInt(part, 16) >> 8, parseInt(part, 16) & 255]).join('.');
  const [left, right = []] = short.split('::').map(half => half.split(':').filter(Boolean));
  const groups = [...left, ...Array<string>(8 - left.length - right.length).fill('0'), ...right];
  return groups.slice(0, 4).join(':') + '::/64';
}

/** Who a request comes from. Behind Cloudflare the connection is the tunnel's, so its header names them. */
export function visitorOf(headers: Headers, peer: () => string): string {
  return network(headers.get('cf-connecting-ip') ?? peer());
}

/** One bucket per visitor: `burst` at once, then one more every `every` ms. False when it is empty. */
export function visitorBuckets(burst: number, every: number, now = Date.now, most = 5000) {
  const buckets = new Map<string, { tokens: number; at: number }>();
  return (visitor: string): boolean => {
    const time = now();
    const old = buckets.get(visitor);
    const tokens = old ? Math.min(burst, old.tokens + Math.max(0, time - old.at) / every) : burst;
    const ok = tokens >= 1;
    // Back in at the end: the first one is the longest unused, and the first to be forgotten.
    buckets.delete(visitor);
    buckets.set(visitor, { tokens: ok ? tokens - 1 : tokens, at: time });
    if (buckets.size > most) buckets.delete(buckets.keys().next().value!);
    return ok;
  };
}
