// Server order is newest first. Each actor and verb has its own open window.
export function bundle<T extends { actorId?: string | null; action: string; at: string }>(items: T[]) {
  const groups: T[][] = [];
  const open = new Map<string, T[]>();
  for (const item of items.slice(0, 100)) {
    const key = item.actorId + ':' + item.action;
    const group = item.actorId && item.action !== 'restored' && open.get(key);
    if (group && Math.abs(Date.parse(group[0].at) - Date.parse(item.at)) <= 600_000) {
      group.push(item);
    } else {
      const next = [item];
      groups.push(next);
      open.set(key, next);
    }
  }
  return groups;
}
