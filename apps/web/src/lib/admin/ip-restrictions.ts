// The words for possible alts and restricted IP addresses on the admin user page (ADR 0097).
import type { IpRestrictionKind, LinkConfidence, LinkReasonKind } from '$lib/gql/graphql';
import { count } from '$lib/format';

export type IpKind = `${IpRestrictionKind}`;

export const IP_KINDS: { value: IpKind; label: string; hint: string }[] = [
  { value: 'NEW_ACCOUNTS', label: 'New accounts', hint: 'Nobody can create an account from this address. Existing accounts keep working. Best for shared networks.' },
  { value: 'UPLOADS', label: 'Uploads', hint: 'Nobody can upload or import from this address. Signing in still works.' },
  { value: 'SIGN_IN', label: 'Full block', hint: 'Nobody can create an account, sign in or use an existing one from this address. Public pages still work.' },
];

export const ipKindLabel = (kind: string) => IP_KINDS.find((k) => k.value === kind)?.label ?? kind;

export const CONFIDENCE: Record<`${LinkConfidence}`, string> = { STRONG: 'Strong', LIKELY: 'Likely', POSSIBLE: 'Possible' };

type Reason = { kind: `${LinkReasonKind}`; address?: string | null; sameDevice: boolean; accounts?: number | null };

/** One thing two accounts share, in words. */
export function reasonText(r: Reason): string {
  if (r.kind === 'BROWSER') return 'Same browser';
  if (r.kind === 'LOGIN') return 'A login moved between them';
  const many = r.accounts && r.accounts > 2 ? `, used by ${count(r.accounts)} accounts` : '';
  return `${r.sameDevice ? 'Same IP and browser version' : 'Same IP'} (${r.address}${many})`;
}
