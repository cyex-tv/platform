// Mock API: signed in/issued tokens (ADR 0091). See ../mock-api.mjs. The API tokens staff made, per
// account, in memory, with the API's limits and checks. The tokens are fakes.
import { randomBytes } from 'node:crypto';
import { ME_ID } from '../config.mjs';
import { err } from '../sets.mjs';

let next = 1;
const DAY = 86_400_000;
const ago = (d) => new Date(Date.now() - d * DAY).toISOString();
const row = (accountId, name, expiresAt, more = {}) => ({ accountId, id: `9529785230968${String(next++).padStart(5, '0')}`, name, createdAt: new Date().toISOString(), expiresAt, revealedAt: null, lastUsedAt: null, createdById: ME_ID, ...more });
const TOKENS = [
  row(ME_ID, 'Chat bot', null, { createdAt: ago(40), revealedAt: ago(39), lastUsedAt: ago(1) }),
  row(ME_ID, 'Stream overlay', new Date(Date.now() + 90 * DAY).toISOString(), { createdAt: ago(1) }),
  row(ME_ID, 'Old import script', ago(3), { createdAt: ago(60), revealedAt: ago(60) }),
];
const view = ({ accountId, createdById, ...t }, staff) => ({ ...t, expired: !!t.expiresAt && Date.parse(t.expiresAt) <= Date.now(), createdById: staff ? createdById : null });
const drop = (own, id) => {
  const i = TOKENS.findIndex((t) => t.id === id && (!own || t.accountId === ME_ID));
  if (i >= 0) TOKENS.splice(i, 1);
  return i >= 0;
};

export function signedInIssuedTokens(op, body, v, ADMIN) {
  switch (op) {
    case 'MyIssuedTokens':
      return { data: { myIssuedTokens: TOKENS.filter((t) => t.accountId === ME_ID).map((t) => view(t, false)) } };
    case 'RevealIssuedToken': {
      const t = TOKENS.find((x) => x.id === v.id && x.accountId === ME_ID && !x.revealedAt && !view(x).expired);
      if (!t) return err('Not found.', 'not_found');
      t.revealedAt = new Date().toISOString();
      return { data: { revealIssuedToken: { token: `mockissued${randomBytes(24).toString('base64url')}`, tokenType: 'Bearer', issuedToken: view(t, false) } } };
    }
    case 'RevokeIssuedToken':
      return { data: { revokeIssuedToken: drop(true, v.id) } };
    case 'AccountIssuedTokens':
    case 'CreateIssuedToken':
    case 'DeleteIssuedToken':
      if (!ADMIN) return err('Requires users.api_tokens.', 'forbidden');
  }
  if (op === 'AccountIssuedTokens') return { data: { accountIssuedTokens: TOKENS.filter((t) => t.accountId === v.accountId).map((t) => view(t, true)) } };
  if (op === 'DeleteIssuedToken') return { data: { deleteIssuedToken: drop(false, v.id) } };
  if (op !== 'CreateIssuedToken') return null;
  const name = String(v.input?.name ?? '').trim();
  if (!name || name.length > 64) return err('Token names must be 1 to 64 characters.', 'bad_name');
  const ends = v.input.expiresAt ?? null;
  if (ends !== null && !(Date.parse(ends) > Date.now())) return err('The expiry must be in the future.', 'bad_time');
  if (TOKENS.filter((t) => t.accountId === v.accountId).length >= 20) return err('This account has 20 API tokens. Revoke one first.', 'too_many_api_tokens');
  const t = row(v.accountId, name, ends);
  TOKENS.push(t);
  return { data: { createIssuedToken: view(t, true) } };
}
