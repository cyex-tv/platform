export type Hit = { id: string; name: string; count: number };
export type Book = { last: number; enabled: boolean; days: { day: number; hits: Hit[] }[] };
export type Action = 'read' | 'start' | 'pause' | 'clear';

export function totals(book: Book, range: number, now = Date.now()) {
  const day = Math.floor(now / 86400000);
  const daily = Array.from({ length: range }, (_, i) => ({ day: day - range + i + 1, count: 0 }));
  const counts = new Map<string, Hit>();
  for (const row of book.days) {
    const date = daily[row.day - day + range - 1];
    if (!date) continue;
    for (const hit of row.hits) {
      date.count += hit.count;
      counts.set(hit.id, { ...hit, count: hit.count + (counts.get(hit.id)?.count ?? 0) });
    }
  }
  return {
    daily, total: daily.reduce((sum, d) => sum + d.count, 0),
    ranked: [...counts.values()].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name)),
  };
}

// The extension owns these counts. Each request gets a private response port, scoped to this tab.
export function requestBook(channel: string, action: Action): Promise<Book | null> {
  if (typeof MessageChannel === 'undefined') return Promise.resolve(null);
  return new Promise((resolve) => {
    const { port1, port2 } = new MessageChannel();
    const timer = setTimeout(() => { port1.close(); resolve(null); }, 1800);
    port1.onmessage = ({ data }) => {
      clearTimeout(timer);
      port1.close();
      resolve(data);
    };
    window.postMessage({ type: 'cyextv-usage-v1', channel, action }, location.origin, [port2]);
  });
}
