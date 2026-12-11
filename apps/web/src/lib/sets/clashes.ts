// How the name clash panel words a clash: "also on 7TV channel set", "also on BTTV and FFZ global sets".
type Provider = 'SEVEN_TV' | 'BTTV' | 'FFZ';
type Scope = 'CHANNEL' | 'GLOBAL';
export type ClashSource = { provider: Provider; scope: Scope };

const LABEL: Record<Provider, string> = { SEVEN_TV: '7TV', BTTV: 'BTTV', FFZ: 'FFZ' };
export const providerLabel = (p: Provider): string => LABEL[p] ?? p;

/** "also on 7TV channel set", "also on 7TV channel set and BTTV global set". */
export function alsoOn(sources: readonly ClashSource[]): string {
  const parts = sources.map((s) => `${providerLabel(s.provider)} ${s.scope === 'GLOBAL' ? 'global' : 'channel'} set`);
  if (parts.length < 2) return `also on ${parts[0] ?? 'another set'}`;
  return `also on ${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`;
}
